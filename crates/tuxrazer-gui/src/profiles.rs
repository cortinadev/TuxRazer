// SPDX-License-Identifier: GPL-3.0-or-later
//! Profiles view state, ported from ui/src/views/ProfilesView.tsx and
//! components/ApplyReportView.tsx, plus `describeChange` from lib/format.ts.
//! Pure: the controller does the I/O (see `pages.rs`).

use crate::format::{display_name, error_message, error_title, format_duration, format_hz};
use crate::state::DeviceEntry;
use std::collections::HashMap;
use tuxrazer_core::{ApplyReport, Effect, LightingZone, Profile, Rgb, SettingChange, TuxError};

/// Longest name the inputs accept (maxLength in the React form).
pub const NAME_MAX: usize = 80;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SaveForm {
    /// Picked device; falls back to the first connected one.
    pub device_id: Option<String>,
    pub name: String,
    pub busy: bool,
    pub error: Option<TuxError>,
    /// Name of the profile just saved.
    pub saved: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub report: ApplyReport,
    pub device_name: String,
}

/// Per-profile UI state (ProfileItem).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ItemUi {
    pub target: Option<String>,
    pub busy: bool,
    pub error: Option<TuxError>,
    pub report: Option<Report>,
    pub renaming: Option<String>,
    pub confirm_delete: bool,
}

#[derive(Debug, Default)]
pub struct ProfilesState {
    /// `None` until the first list arrives.
    pub list: Option<Vec<Profile>>,
    pub error: Option<TuxError>,
    pub save: SaveForm,
    pub items: HashMap<String, ItemUi>,
    list_generation: u64,
}

fn clamp_name(s: &str) -> String {
    s.chars().take(NAME_MAX).collect()
}

pub fn connected(devices: &[DeviceEntry]) -> Vec<&DeviceEntry> {
    devices.iter().filter(|e| e.connected).collect()
}

impl ProfilesState {
    pub fn begin_list(&mut self) -> u64 {
        self.list_generation += 1;
        self.list_generation
    }

    pub fn finish_list(&mut self, generation: u64, result: Result<Vec<Profile>, TuxError>) {
        if generation != self.list_generation {
            return;
        }
        match result {
            Ok(list) => {
                self.items.retain(|id, _| list.iter().any(|p| &p.id == id));
                self.list = Some(list);
                self.error = None;
            }
            Err(e) => {
                self.error = Some(e);
                self.list.get_or_insert_with(Vec::new);
            }
        }
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.list.as_ref()?.iter().find(|p| p.id == id)
    }

    pub fn item(&self, id: &str) -> ItemUi {
        self.items.get(id).cloned().unwrap_or_default()
    }

    fn item_mut(&mut self, id: &str) -> &mut ItemUi {
        self.items.entry(id.to_owned()).or_default()
    }

    // ------------------------------------------------------------ save form

    pub fn save_device(&self, devices: &[DeviceEntry]) -> Option<String> {
        let conn = connected(devices);
        match &self.save.device_id {
            Some(id) if conn.iter().any(|e| &e.device.id == id) => Some(id.clone()),
            _ => conn.first().map(|e| e.device.id.clone()),
        }
    }

    pub fn set_save_device(&mut self, id: String) {
        self.save.device_id = Some(id);
    }

    pub fn set_save_name(&mut self, name: &str) {
        self.save.name = clamp_name(name);
    }

    pub fn can_save(&self, devices: &[DeviceEntry]) -> bool {
        !self.save.busy && !self.save.name.trim().is_empty() && self.save_device(devices).is_some()
    }

    /// Starts a save: returns the device and trimmed name, or `None`.
    pub fn begin_save(&mut self, devices: &[DeviceEntry]) -> Option<(String, String)> {
        if !self.can_save(devices) {
            return None;
        }
        let device = self.save_device(devices)?;
        self.save.busy = true;
        self.save.error = None;
        self.save.saved = None;
        Some((device, self.save.name.trim().to_owned()))
    }

    /// Returns whether the list should be reloaded.
    pub fn finish_save(&mut self, result: Result<Profile, TuxError>) -> bool {
        self.save.busy = false;
        match result {
            Ok(p) => {
                self.save.saved = Some(p.name);
                self.save.name.clear();
                true
            }
            Err(e) => {
                self.save.error = Some(e);
                false
            }
        }
    }

    // ---------------------------------------------------------------- apply

    /// The device a profile applies to: the picked one, else its own device
    /// if connected, else the first connected device.
    pub fn target(&self, profile: &Profile, devices: &[DeviceEntry]) -> Option<String> {
        let conn = connected(devices);
        if let Some(t) = self.items.get(&profile.id).and_then(|i| i.target.as_ref())
            && conn.iter().any(|e| &e.device.id == t)
        {
            return Some(t.clone());
        }
        let own = profile
            .device_id
            .as_deref()
            .filter(|id| conn.iter().any(|e| e.device.id == *id));
        own.map(str::to_owned)
            .or_else(|| conn.first().map(|e| e.device.id.clone()))
    }

    pub fn set_target(&mut self, profile_id: &str, device_id: String) {
        self.item_mut(profile_id).target = Some(device_id);
    }

    pub fn begin_apply(&mut self, profile_id: &str, devices: &[DeviceEntry]) -> Option<String> {
        let profile = self.profile(profile_id)?.clone();
        let target = self.target(&profile, devices)?;
        let item = self.item_mut(profile_id);
        if item.busy {
            return None;
        }
        item.busy = true;
        item.error = None;
        item.report = None;
        Some(target)
    }

    pub fn finish_apply(
        &mut self,
        profile_id: &str,
        device_name: String,
        result: Result<ApplyReport, TuxError>,
    ) {
        let item = self.item_mut(profile_id);
        item.busy = false;
        match result {
            Ok(report) => {
                item.report = Some(Report {
                    report,
                    device_name,
                })
            }
            Err(e) => item.error = Some(e),
        }
    }

    // --------------------------------------------------------------- rename

    pub fn start_rename(&mut self, id: &str) {
        if let Some(name) = self.profile(id).map(|p| p.name.clone()) {
            self.item_mut(id).renaming = Some(name);
        }
    }

    pub fn edit_rename(&mut self, id: &str, text: &str) {
        let item = self.item_mut(id);
        if item.renaming.is_some() {
            item.renaming = Some(clamp_name(text));
        }
    }

    pub fn cancel_rename(&mut self, id: &str) {
        self.item_mut(id).renaming = None;
    }

    /// The profile with its new name, to save; `None` if nothing to do.
    pub fn begin_rename(&mut self, id: &str) -> Option<Profile> {
        let next = self.items.get(id)?.renaming.as_deref()?.trim().to_owned();
        if next.is_empty() || self.items.get(id).is_some_and(|i| i.busy) {
            return None;
        }
        let mut p = self.profile(id)?.clone();
        p.name = next;
        let item = self.item_mut(id);
        item.busy = true;
        item.error = None;
        Some(p)
    }

    /// Returns whether the list should be reloaded.
    pub fn finish_rename(&mut self, id: &str, result: Result<Profile, TuxError>) -> bool {
        let item = self.item_mut(id);
        item.busy = false;
        match result {
            Ok(_) => {
                item.renaming = None;
                true
            }
            Err(e) => {
                item.error = Some(e);
                false
            }
        }
    }

    // --------------------------------------------------------------- delete

    pub fn ask_delete(&mut self, id: &str) {
        if self.profile(id).is_some() {
            self.item_mut(id).confirm_delete = true;
        }
    }

    pub fn cancel_delete(&mut self, id: &str) {
        self.item_mut(id).confirm_delete = false;
    }

    /// Only after confirmation.
    pub fn begin_delete(&mut self, id: &str) -> bool {
        let item = self.item_mut(id);
        if !item.confirm_delete || item.busy {
            return false;
        }
        item.confirm_delete = false;
        item.busy = true;
        item.error = None;
        true
    }

    /// Returns whether the list should be reloaded.
    pub fn finish_delete(&mut self, id: &str, result: Result<(), TuxError>) -> bool {
        let item = self.item_mut(id);
        item.busy = false;
        match result {
            Ok(()) => true,
            Err(e) => {
                item.error = Some(e);
                false
            }
        }
    }
}

// ------------------------------------------------------------ formatting

/// "Backend unavailable: The daemon is …" (InlineError).
pub fn inline_error(e: &TuxError) -> String {
    format!("{}: {}", error_title(e.kind), error_message(e))
}

pub fn zone_label(zone: LightingZone) -> &'static str {
    match zone {
        LightingZone::Main => "Main",
        LightingZone::Logo => "Logo",
        LightingZone::Scroll => "Scroll wheel",
        LightingZone::Backlight => "Backlight",
        LightingZone::Left => "Left side",
        LightingZone::Right => "Right side",
        LightingZone::Charging => "Charging",
        LightingZone::FastCharging => "Fast charging",
        LightingZone::FullyCharged => "Fully charged",
    }
}

pub fn effect_label(e: &Effect) -> &'static str {
    match e {
        Effect::None => "Off",
        Effect::Static { .. } => "Static",
        Effect::Spectrum => "Spectrum cycle",
        Effect::Wave { .. } => "Wave",
        Effect::BreathSingle { .. } => "Breathing (one color)",
        Effect::BreathDual { .. } => "Breathing (two colors)",
        Effect::BreathRandom => "Breathing (random)",
        Effect::Reactive { .. } => "Reactive",
        Effect::StarlightSingle { .. } => "Starlight (one color)",
        Effect::StarlightDual { .. } => "Starlight (two colors)",
        Effect::StarlightRandom { .. } => "Starlight (random)",
    }
}

fn effect_colors(e: &Effect) -> Vec<Rgb> {
    match e {
        Effect::Static { color }
        | Effect::BreathSingle { color }
        | Effect::Reactive { color, .. }
        | Effect::StarlightSingle { color, .. } => vec![*color],
        Effect::BreathDual { color1, color2 } | Effect::StarlightDual { color1, color2, .. } => {
            vec![*color1, *color2]
        }
        _ => vec![],
    }
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// One-line description of a setting change.
pub fn describe_change(c: &SettingChange) -> String {
    match c {
        SettingChange::Dpi { dpi } if dpi.x == dpi.y => format!("DPI {}", dpi.x),
        SettingChange::Dpi { dpi } => format!("DPI {} × {}", dpi.x, dpi.y),
        SettingChange::DpiStages { stages } => {
            let xs: Vec<String> = stages.stages.iter().map(|s| s.x.to_string()).collect();
            format!("DPI stages: {} (active {})", xs.join(" / "), stages.active)
        }
        SettingChange::PollRate { hz } => format!("Polling rate {}", format_hz(*hz)),
        SettingChange::Brightness { zone, value } => {
            format!("{} brightness {}%", zone_label(*zone), value.round())
        }
        SettingChange::Effect { zone, effect } => {
            let colors: Vec<String> = effect_colors(effect).into_iter().map(hex).collect();
            let extra = if colors.is_empty() {
                String::new()
            } else {
                format!(" {}", colors.join(", "))
            };
            format!(
                "{} lighting: {}{extra}",
                zone_label(*zone),
                effect_label(effect)
            )
        }
        SettingChange::IdleTime { seconds } => format!("Sleep after {}", format_duration(*seconds)),
        SettingChange::LowBatteryThreshold { percent } => {
            format!("Low-battery warning at {percent}%")
        }
    }
}

/// "Profile applied to X: 1 applied, 2 unchanged, 0 failed."
pub fn report_title(r: &Report) -> String {
    let (a, u, f) = (
        r.report.applied.len(),
        r.report.unchanged.len(),
        r.report.failed.len(),
    );
    let summary = if f > 0 {
        format!("Applied with {f} failure{}", if f == 1 { "" } else { "s" })
    } else {
        "Profile applied".to_owned()
    };
    format!(
        "{summary} to {}: {a} applied, {u} unchanged, {f} failed.",
        r.device_name
    )
}

pub fn report_lines(r: &ApplyReport) -> (String, String, String) {
    let join = |v: Vec<String>| v.join("\n");
    (
        join(r.applied.iter().map(describe_change).collect()),
        join(r.unchanged.iter().map(describe_change).collect()),
        join(
            r.failed
                .iter()
                .map(|f| {
                    format!(
                        "{}: {}, {}",
                        describe_change(&f.change),
                        error_title(f.error.kind),
                        error_message(&f.error)
                    )
                })
                .collect(),
        ),
    )
}

/// "3 settings · for Cobra · updated 2026-12-26 21:05 UTC".
pub fn profile_meta(p: &Profile, devices: &[DeviceEntry]) -> String {
    let n = p.settings.len();
    let target = p
        .device_id
        .as_deref()
        .and_then(|id| devices.iter().find(|e| e.device.id == id))
        .map(|e| display_name(&e.device.name))
        .or_else(|| p.device_id.clone())
        .unwrap_or_else(|| "any compatible device".to_owned());
    format!(
        "{n} setting{} · for {target} · updated {}",
        if n == 1 { "" } else { "s" },
        format_timestamp(&p.updated_at)
    )
}

/// `YYYY-MM-DDTHH:MM:SS…Z` as "YYYY-MM-DD HH:MM UTC"; anything else as is.
pub fn format_timestamp(iso: &str) -> String {
    let b = iso.as_bytes();
    let ok = b.len() >= 20
        && iso.ends_with('Z')
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && iso.is_char_boundary(16);
    if ok {
        format!("{} {} UTC", &iso[..10], &iso[11..16])
    } else {
        iso.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxrazer_core::{Dpi, DpiStages, ErrorKind, FailedChange};
    use tuxrazer_mock::fixtures;

    fn entries() -> Vec<DeviceEntry> {
        fixtures::all()
            .into_iter()
            .map(|m| DeviceEntry {
                device: m.device,
                connected: true,
                state: Some(m.state),
                state_error: None,
                loading_state: false,
            })
            .collect()
    }

    fn profile(id: &str, name: &str, device: Option<&str>) -> Profile {
        Profile {
            schema_version: 1,
            id: id.into(),
            name: name.into(),
            device_id: device.map(Into::into),
            vid_pid: None,
            settings: vec![SettingChange::PollRate { hz: 500 }],
            created_at: "2026-12-26T21:05:03Z".into(),
            updated_at: "2026-12-26T21:05:03Z".into(),
        }
    }

    fn listed(profiles: Vec<Profile>) -> ProfilesState {
        let mut s = ProfilesState::default();
        let g = s.begin_list();
        s.finish_list(g, Ok(profiles));
        s
    }

    #[test]
    fn describes_every_change() {
        let red = Rgb { r: 255, g: 0, b: 0 };
        let white = Rgb {
            r: 255,
            g: 255,
            b: 255,
        };
        let cases = [
            (
                SettingChange::Dpi {
                    dpi: Dpi { x: 800, y: 800 },
                },
                "DPI 800",
            ),
            (
                SettingChange::Dpi {
                    dpi: Dpi { x: 800, y: 1600 },
                },
                "DPI 800 × 1600",
            ),
            (
                SettingChange::DpiStages {
                    stages: DpiStages {
                        active: 2,
                        stages: vec![Dpi { x: 400, y: 400 }, Dpi { x: 800, y: 800 }],
                    },
                },
                "DPI stages: 400 / 800 (active 2)",
            ),
            (SettingChange::PollRate { hz: 1000 }, "Polling rate 1 kHz"),
            (SettingChange::PollRate { hz: 500 }, "Polling rate 500 Hz"),
            (
                SettingChange::Brightness {
                    zone: LightingZone::Scroll,
                    value: 49.6,
                },
                "Scroll wheel brightness 50%",
            ),
            (
                SettingChange::Effect {
                    zone: LightingZone::Logo,
                    effect: Effect::Static { color: white },
                },
                "Logo lighting: Static #ffffff",
            ),
            (
                SettingChange::Effect {
                    zone: LightingZone::Main,
                    effect: Effect::BreathDual {
                        color1: red,
                        color2: white,
                    },
                },
                "Main lighting: Breathing (two colors) #ff0000, #ffffff",
            ),
            (
                SettingChange::Effect {
                    zone: LightingZone::Main,
                    effect: Effect::Spectrum,
                },
                "Main lighting: Spectrum cycle",
            ),
            (
                SettingChange::IdleTime { seconds: 90 },
                "Sleep after 1 min 30 s",
            ),
            (
                SettingChange::LowBatteryThreshold { percent: 10 },
                "Low-battery warning at 10%",
            ),
        ];
        for (c, want) in cases {
            assert_eq!(describe_change(&c), want);
        }
    }

    #[test]
    fn report_text() {
        let r = Report {
            report: ApplyReport {
                applied: vec![SettingChange::Effect {
                    zone: LightingZone::Logo,
                    effect: Effect::Static {
                        color: Rgb {
                            r: 255,
                            g: 255,
                            b: 255,
                        },
                    },
                }],
                unchanged: vec![
                    SettingChange::PollRate { hz: 500 },
                    SettingChange::IdleTime { seconds: 300 },
                ],
                failed: vec![FailedChange {
                    change: SettingChange::PollRate { hz: 8000 },
                    error: TuxError::new(ErrorKind::Unsupported, "No 8 kHz here"),
                }],
            },
            device_name: "Cobra".into(),
        };
        assert_eq!(
            report_title(&r),
            "Applied with 1 failure to Cobra: 1 applied, 2 unchanged, 1 failed."
        );
        let (a, u, f) = report_lines(&r.report);
        assert_eq!(a, "Logo lighting: Static #ffffff");
        assert_eq!(u.lines().count(), 2);
        assert_eq!(f, "Polling rate 8 kHz: Not supported, No 8 kHz here");
        let ok = Report {
            report: ApplyReport {
                applied: vec![],
                unchanged: vec![],
                failed: vec![],
            },
            device_name: "Cobra".into(),
        };
        assert!(report_title(&ok).starts_with("Profile applied to Cobra: 0 applied"));
    }

    #[test]
    fn save_flow() {
        let devs = entries();
        let mut s = listed(vec![]);
        assert!(!s.can_save(&devs), "needs a name");
        s.set_save_name("  ");
        assert!(s.begin_save(&devs).is_none());
        s.set_save_name(&"x".repeat(100));
        assert_eq!(s.save.name.len(), NAME_MAX);
        s.set_save_name(" Gaming ");
        s.set_save_device(fixtures::COBRA_ID.into());
        let (dev, name) = s.begin_save(&devs).unwrap();
        assert_eq!(
            (dev.as_str(), name.as_str()),
            (fixtures::COBRA_ID, "Gaming")
        );
        assert!(s.begin_save(&devs).is_none(), "busy");
        assert!(s.finish_save(Ok(profile("p1", "Gaming", Some(fixtures::COBRA_ID)))));
        assert_eq!(s.save.saved.as_deref(), Some("Gaming"));
        assert!(s.save.name.is_empty() && !s.save.busy);
        s.set_save_name("Again");
        s.begin_save(&devs);
        assert!(!s.finish_save(Err(TuxError::new(ErrorKind::Io, "disk"))));
        assert_eq!(s.save.name, "Again");
        assert!(s.save.error.is_some());
    }

    #[test]
    fn save_device_falls_back_to_first_connected() {
        let mut devs = entries();
        let mut s = ProfilesState::default();
        assert_eq!(
            s.save_device(&devs).as_deref(),
            Some(devs[0].device.id.as_str())
        );
        s.set_save_device(devs[1].device.id.clone());
        assert_eq!(s.save_device(&devs), Some(devs[1].device.id.clone()));
        devs[1].connected = false;
        assert_eq!(s.save_device(&devs), Some(devs[0].device.id.clone()));
        for d in &mut devs {
            d.connected = false;
        }
        assert_eq!(s.save_device(&devs), None);
    }

    #[test]
    fn apply_targets_and_report() {
        let mut devs = entries();
        let mut s = listed(vec![
            profile("desk", "Desk", Some(fixtures::COBRA_ID)),
            profile("any", "Any", None),
        ]);
        let desk = s.profile("desk").unwrap().clone();
        assert_eq!(s.target(&desk, &devs).as_deref(), Some(fixtures::COBRA_ID));
        let any = s.profile("any").unwrap().clone();
        assert_eq!(s.target(&any, &devs), Some(devs[0].device.id.clone()));
        // Own device gone: first connected; a pick wins while connected.
        let cobra = devs
            .iter_mut()
            .find(|e| e.device.id == fixtures::COBRA_ID)
            .unwrap();
        cobra.connected = false;
        assert_ne!(s.target(&desk, &devs).as_deref(), Some(fixtures::COBRA_ID));
        s.set_target("desk", fixtures::DOCK_ID.into());
        assert_eq!(s.target(&desk, &devs).as_deref(), Some(fixtures::DOCK_ID));

        let t = s.begin_apply("desk", &devs).unwrap();
        assert_eq!(t, fixtures::DOCK_ID);
        assert!(s.begin_apply("desk", &devs).is_none(), "busy");
        s.finish_apply(
            "desk",
            "Dock".into(),
            Ok(ApplyReport {
                applied: vec![],
                unchanged: vec![],
                failed: vec![],
            }),
        );
        assert!(s.item("desk").report.is_some());
        s.begin_apply("desk", &devs);
        assert!(s.item("desk").report.is_none(), "cleared on a new apply");
        s.finish_apply(
            "desk",
            "Dock".into(),
            Err(TuxError::new(ErrorKind::BackendUnavailable, "down")),
        );
        let item = s.item("desk");
        assert_eq!(
            inline_error(item.error.as_ref().unwrap()),
            "Backend unavailable: down"
        );
        assert!(s.begin_apply("missing", &devs).is_none());
    }

    #[test]
    fn rename_and_delete() {
        let mut s = listed(vec![profile("night", "Night", None)]);
        assert!(s.begin_rename("night").is_none());
        s.start_rename("night");
        assert_eq!(s.item("night").renaming.as_deref(), Some("Night"));
        s.edit_rename("night", "  ");
        assert!(s.begin_rename("night").is_none(), "empty name");
        s.edit_rename("night", " Late ");
        let p = s.begin_rename("night").unwrap();
        assert_eq!(p.name, "Late");
        assert_eq!(p.id, "night");
        assert!(s.finish_rename("night", Ok(p)));
        assert!(s.item("night").renaming.is_none());
        s.start_rename("night");
        s.cancel_rename("night");
        assert!(s.item("night").renaming.is_none());

        assert!(!s.begin_delete("night"), "needs confirmation");
        s.ask_delete("night");
        s.cancel_delete("night");
        assert!(!s.begin_delete("night"));
        s.ask_delete("night");
        assert!(s.begin_delete("night"));
        assert!(s.finish_delete("night", Ok(())));
        let g = s.begin_list();
        s.finish_list(g, Ok(vec![]));
        assert!(s.items.is_empty(), "state of removed profiles is dropped");
    }

    #[test]
    fn list_errors_and_stale_results() {
        let mut s = ProfilesState::default();
        let old = s.begin_list();
        let new = s.begin_list();
        s.finish_list(old, Ok(vec![profile("a", "A", None)]));
        assert!(s.list.is_none());
        s.finish_list(new, Err(TuxError::new(ErrorKind::Io, "unreadable")));
        assert_eq!(s.list.as_deref(), Some(&[][..]));
        assert!(s.error.is_some());
    }

    #[test]
    fn meta_and_timestamps() {
        let devs = entries();
        let p = profile("a", "A", Some(fixtures::COBRA_ID));
        let name = display_name(
            &devs
                .iter()
                .find(|e| e.device.id == fixtures::COBRA_ID)
                .unwrap()
                .device
                .name,
        );
        assert_eq!(
            profile_meta(&p, &devs),
            format!("1 setting · for {name} · updated 2026-12-26 21:05 UTC")
        );
        let mut q = profile("b", "B", Some("gone"));
        q.settings.push(SettingChange::PollRate { hz: 125 });
        assert!(profile_meta(&q, &devs).starts_with("2 settings · for gone"));
        let r = profile("c", "C", None);
        assert!(profile_meta(&r, &devs).contains("for any compatible device"));
        assert_eq!(format_timestamp("garbage"), "garbage");
    }
}
