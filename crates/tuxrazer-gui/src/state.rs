// SPDX-License-Identifier: GPL-3.0-or-later
//! UI state and its transitions, ported from ui/src/store/appStore.ts
//! (lighting in lighting.rs, remapping in remap_state.rs). Pure: methods
//! return the follow-up work (`Effect`) instead of doing I/O.

use crate::forms::{CardKind, Forms};
use std::collections::HashMap;
use tuxrazer_core::{BackendStatus, Device, DeviceEvent, DeviceState, ErrorKind, TuxError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Loading,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Devices,
    Profiles,
    Diagnostics,
}

impl View {
    pub fn index(self) -> i32 {
        match self {
            View::Devices => 0,
            View::Profiles => 1,
            View::Diagnostics => 2,
        }
    }
    pub fn from_index(i: i32) -> Self {
        match i {
            1 => View::Profiles,
            2 => View::Diagnostics,
            _ => View::Devices,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Performance,
    Lighting,
    Buttons,
}

impl Tab {
    pub fn id(self) -> &'static str {
        match self {
            Tab::Performance => "performance",
            Tab::Lighting => "lighting",
            Tab::Buttons => "buttons",
        }
    }
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "performance" => Some(Tab::Performance),
            "lighting" => Some(Tab::Lighting),
            "buttons" => Some(Tab::Buttons),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceEntry {
    pub device: Device,
    /// False after a `Removed` event or a `Disconnected` error; the last
    /// state is kept.
    pub connected: bool,
    pub state: Option<DeviceState>,
    pub state_error: Option<TuxError>,
    pub loading_state: bool,
}

impl DeviceEntry {
    fn new(device: Device) -> Self {
        Self {
            device,
            connected: true,
            state: None,
            state_error: None,
            loading_state: true,
        }
    }
}

/// A decoded product photo (RGBA8).
#[derive(Clone)]
pub struct Photo {
    pub pixels: slint::SharedPixelBuffer<slint::Rgba8Pixel>,
}

impl std::fmt::Debug for Photo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Photo({}x{})", self.pixels.width(), self.pixels.height())
    }
}

/// Follow-up work requested by a state transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Reload,
    Refresh(String),
    LoadPhoto(String),
    /// Lighting overrides and image URL (config file and daemon, no writes).
    LoadLighting(String),
    /// Remap status, inputs and profiles of the device on screen.
    LoadRemap(String),
}

/// Result of the backend-status + device-list part of a load.
#[derive(Debug, Clone)]
pub enum LoadOutcome {
    StatusFailed(TuxError),
    Unavailable(BackendStatus),
    ListFailed(BackendStatus, TuxError),
    Listed(BackendStatus, Vec<Device>),
}

#[derive(Debug, Default)]
pub struct AppState {
    pub phase: Phase,
    pub backend: Option<BackendStatus>,
    pub backend_down: bool,
    /// Error from backend status or the device list that is not "backend down".
    pub list_error: Option<TuxError>,
    pub devices: Vec<DeviceEntry>,
    pub selected_id: Option<String>,
    pub view: View,
    /// Preferred device tab; carries over between devices that have it.
    pub tab: Tab,
    pub forms: Forms,
    /// Whether the simulated backend is in use (Simulated chip).
    pub simulated: bool,
    /// Decoded photos by device id; `None` = looked up, none available.
    pub photos: HashMap<String, Option<Photo>>,
    pub profiles: crate::profiles::ProfilesState,
    pub diag: crate::diagnostics::DiagState,
    pub images: crate::image_prompt::ImagesUi,
    /// Lighting state per device id (lighting.rs).
    pub lighting: HashMap<String, crate::lighting::DeviceLighting>,
    pub lighting_forms: crate::lighting::LightingForms,
    /// The Buttons tab of the device on screen (remap_state.rs).
    pub buttons: crate::remap_state::ButtonsState,
    load_generation: u64,
}

impl AppState {
    pub fn new(simulated: bool) -> Self {
        Self {
            simulated,
            ..Default::default()
        }
    }

    pub fn entry(&self, id: &str) -> Option<&DeviceEntry> {
        self.devices.iter().find(|e| e.device.id == id)
    }

    fn entry_mut(&mut self, id: &str) -> Option<&mut DeviceEntry> {
        self.devices.iter_mut().find(|e| e.device.id == id)
    }

    pub fn selected(&self) -> Option<&DeviceEntry> {
        self.selected_id.as_deref().and_then(|id| self.entry(id))
    }

    /// Keeps the drafts in step with the device on screen.
    fn sync_forms(&mut self) {
        self.sync_lighting_forms();
        if self.forms.device_id != self.selected_id {
            self.forms = Forms {
                device_id: self.selected_id.clone(),
                ..Default::default()
            };
        }
    }

    pub fn set_view(&mut self, view: View) {
        self.view = view;
    }

    pub fn select(&mut self, id: &str) -> Vec<Effect> {
        if self.entry(id).is_none() {
            return vec![];
        }
        self.selected_id = Some(id.to_owned());
        self.view = View::Devices;
        self.sync_forms();
        let mut fx = self.photo_effect(id);
        fx.extend(self.remap_effect());
        fx
    }

    pub fn select_tab(&mut self, tab: Tab) {
        self.tab = tab;
    }

    fn photo_effect(&self, id: &str) -> Vec<Effect> {
        if self.photos.contains_key(id) {
            vec![]
        } else {
            vec![Effect::LoadPhoto(id.to_owned())]
        }
    }

    /// Starts a (re)load; the returned generation tags its results.
    pub fn begin_load(&mut self) -> u64 {
        self.load_generation += 1;
        self.phase = Phase::Loading;
        self.list_error = None;
        self.load_generation
    }

    /// Applies a load result. Stale generations are ignored. Returns the
    /// devices to refresh.
    pub fn finish_load(&mut self, generation: u64, outcome: LoadOutcome) -> Vec<Effect> {
        if generation != self.load_generation {
            return vec![];
        }
        self.phase = Phase::Ready;
        let backend_err = |e: &TuxError| e.kind == ErrorKind::BackendUnavailable;
        match outcome {
            LoadOutcome::StatusFailed(e) => {
                self.backend = None;
                self.backend_down = backend_err(&e);
                self.list_error = (!backend_err(&e)).then_some(e);
                vec![]
            }
            LoadOutcome::Unavailable(status) => {
                self.backend = Some(status);
                self.backend_down = true;
                vec![]
            }
            LoadOutcome::ListFailed(status, e) => {
                self.backend = Some(status);
                self.backend_down = backend_err(&e);
                self.list_error = (!backend_err(&e)).then_some(e);
                self.devices.clear();
                vec![]
            }
            LoadOutcome::Listed(status, devices) => {
                let entries: Vec<DeviceEntry> = devices
                    .into_iter()
                    .map(|device| {
                        let prev = self.entry(&device.id).and_then(|e| e.state.clone());
                        DeviceEntry {
                            state: prev,
                            ..DeviceEntry::new(device)
                        }
                    })
                    .collect();
                let keep = self
                    .selected_id
                    .as_ref()
                    .is_some_and(|s| entries.iter().any(|e| &e.device.id == s));
                if !keep {
                    self.selected_id = entries.first().map(|e| e.device.id.clone());
                }
                self.backend = Some(status);
                self.backend_down = false;
                self.list_error = None;
                self.devices = entries;
                self.sync_forms();
                let mut fx: Vec<Effect> = self
                    .devices
                    .iter()
                    .map(|e| Effect::Refresh(e.device.id.clone()))
                    .collect();
                fx.extend(
                    self.devices
                        .iter()
                        .map(|e| Effect::LoadLighting(e.device.id.clone())),
                );
                if let Some(id) = self.selected_id.clone() {
                    fx.extend(self.photo_effect(&id));
                }
                fx.extend(self.remap_effect());
                fx
            }
        }
    }

    pub fn begin_refresh(&mut self, id: &str) {
        if let Some(e) = self.entry_mut(id) {
            e.loading_state = true;
        }
    }

    pub fn finish_refresh(&mut self, id: &str, result: Result<DeviceState, TuxError>) {
        match result {
            Ok(state) => {
                self.prune_stale(id, &state);
                if let Some(e) = self.entry_mut(id) {
                    e.state = Some(state);
                    e.state_error = None;
                    e.loading_state = false;
                }
            }
            Err(err) => {
                self.note_error(&err, id);
                if let Some(e) = self.entry_mut(id) {
                    e.state_error = Some(err);
                    e.loading_state = false;
                }
            }
        }
    }

    fn note_error(&mut self, e: &TuxError, id: &str) {
        if e.kind == ErrorKind::Disconnected
            && let Some(x) = self.entry_mut(id)
        {
            x.connected = false;
        }
        if e.kind == ErrorKind::BackendUnavailable {
            self.backend_down = true;
        }
    }

    /// Marks a card as applying. Returns false if it is already applying.
    pub fn begin_apply(&mut self, id: &str, card: CardKind) -> bool {
        if self.forms.device_id.as_deref() != Some(id) {
            return false;
        }
        let c = self.forms.card_mut(card);
        if c.applying() {
            return false;
        }
        c.begin();
        true
    }

    /// One write succeeded with the re-read `state`.
    pub fn applied(&mut self, id: &str, state: DeviceState) {
        // A write that lands after the device was removed must not revive it.
        if let Some(e) = self.entry_mut(id)
            && e.connected
        {
            e.state = Some(state);
            e.state_error = None;
        }
    }

    /// A write failed. Returns whether the device should be re-read.
    pub fn apply_failed(&mut self, id: &str, e: &TuxError) -> bool {
        self.note_error(e, id);
        !matches!(
            e.kind,
            ErrorKind::Disconnected | ErrorKind::BackendUnavailable
        )
    }

    /// The whole Apply finished: settle the card and drop its draft.
    pub fn finish_apply(&mut self, id: &str, card: CardKind, result: Result<(), TuxError>) {
        if self.forms.device_id.as_deref() != Some(id) {
            return;
        }
        self.forms.card_mut(card).settle(result);
        self.forms.revert(card);
    }

    pub fn set_photo(&mut self, id: &str, photo: Option<Photo>) {
        self.photos.insert(id.to_owned(), photo);
    }

    pub fn handle_event(&mut self, event: DeviceEvent) -> Vec<Effect> {
        match event {
            DeviceEvent::Added { device } => {
                let id = device.id.clone();
                if let Some(e) = self.entry_mut(&id) {
                    e.device = device;
                    e.connected = true;
                    e.state_error = None;
                } else {
                    self.devices.push(DeviceEntry::new(device));
                }
                let mut fx = vec![
                    Effect::Refresh(id.clone()),
                    Effect::LoadLighting(id.clone()),
                ];
                if self.selected_id.is_none() {
                    self.selected_id = Some(id.clone());
                    self.sync_forms();
                    fx.extend(self.photo_effect(&id));
                }
                fx.extend(self.remap_replugged(&id));
                fx
            }
            DeviceEvent::Removed { id } => {
                if let Some(e) = self.entry_mut(&id) {
                    e.connected = false;
                }
                vec![]
            }
            DeviceEvent::StateChanged { id, state } => {
                self.prune_stale(&id, &state);
                if let Some(e) = self.entry_mut(&id) {
                    e.state = Some(state);
                    e.state_error = None;
                }
                vec![]
            }
            DeviceEvent::BackendDown { status } => {
                self.backend_down = true;
                self.backend = Some(status);
                vec![]
            }
            DeviceEvent::BackendUp { status } => {
                self.backend = Some(status);
                vec![Effect::Reload]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxrazer_mock::fixtures;

    fn status(available: bool) -> BackendStatus {
        BackendStatus {
            backend: "mock".into(),
            available,
            version: None,
            detail: None,
        }
    }

    fn devices() -> Vec<Device> {
        fixtures::all().into_iter().map(|d| d.device).collect()
    }

    fn loaded() -> AppState {
        let mut s = AppState::new(true);
        let g = s.begin_load();
        s.finish_load(g, LoadOutcome::Listed(status(true), devices()));
        s
    }

    #[test]
    fn load_selects_first_and_refreshes_all() {
        let mut s = AppState::new(true);
        let g = s.begin_load();
        assert_eq!(s.phase, Phase::Loading);
        let fx = s.finish_load(g, LoadOutcome::Listed(status(true), devices()));
        assert_eq!(s.phase, Phase::Ready);
        let first = s.devices[0].device.id.clone();
        assert_eq!(s.selected_id.as_deref(), Some(first.as_str()));
        assert_eq!(s.forms.device_id.as_deref(), Some(first.as_str()));
        let refreshes = fx
            .iter()
            .filter(|e| matches!(e, Effect::Refresh(_)))
            .count();
        assert_eq!(refreshes, s.devices.len());
        assert!(fx.contains(&Effect::LoadPhoto(first)));
    }

    #[test]
    fn stale_load_is_ignored() {
        let mut s = AppState::new(true);
        let old = s.begin_load();
        let new = s.begin_load();
        assert!(
            s.finish_load(old, LoadOutcome::Listed(status(true), devices()))
                .is_empty()
        );
        assert!(s.devices.is_empty());
        s.finish_load(new, LoadOutcome::Unavailable(status(false)));
        assert!(s.backend_down);
    }

    #[test]
    fn load_errors() {
        let mut s = AppState::new(false);
        let g = s.begin_load();
        s.finish_load(
            g,
            LoadOutcome::StatusFailed(TuxError::new(ErrorKind::BackendUnavailable, "no")),
        );
        assert!(s.backend_down);
        assert!(s.list_error.is_none());
        let g = s.begin_load();
        s.finish_load(
            g,
            LoadOutcome::ListFailed(
                status(true),
                TuxError::new(ErrorKind::PermissionDenied, "denied"),
            ),
        );
        assert!(!s.backend_down);
        assert_eq!(
            s.list_error.as_ref().map(|e| e.kind),
            Some(ErrorKind::PermissionDenied)
        );
    }

    #[test]
    fn events() {
        let mut s = loaded();
        let id = fixtures::COBRA_ID;
        assert!(
            s.handle_event(DeviceEvent::Removed { id: id.into() })
                .is_empty()
        );
        assert!(!s.entry(id).unwrap().connected);
        let dev = s.entry(id).unwrap().device.clone();
        assert_eq!(
            s.handle_event(DeviceEvent::Added { device: dev }),
            vec![Effect::Refresh(id.into()), Effect::LoadLighting(id.into())]
        );
        assert!(s.entry(id).unwrap().connected);
        let st = DeviceState {
            poll_rate: Some(125),
            ..Default::default()
        };
        s.handle_event(DeviceEvent::StateChanged {
            id: id.into(),
            state: st.clone(),
        });
        assert_eq!(s.entry(id).unwrap().state.as_ref(), Some(&st));
        s.handle_event(DeviceEvent::BackendDown {
            status: status(false),
        });
        assert!(s.backend_down);
        assert_eq!(
            s.handle_event(DeviceEvent::BackendUp {
                status: status(true)
            }),
            vec![Effect::Reload]
        );
    }

    #[test]
    fn refresh_errors_mark_disconnected() {
        let mut s = loaded();
        let id = fixtures::COBRA_ID;
        s.begin_refresh(id);
        assert!(s.entry(id).unwrap().loading_state);
        s.finish_refresh(id, Err(TuxError::new(ErrorKind::Disconnected, "gone")));
        let e = s.entry(id).unwrap();
        assert!(!e.connected && !e.loading_state);
    }

    #[test]
    fn selection_resets_forms_and_apply_is_scoped() {
        let mut s = loaded();
        let id = fixtures::COBRA_ID;
        s.select(id);
        s.forms.poll.select(500);
        assert!(s.begin_apply(id, CardKind::Poll));
        assert!(!s.begin_apply(id, CardKind::Poll), "no double apply");
        // Switching device drops the drafts; a late result is ignored.
        let other = s
            .devices
            .iter()
            .find(|e| e.device.id != id)
            .unwrap()
            .device
            .id
            .clone();
        s.select(&other);
        assert_eq!(s.forms.poll.draft, None);
        s.finish_apply(id, CardKind::Poll, Ok(()));
        assert_eq!(s.forms.poll.card.badge(false), "");
        // Writes after removal do not revive the device.
        s.handle_event(DeviceEvent::Removed { id: id.into() });
        s.applied(id, DeviceState::default());
        assert!(!s.entry(id).unwrap().connected);
    }

    #[test]
    fn photo_lookup_happens_once() {
        let mut s = loaded();
        let id = fixtures::COBRA_ID;
        assert!(s.select(id).contains(&Effect::LoadPhoto(id.into())));
        s.set_photo(id, None);
        assert!(!s.select(id).contains(&Effect::LoadPhoto(id.into())));
    }
}
