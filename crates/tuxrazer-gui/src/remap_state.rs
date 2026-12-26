// SPDX-License-Identifier: GPL-3.0-or-later
//! The Buttons tab's state (ButtonsSection.tsx): remap profiles for the
//! device on screen, edited as a local draft and applied only on request.
//! Pure; remap_ctl.rs does the I/O.

use crate::remap::{
    LEFT, ProfileIssue, new_remap_profile, profile_changed, profile_issues, set_binding,
};
use crate::state::{AppState, Effect};
use std::collections::{HashMap, HashSet};
use tuxrazer_core::TuxError;
use tuxrazer_core::remap::{DeviceRemapState, RemapAction, RemapInput, RemapProfile, RemapStatus};

/// What a "Discard unsaved changes?" confirmation goes on to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    Select(String),
    New,
    Duplicate,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Confirm {
    Left(RemapInput),
    Discard(Pending),
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    New,
    Rename,
}

/// Result of the status + device state + profile list load.
pub type RemapLoad = Result<(RemapStatus, DeviceRemapState, Vec<RemapProfile>), TuxError>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ButtonsState {
    /// The device these belong to.
    pub device_id: Option<String>,
    pub generation: u64,
    /// The first load picked the active profile.
    pub loaded: bool,
    pub status: Option<RemapStatus>,
    pub remap: Option<DeviceRemapState>,
    pub profiles: Vec<RemapProfile>,
    pub selected_id: Option<String>,
    pub draft: Option<RemapProfile>,
    pub load_error: Option<TuxError>,
    pub error: Option<TuxError>,
    pub busy: bool,
    pub message: Option<String>,
    /// The binding editor is open for this input.
    pub editing: Option<RemapInput>,
    pub editor: Option<crate::remap_edit::EditorState>,
    pub confirm: Option<Confirm>,
    pub naming: Option<Naming>,
    /// `updated_at` of each profile as applied in this session.
    pub applied_version: HashMap<String, String>,
    /// Key list search and "Remapped only" filter.
    pub key_query: String,
    pub only_remapped: bool,
    /// Hyprland helper: classic syntax, edited lines by key, last copied.
    pub hypr_conf: bool,
    pub hypr_edits: HashMap<String, String>,
    pub hypr_copied: Option<String>,
}

impl ButtonsState {
    pub fn for_device(id: &str, generation: u64) -> Self {
        Self {
            device_id: Some(id.to_owned()),
            generation,
            ..Default::default()
        }
    }

    /// Whether the tab has something to show (inputs, or a load error).
    pub fn available(&self) -> bool {
        (self.load_error.is_some() && self.remap.is_none())
            || (self.status.is_some() && self.remap.as_ref().is_some_and(|r| !r.inputs.is_empty()))
    }

    pub fn inputs(&self) -> &[RemapInput] {
        self.remap.as_ref().map_or(&[], |r| r.inputs.as_slice())
    }

    fn choose(&mut self, id: Option<&str>) {
        let p = self
            .profiles
            .iter()
            .find(|p| Some(p.id.as_str()) == id)
            .or(self.profiles.first())
            .cloned();
        self.selected_id = p.as_ref().map(|p| p.id.clone());
        self.draft = p;
    }

    /// First load picks the active profile; later loads keep the selection
    /// and draft (if the selected profile still exists).
    pub fn finish_load(&mut self, result: RemapLoad) {
        match result {
            Ok((status, remap, profiles)) => {
                let active = remap.active_profile_id.clone();
                self.status = Some(status);
                self.remap = Some(remap);
                self.profiles = profiles;
                self.load_error = None;
                if !self.loaded {
                    self.loaded = true;
                    self.choose(active.as_deref());
                } else if self.saved().is_none() {
                    let keep = self.selected_id.clone();
                    self.choose(keep.as_deref());
                }
            }
            Err(e) => self.load_error = Some(e),
        }
    }

    pub fn saved(&self) -> Option<&RemapProfile> {
        let id = self.selected_id.as_deref()?;
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn active(&self) -> Option<&RemapProfile> {
        let id = self.remap.as_ref()?.active_profile_id.as_deref()?;
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn dirty(&self) -> bool {
        match (&self.draft, self.saved()) {
            (Some(d), Some(s)) => profile_changed(d, s),
            _ => false,
        }
    }

    pub fn issues(&self) -> Vec<ProfileIssue> {
        self.draft
            .as_ref()
            .map(|d| profile_issues(d, self.inputs(), self.status.as_ref()))
            .unwrap_or_default()
    }

    pub fn running(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|s| s.installed && s.daemon_running)
    }

    pub fn is_active(&self) -> bool {
        self.remap.as_ref().is_some_and(|r| {
            r.active_profile_id.is_some() || r.injection_state.as_deref() == Some("RUNNING")
        })
    }

    /// The applied profile was saved again since it was applied.
    pub fn stale_applied(&self) -> bool {
        let Some(saved) = self.saved() else {
            return false;
        };
        let active = self
            .remap
            .as_ref()
            .and_then(|r| r.active_profile_id.as_deref());
        Some(saved.id.as_str()) == active
            && self
                .applied_version
                .get(&saved.id)
                .is_some_and(|v| *v != saved.updated_at)
    }

    /// Inputs whose binding differs from the saved profile.
    pub fn changed(&self) -> HashSet<String> {
        let find = |p: Option<&RemapProfile>, code: &str| {
            p.and_then(|p| p.bindings.iter().find(|b| b.input == code))
                .map(|b| b.action.clone())
        };
        self.inputs()
            .iter()
            .filter(|i| find(self.draft.as_ref(), &i.code) != find(self.saved(), &i.code))
            .map(|i| i.code.clone())
            .collect()
    }

    pub fn binding(&self, code: &str) -> Option<&RemapAction> {
        self.draft
            .as_ref()?
            .bindings
            .iter()
            .find(|b| b.input == code)
            .map(|b| &b.action)
    }

    pub fn set_action(&mut self, input: &str, action: Option<RemapAction>) {
        if let Some(d) = &mut self.draft {
            d.bindings = set_binding(&d.bindings, input, action);
        }
    }

    /// Opens the editor; the left button asks first.
    pub fn edit(&mut self, code: &str) {
        let Some(input) = self.inputs().iter().find(|i| i.code == code).cloned() else {
            return;
        };
        if self.busy || self.draft.is_none() {
            return;
        }
        if input.code == LEFT {
            self.confirm = Some(Confirm::Left(input));
        } else {
            self.open_editor(input);
        }
    }

    pub fn open_editor(&mut self, input: RemapInput) {
        let action = self.binding(&input.code).cloned();
        self.editor = Some(crate::remap_edit::EditorState::new(&input, action.as_ref()));
        self.editing = Some(input);
    }

    pub fn close_editor(&mut self) {
        self.editing = None;
        self.editor = None;
    }

    /// Asks before leaving unsaved changes. Returns the step to run now.
    pub fn guard(&mut self, then: Pending) -> Option<Pending> {
        if self.busy {
            return None;
        }
        if self.dirty() {
            self.confirm = Some(Confirm::Discard(then));
            None
        } else {
            Some(then)
        }
    }

    /// Runs a guarded step that needs no I/O; returns it otherwise.
    pub fn run_pending(&mut self, p: Pending) -> Option<Pending> {
        match p {
            Pending::Select(id) => {
                self.choose(Some(&id));
                None
            }
            Pending::New => {
                self.naming = Some(Naming::New);
                None
            }
            Pending::Duplicate => Some(Pending::Duplicate),
        }
    }

    pub fn discard(&mut self) {
        self.draft = self.saved().cloned();
    }

    /// Marks an action as running. False if one already is.
    pub fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.error = None;
        self.message = None;
        true
    }

    pub fn finish(&mut self, r: Result<Option<String>, TuxError>) {
        self.busy = false;
        match r {
            Ok(m) => self.message = m,
            Err(e) => self.error = Some(e),
        }
    }

    /// A save returned `p`: keep the list sorted by name.
    pub fn store_saved(&mut self, p: &RemapProfile) {
        self.profiles.retain(|x| x.id != p.id);
        self.profiles.push(p.clone());
        self.profiles.sort_by(|a, b| a.name.cmp(&b.name));
    }

    /// Selects a freshly saved profile.
    pub fn select_saved(&mut self, p: &RemapProfile) {
        self.store_saved(p);
        self.selected_id = Some(p.id.clone());
        self.draft = Some(p.clone());
    }

    pub fn renamed(&mut self, p: &RemapProfile) {
        self.store_saved(p);
        if let Some(d) = &mut self.draft {
            d.name = p.name.clone();
            d.updated_at = p.updated_at.clone();
        }
    }

    pub fn removed(&mut self, id: &str, remap: Option<DeviceRemapState>) {
        self.profiles.retain(|p| p.id != id);
        let active = self
            .remap
            .as_ref()
            .and_then(|r| r.active_profile_id.clone());
        let next = if active.as_deref() == Some(id) {
            None
        } else {
            active
        };
        self.choose(next.as_deref());
        if let Some(r) = remap {
            self.remap = Some(r);
        }
    }

    pub fn applied(&mut self, p: &RemapProfile, remap: DeviceRemapState) {
        self.remap = Some(remap);
        self.applied_version
            .insert(p.id.clone(), p.updated_at.clone());
    }

    /// A new profile for this device (`bindings` copied for Duplicate).
    pub fn new_profile(
        &self,
        name: &str,
        bindings: Vec<tuxrazer_core::remap::Binding>,
    ) -> Option<RemapProfile> {
        let id = self.device_id.as_deref()?;
        // The store sets the timestamps.
        Some(new_remap_profile(id, name, bindings, ""))
    }
}

impl AppState {
    /// Whether the selected device is a dock with a mouse on it (Buttons
    /// are set up on the mouse).
    pub fn selected_docked(&self) -> bool {
        self.selected().is_some_and(|e| {
            e.connected
                && self.devices.iter().any(|c| {
                    c.connected
                        && c.device.parent_id.as_deref() == Some(e.device.id.as_str())
                        && c.device.id != e.device.id
                })
        })
    }

    /// Starts the Buttons tab's load when the device on screen changes.
    pub(crate) fn remap_effect(&mut self) -> Vec<Effect> {
        let Some(id) = self.selected_id.clone() else {
            return vec![];
        };
        if self.buttons.device_id.as_deref() == Some(id.as_str()) {
            return vec![];
        }
        let next = self.buttons.generation + 1;
        let conf = self.buttons.hypr_conf;
        self.buttons = crate::remap_state::ButtonsState::for_device(&id, next);
        self.buttons.hypr_conf = conf;
        vec![Effect::LoadRemap(id)]
    }

    /// A device came back: re-check its remap state if it is on screen.
    pub(crate) fn remap_replugged(&mut self, id: &str) -> Vec<Effect> {
        if self.buttons.device_id.as_deref() == Some(id) {
            self.invalidate_remap()
        } else {
            self.remap_effect()
        }
    }

    /// appStore.invalidateRemap: re-reads status and device state, keeping
    /// the selection and draft.
    pub fn invalidate_remap(&mut self) -> Vec<Effect> {
        match self.buttons.device_id.clone() {
            Some(id) => vec![Effect::LoadRemap(id)],
            None => self.remap_effect(),
        }
    }

    /// The load for `id` finished; ignored if the screen moved on.
    pub fn finish_remap_load(&mut self, id: &str, generation: u64, result: RemapLoad) {
        if self.buttons.device_id.as_deref() == Some(id) && self.buttons.generation == generation {
            self.buttons.finish_load(result);
        }
    }

    /// The Buttons tab is listed (DeviceDetail: docked || remapAvailable).
    pub fn buttons_tab(&self) -> bool {
        let Some(e) = self.selected() else {
            return false;
        };
        self.selected_docked()
            || (e.connected
                && self.buttons.device_id.as_deref() == Some(e.device.id.as_str())
                && self.buttons.available())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tuxrazer_core::remap::{Binding, InputKind};
    use tuxrazer_core::{ErrorKind, remap::REMAP_SCHEMA_VERSION};

    pub fn status(running: bool) -> RemapStatus {
        RemapStatus {
            installed: true,
            daemon_running: running,
            version: Some("2.1.1".into()),
            gestures_supported: true,
            detail: None,
        }
    }

    pub fn input(code: &str, label: &str, kind: InputKind) -> RemapInput {
        RemapInput {
            code: code.into(),
            kind,
            label: label.into(),
            gesture_capable: kind == InputKind::MouseButton,
            requires_driver_mode: false,
        }
    }

    pub fn mouse_inputs() -> Vec<RemapInput> {
        [
            ("BTN_LEFT", "Left button"),
            ("BTN_RIGHT", "Right button"),
            ("BTN_MIDDLE", "Wheel click"),
            ("BTN_SIDE", "Back"),
            ("BTN_EXTRA", "Forward"),
        ]
        .into_iter()
        .map(|(c, l)| input(c, l, InputKind::MouseButton))
        .collect()
    }

    pub fn remap(active: Option<&str>, inputs: Vec<RemapInput>) -> DeviceRemapState {
        DeviceRemapState {
            device_id: "MOCKCOBRAHS0001".into(),
            group: Some("Razer Cobra".into()),
            inputs,
            active_profile_id: active.map(Into::into),
            injection_state: active.map(|_| "RUNNING".into()),
            driver_mode: None,
            preset_stale: false,
            dpi_cycle_note: None,
        }
    }

    pub fn profile(id: &str, name: &str, bindings: Vec<Binding>) -> RemapProfile {
        RemapProfile {
            schema_version: REMAP_SCHEMA_VERSION,
            id: id.into(),
            name: name.into(),
            device_id: "MOCKCOBRAHS0001".into(),
            bindings,
            created_at: "t0".into(),
            updated_at: "t0".into(),
        }
    }

    fn keys(input: &str, combo: &[&str]) -> Binding {
        Binding {
            input: input.into(),
            action: RemapAction::Keys {
                combo: combo.iter().map(|s| (*s).into()).collect(),
            },
        }
    }

    pub fn loaded() -> ButtonsState {
        let mut b = ButtonsState::for_device("MOCKCOBRAHS0001", 1);
        b.finish_load(Ok((
            status(true),
            remap(Some("p2"), mouse_inputs()),
            vec![
                profile("p1", "Browsing", vec![]),
                profile(
                    "p2",
                    "Gaming",
                    vec![keys("BTN_SIDE", &["KEY_LEFTCTRL", "KEY_C"])],
                ),
            ],
        )));
        b
    }

    #[test]
    fn first_load_picks_the_active_profile_and_reloads_keep_the_draft() {
        let mut b = loaded();
        assert!(b.available());
        assert_eq!(b.selected_id.as_deref(), Some("p2"));
        assert_eq!(b.active().map(|p| p.name.as_str()), Some("Gaming"));
        b.set_action("BTN_EXTRA", Some(RemapAction::Disable));
        assert!(b.dirty());
        assert_eq!(b.changed(), HashSet::from(["BTN_EXTRA".to_owned()]));
        let profiles = b.profiles.clone();
        b.finish_load(Ok((status(true), remap(None, mouse_inputs()), profiles)));
        assert!(b.dirty(), "draft kept");
        assert!(!b.is_active());
    }

    #[test]
    fn availability_follows_inputs_or_a_load_error() {
        let mut b = ButtonsState::for_device("X", 1);
        assert!(!b.available());
        b.finish_load(Ok((status(true), remap(None, vec![]), vec![])));
        assert!(!b.available(), "no inputs");
        let mut b = ButtonsState::for_device("X", 1);
        b.finish_load(Err(TuxError::new(ErrorKind::Io, "boom")));
        assert!(b.available(), "the error is shown");
    }

    #[test]
    fn guard_asks_before_dropping_edits() {
        let mut b = loaded();
        assert_eq!(
            b.guard(Pending::Select("p1".into())),
            Some(Pending::Select("p1".into()))
        );
        b.set_action("BTN_EXTRA", Some(RemapAction::Disable));
        assert_eq!(b.guard(Pending::New), None);
        assert_eq!(b.confirm, Some(Confirm::Discard(Pending::New)));
        b.confirm = None;
        assert!(b.run_pending(Pending::New).is_none());
        assert_eq!(b.naming, Some(Naming::New));
        b.discard();
        assert!(!b.dirty());
        b.run_pending(Pending::Select("p1".into()));
        assert_eq!(b.draft.as_ref().map(|d| d.name.as_str()), Some("Browsing"));
    }

    #[test]
    fn left_button_asks_first() {
        let mut b = loaded();
        b.edit("BTN_LEFT");
        assert!(matches!(b.confirm, Some(Confirm::Left(_))));
        assert!(b.editing.is_none());
        b.edit("BTN_SIDE");
        assert_eq!(
            b.editing.as_ref().map(|i| i.code.as_str()),
            Some("BTN_SIDE")
        );
        b.edit("BTN_NOPE");
    }

    #[test]
    fn stale_applied_and_removal() {
        let mut b = loaded();
        let p = b.saved().unwrap().clone();
        b.applied(&p, remap(Some("p2"), mouse_inputs()));
        assert!(!b.stale_applied());
        let mut newer = p.clone();
        newer.updated_at = "t1".into();
        b.store_saved(&newer);
        assert!(b.stale_applied());
        b.removed("p2", Some(remap(None, mouse_inputs())));
        assert_eq!(b.selected_id.as_deref(), Some("p1"));
        assert_eq!(b.profiles.len(), 1);
    }

    #[test]
    fn both_clicks_disabled_is_an_issue() {
        let mut b = loaded();
        b.set_action("BTN_LEFT", Some(RemapAction::Disable));
        b.set_action("BTN_RIGHT", Some(RemapAction::Disable));
        assert!(
            b.issues()
                .iter()
                .any(|i| i.message.contains("cannot both be disabled"))
        );
    }

    #[test]
    fn app_state_loads_once_per_device_and_drops_late_results() {
        let mut s = AppState::new(true);
        s.selected_id = Some("A".into());
        assert_eq!(s.remap_effect(), vec![Effect::LoadRemap("A".into())]);
        assert!(s.remap_effect().is_empty());
        let g = s.buttons.generation;
        s.selected_id = Some("B".into());
        s.remap_effect();
        s.finish_remap_load(
            "A",
            g,
            Ok((status(true), remap(None, mouse_inputs()), vec![])),
        );
        assert!(s.buttons.remap.is_none(), "late result for A ignored");
        assert_eq!(s.invalidate_remap(), vec![Effect::LoadRemap("B".into())]);
    }
}
