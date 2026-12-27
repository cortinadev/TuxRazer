// SPDX-License-Identifier: GPL-3.0-or-later
//! The Lighting tab's view model (DeviceDetail.tsx lighting panel and
//! LightingCard.tsx). Pure; `bridge.rs` pushes it into the window.

use crate::art::{PhotoCalibration, ZonePaint, photo_calibration_of};
use crate::format::{error_message, error_title, kind_icon};
use crate::lighting::*;
use crate::state::{AppState, DeviceEntry};
use crate::ui::{ArtColors, LightingArtView, ZoneCard};
use slint::{Color, SharedString};
use tuxrazer_core::{DeviceKind, Effect, LightingZone, Rgb, WaveDirection};

/// A card plus its effect labels (the bridge turns them into a shared model).
#[derive(Debug, Clone, PartialEq)]
pub struct CardData {
    pub card: ZoneCard,
    pub options: Vec<SharedString>,
}

/// What the photo shows: which calibration and how each zone is painted.
#[derive(Debug, Clone, PartialEq)]
pub struct PhotoTint {
    pub device_id: String,
    pub calibration: Option<PhotoCalibration>,
    pub zones: Vec<(LightingZone, ZonePaint)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LightingViewData {
    pub art: LightingArtView,
    pub cards: Vec<CardData>,
    pub overrides: Vec<CardData>,
    pub tint: Option<PhotoTint>,
}

pub fn color(c: Rgb) -> Color {
    Color::from_rgb_u8(c.r, c.g, c.b)
}

pub fn has_device_art(kind: DeviceKind) -> bool {
    !matches!(kind, DeviceKind::Unknown)
}

fn art_colors(colors: &std::collections::HashMap<LightingZone, Rgb>) -> ArtColors {
    let get = |z| colors.get(&z).copied();
    let c = |z| get(z).map(color).unwrap_or_default();
    ArtColors {
        main_lit: get(LightingZone::Main).is_some(),
        main: c(LightingZone::Main),
        logo_lit: get(LightingZone::Logo).is_some(),
        logo: c(LightingZone::Logo),
        scroll_lit: get(LightingZone::Scroll).is_some(),
        scroll: c(LightingZone::Scroll),
        backlight_lit: get(LightingZone::Backlight).is_some(),
        backlight: c(LightingZone::Backlight),
    }
}

pub fn build(state: &AppState, entry: &DeviceEntry) -> LightingViewData {
    let d = &entry.device;
    let caps = &d.capabilities;
    let st = entry.state.as_ref();
    let fallback = DeviceLighting::default();
    let dl = state.lighting.get(&d.id).unwrap_or(&fallback);
    let covered = zones_covered_by_main(caps);
    let lighting = dl.effective_lighting(st, caps);
    let colors = zone_colors_of(&lighting);
    let live = entry.connected;
    let forms_match = state.lighting_forms.device_id.as_deref() == Some(d.id.as_str());

    let mut v = LightingViewData::default();

    // Illustration.
    if has_device_art(d.kind) {
        let photo = state.photos.get(&d.id).and_then(Option::as_ref);
        let cal = dl.image_url.as_deref().and_then(photo_calibration_of);
        let mut art = LightingArtView {
            kind: kind_icon(d.kind).into(),
            colors: art_colors(&colors),
            mode: if photo.is_some() { "photo" } else { "art" }.into(),
            ..Default::default()
        };
        if let Some(p) = photo {
            if let Some(cal) = &cal {
                let sx = p.pixels.width() as f32 / cal.width;
                art.clip_x = (cal.view.x * sx).round() as i32;
                art.clip_y = (cal.view.y * sx).round() as i32;
                art.clip_w = (cal.view.width * sx).round() as i32;
                art.clip_h = (cal.view.height * sx).round() as i32;
            }
            // Main first, so a zone drawn after it (the logo) wins.
            let mut zones: Vec<_> = lighting
                .iter()
                .filter(|z| cal.as_ref().is_some_and(|c| c.light(z.zone).is_some()))
                .collect();
            zones.sort_by_key(|z| z.zone != LightingZone::Main);
            v.tint = Some(PhotoTint {
                device_id: d.id.clone(),
                zones: zones
                    .into_iter()
                    .filter_map(|z| {
                        if zone_off(z) {
                            Some((z.zone, ZonePaint::Off))
                        } else {
                            colors
                                .get(&z.zone)
                                .map(|c| (z.zone, ZonePaint::Lit([c.r, c.g, c.b])))
                        }
                    })
                    .collect(),
                calibration: cal,
            });
        }
        v.art = art;
    }

    // Cards: All LEDs first, then the zones it covers as overrides.
    for z in main_first(usable_zones(caps)) {
        let is_covered = covered.contains(&z.zone);
        let following = is_covered && dl.prefs.follows_main(z.zone);
        let shown = dl.effective_zone(st, &covered, z.zone);
        let default_form = ZoneForm::default();
        let form = forms_match
            .then(|| state.lighting_forms.zone(z.zone))
            .flatten()
            .unwrap_or(&default_form);
        let applied_effect = shown.as_ref().and_then(|s| s.effect.as_ref());
        let applied_brightness = shown.as_ref().and_then(|s| s.brightness);
        let effect = form.effect(applied_effect);
        let colors_of = effect_colors(effect);
        let speed = effect.and_then(|e| speed_range(tuxrazer_core::validate::effect_kind(e)));
        let all_leds = z.zone == LightingZone::Main && !covered.is_empty();
        let name = zone_name(z.zone).to_lowercase();
        let title = if z.zone == LightingZone::Main && !all_leds {
            "Lighting".to_owned()
        } else {
            format!(
                "Lighting: {}",
                zone_label(z.zone, if all_leds { &covered } else { &[] })
            )
        };
        let hint = if all_leds {
            let names: Vec<&str> = covered.iter().map(|z| zone_name(*z)).collect();
            format!(
                "Changes every LED on the device, including {}.",
                format_list(&names)
            )
        } else if is_covered {
            format!("Optional: give the {name} its own lighting instead of {ALL_LEDS_LABEL}.")
        } else {
            String::new()
        };
        let follow_desc = if following {
            if form.switching {
                "Applying…".to_owned()
            } else {
                let kind = |e: &Effect| tuxrazer_core::validate::effect_kind(e);
                let main_kind = dl
                    .effective_zone(st, &covered, LightingZone::Main)
                    .and_then(|m| m.effect.as_ref().map(kind));
                match applied_effect.map(kind) {
                    // Until All LEDs is written, the zone keeps what it had:
                    // say so instead of implying All LEDs shows that effect.
                    Some(own) if main_kind.is_some_and(|m| m != own) => format!(
                        "The {name} still shows {}; it takes the {ALL_LEDS_LABEL} lighting at the next {ALL_LEDS_LABEL} change. Turn off to keep its own settings instead.",
                        effect_label(own).to_lowercase()
                    ),
                    own => {
                        let current = own
                            .map(|k| format!(" (currently {})", effect_label(k)))
                            .unwrap_or_default();
                        format!(
                            "Shows the {ALL_LEDS_LABEL} lighting{current}. Turn off to keep its own settings when {ALL_LEDS_LABEL} changes."
                        )
                    }
                }
            }
        } else if is_covered {
            format!(
                "Keeps its own settings: TuxRazer re-applies them after every {ALL_LEDS_LABEL} change."
            )
        } else {
            String::new()
        };
        let zone_error = dl
            .zone_errors
            .get(&z.zone)
            .map(|e| {
                format!(
                    "{}: The {name}'s own lighting was not applied. {}",
                    error_title(e.kind),
                    error_message(e)
                )
            })
            .unwrap_or_default();
        let dirty = live && !following && form.dirty(shown.as_ref());
        let (error_title_s, error_message_s) = match &form.card.error {
            Some(e) => (error_title(e.kind).into(), error_message(e).into()),
            None => Default::default(),
        };
        let effect_index = effect
            .and_then(|e| {
                let k = tuxrazer_core::validate::effect_kind(e);
                z.effects.iter().position(|x| *x == k)
            })
            .map_or(-1, |i| i as i32);
        let slot = |i: usize| -> (Color, SharedString, f32, f32, f32) {
            match colors_of.get(i) {
                Some(c) => {
                    let (h, s, val) = form.hsv_for(i, *c);
                    (color(*c), rgb_to_hex(*c).into(), h, s, val)
                }
                None => Default::default(),
            }
        };
        let (color1, hex1, h1, s1, v1) = slot(0);
        let (color2, hex2, h2, s2, v2) = slot(1);
        let card = ZoneCard {
            zone: zone_id(z.zone).into(),
            title: title.into(),
            hint: hint.into(),
            tone: if all_leds {
                "primary"
            } else if is_covered {
                "override"
            } else {
                ""
            }
            .into(),
            follow: is_covered,
            following,
            follow_desc: follow_desc.into(),
            switching: form.switching,
            zone_error: zone_error.into(),
            outdated: !following && dl.stale_zones.iter().any(|m| m.zone == z.zone),
            has_effects: !z.effects.is_empty(),
            effect_options: Default::default(),
            effect_index,
            colors: if effect.is_some() {
                colors_of.len() as i32
            } else {
                0
            },
            color1,
            hex1,
            h1,
            s1,
            v1,
            color2,
            hex2,
            h2,
            s2,
            v2,
            wave: matches!(effect, Some(Effect::Wave { .. })),
            wave_left: matches!(
                effect,
                Some(Effect::Wave {
                    direction: WaveDirection::Left
                })
            ),
            speed: speed.is_some() && effect.and_then(effect_speed).is_some(),
            speed_min: speed.map_or(0, |s| i32::from(s.0)),
            speed_max: speed.map_or(0, |s| i32::from(s.1)),
            speed_value: effect.and_then(effect_speed).map_or(0, i32::from),
            brightness: z.brightness,
            brightness_value: form
                .draft_brightness
                .or(applied_brightness)
                .unwrap_or(100.0) as f32,
            brightness_unreadable: applied_brightness.is_none(),
            dirty,
            status: form.card.badge(dirty).into(),
            error_title: error_title_s,
            error_message: error_message_s,
        };
        let data = CardData {
            card,
            options: z
                .effects
                .iter()
                .map(|k| SharedString::from(effect_label(*k)))
                .collect(),
        };
        if is_covered {
            v.overrides.push(data);
        } else {
            v.cards.push(data);
        }
    }
    v
}

/// Copy under "Zone overrides".
pub fn overrides_note() -> String {
    format!("Every zone shows {ALL_LEDS_LABEL} unless you give it its own settings.")
}

/// Names of `SWATCHES`, in order (accessible labels).
pub const SWATCH_NAMES: [&str; 10] = [
    "Razer green",
    "White",
    "Red",
    "Orange",
    "Yellow",
    "Green",
    "Cyan",
    "Blue",
    "Lavender",
    "Pink",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LoadOutcome;
    use tuxrazer_core::lighting::ZoneOverride;
    use tuxrazer_core::{BackendStatus, ErrorKind, TuxError};
    use tuxrazer_mock::fixtures;

    fn loaded() -> AppState {
        let mut s = AppState::new(true);
        let g = s.begin_load();
        let devices = fixtures::all().into_iter().map(|d| d.device).collect();
        s.finish_load(
            g,
            LoadOutcome::Listed(
                BackendStatus {
                    backend: "mock".into(),
                    available: true,
                    version: None,
                    detail: None,
                },
                devices,
            ),
        );
        for m in fixtures::all() {
            s.finish_refresh(&m.device.id, Ok(m.state));
        }
        s
    }

    fn cobra(s: &AppState) -> LightingViewData {
        build(s, s.entry(fixtures::COBRA_ID).unwrap())
    }

    #[test]
    fn all_leds_is_primary_and_covered_zones_are_overrides() {
        let s = loaded();
        let v = cobra(&s);
        assert_eq!(v.cards.len(), 1);
        let main = &v.cards[0].card;
        assert_eq!(main.title, "Lighting: All LEDs");
        assert_eq!(main.tone, "primary");
        assert_eq!(
            main.hint,
            "Changes every LED on the device, including Logo."
        );
        assert!(!main.follow);
        assert_eq!(v.overrides.len(), 1);
        let logo = &v.overrides[0].card;
        assert_eq!(logo.title, "Lighting: Logo");
        assert!(logo.follow && logo.following);
        // The fixture's logo still runs its own Wave under a Spectrum All LEDs:
        // the card must not claim All LEDs shows Wave.
        assert!(
            logo.follow_desc
                .starts_with("The logo still shows wave; it takes the All LEDs lighting"),
            "{}",
            logo.follow_desc
        );
        assert_eq!(v.art.mode, "art");
        assert_eq!(v.art.kind, "mouse");
        assert!(v.tint.is_none());
        // Single-zone keyboard: plain "Lighting", no overrides.
        let k = build(&s, s.entry(fixtures::HUNTSMAN_ID).unwrap());
        assert_eq!(k.cards[0].card.title, "Lighting");
        assert!(k.overrides.is_empty());
    }

    #[test]
    fn following_zone_that_matches_all_leds_names_the_shared_effect() {
        let mut s = loaded();
        let e = s
            .devices
            .iter_mut()
            .find(|e| e.device.id == fixtures::COBRA_ID)
            .unwrap();
        let st = e.state.as_mut().unwrap();
        for z in st.lighting.iter_mut() {
            z.effect = Some(Effect::Spectrum);
        }
        let logo = cobra(&s).overrides[0].card.clone();
        assert!(logo.following);
        assert!(
            logo.follow_desc
                .starts_with("Shows the All LEDs lighting (currently Spectrum"),
            "{}",
            logo.follow_desc
        );
    }

    #[test]
    fn custom_zone_shows_its_controls_and_errors() {
        let mut s = loaded();
        let dl = s.lighting.entry(fixtures::COBRA_ID.into()).or_default();
        dl.prefs = with_zone_override(
            &dl.prefs,
            ZoneOverride {
                zone: LightingZone::Logo,
                follow_main: false,
                effect: None,
                brightness: None,
            },
        );
        dl.zone_errors.insert(
            LightingZone::Logo,
            TuxError::new(ErrorKind::Io, "disk full"),
        );
        let logo = cobra(&s).overrides[0].card.clone();
        assert!(!logo.following);
        assert!(logo.follow_desc.starts_with("Keeps its own settings"));
        assert!(
            logo.zone_error
                .contains("The logo's own lighting was not applied. disk full")
        );
        assert!(logo.has_effects);
    }

    #[test]
    fn drafts_show_and_mark_the_card_pending() {
        let mut s = loaded();
        s.select(fixtures::COBRA_ID);
        s.lighting_forms.sync(Some(fixtures::COBRA_ID));
        let red = Rgb { r: 255, g: 0, b: 0 };
        s.lighting_forms
            .zone_mut(LightingZone::Main)
            .edit_effect(Effect::Static { color: red });
        let main = &cobra(&s).cards[0];
        assert!(main.card.dirty);
        assert_eq!(main.card.status, "pending");
        assert_eq!(main.card.colors, 1);
        assert_eq!(main.card.hex1, "#ff0000");
        assert_eq!(main.options[main.card.effect_index as usize], "Static");
        // Drafts of another device are ignored.
        s.lighting_forms.sync(Some(fixtures::DOCK_ID));
        assert!(!cobra(&s).cards[0].card.dirty);
    }

    #[test]
    fn photo_tint_paints_zones_main_first() {
        let mut s = loaded();
        let id = fixtures::COBRA_ID;
        s.lighting.entry(id.into()).or_default().image_url =
            Some("https://dl.razerzone.com/src2/15141/15141-1-en-v1.png".into());
        let mut st = s.entry(id).unwrap().state.clone().unwrap();
        st.lighting[0].effect = Some(Effect::Static {
            color: Rgb { r: 0, g: 255, b: 0 },
        });
        st.lighting[1].brightness = Some(0.0);
        s.finish_refresh(id, Ok(st));
        let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(300, 300);
        s.set_photo(id, Some(crate::state::Photo { pixels }));
        let v = cobra(&s);
        assert_eq!(v.art.mode, "photo");
        assert_eq!((v.art.clip_x, v.art.clip_w), (83, 130));
        let tint = v.tint.unwrap();
        assert!(tint.calibration.is_some());
        assert_eq!(
            tint.zones,
            vec![
                (LightingZone::Main, ZonePaint::Lit([0, 255, 0])),
                (LightingZone::Logo, ZonePaint::Off),
            ]
        );
    }
}
