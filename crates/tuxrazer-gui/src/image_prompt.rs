// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in product images: the preference, the first-run prompt and the
//! setting (ImagePrompt / ImagePrefsSetting in ProductImage.tsx and
//! store/deviceImages.ts). Nothing is downloaded before the user says Show.

use std::collections::HashMap;
use tuxrazer_core::images::ImagePrefs;

pub const PROMPT_TEXT: &str = "Show product images from Razer's servers? TuxRazer downloads each device's image once and keeps it on this computer.";

#[derive(Debug, Default)]
pub struct ImagesUi {
    /// `None` until read.
    pub prefs: Option<ImagePrefs>,
    /// Whether the backend reports an image URL, per device id. Looking
    /// this up makes no network request.
    pub has_url: HashMap<String, bool>,
    /// A preference write is in flight.
    pub busy: bool,
    /// The Diagnostics switch could not save.
    pub setting_error: bool,
    /// Bumped on every preference change, so older photo lookups are dropped.
    pub generation: u64,
}

impl ImagesUi {
    /// Asked once, on a device page that could show a photo.
    pub fn prompt_shown(&self, device_id: Option<&str>) -> bool {
        let has = device_id.is_some_and(|id| self.has_url.get(id) == Some(&true));
        has && self.prefs.as_ref().is_some_and(|p| !p.asked)
    }

    pub fn enabled(&self) -> bool {
        self.prefs.as_ref().is_some_and(|p| p.enabled)
    }

    pub fn begin_set(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.setting_error = false;
        true
    }

    /// Returns whether photos must be looked up again.
    pub fn finish_set(&mut self, result: Result<ImagePrefs, ()>) -> bool {
        self.busy = false;
        match result {
            Ok(p) => {
                self.prefs = Some(p);
                self.generation += 1;
                true
            }
            Err(()) => {
                self.setting_error = true;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_only_before_answering_and_with_an_image() {
        let mut s = ImagesUi::default();
        assert!(!s.prompt_shown(Some("a")), "prefs not read yet");
        s.prefs = Some(ImagePrefs::default());
        assert!(!s.prompt_shown(Some("a")), "no image known");
        s.has_url.insert("a".into(), true);
        s.has_url.insert("b".into(), false);
        assert!(s.prompt_shown(Some("a")));
        assert!(!s.prompt_shown(Some("b")), "devices without an image");
        assert!(!s.prompt_shown(None));
        assert!(!s.enabled(), "off by default");
    }

    #[test]
    fn answering_hides_the_prompt_for_good() {
        for enabled in [true, false] {
            let mut s = ImagesUi {
                prefs: Some(ImagePrefs::default()),
                ..Default::default()
            };
            s.has_url.insert("a".into(), true);
            assert!(s.begin_set());
            assert!(!s.begin_set(), "busy");
            assert!(s.finish_set(Ok(ImagePrefs {
                enabled,
                asked: true
            })));
            assert_eq!(s.generation, 1);
            assert!(!s.prompt_shown(Some("a")));
            assert_eq!(s.enabled(), enabled);
        }
    }

    #[test]
    fn failed_save_keeps_the_prompt() {
        let mut s = ImagesUi {
            prefs: Some(ImagePrefs::default()),
            ..Default::default()
        };
        s.has_url.insert("a".into(), true);
        s.begin_set();
        assert!(!s.finish_set(Err(())));
        assert!(s.setting_error && !s.busy);
        assert!(s.prompt_shown(Some("a")));
        assert_eq!(s.generation, 0);
    }
}
