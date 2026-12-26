// SPDX-License-Identifier: GPL-3.0-or-later
//! Command logic, independent of any UI toolkit so it can be unit-tested with the mock.

use crate::dpi_cycle;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tuxrazer_core::lighting::{
    DeviceLightingPrefs, LightingPrefsStore, check_device_prefs, zones_covered_by_main,
};
use tuxrazer_core::profiles::{
    ProfileStore, check_profile, new_profile_id, now_rfc3339, plan_apply, profile_settings,
    profile_targets, validate_profile_id,
};
use tuxrazer_core::remap::{DeviceRemapState, RemapProfile, RemapStatus};
use tuxrazer_core::validate::{validate_change, validate_device_id, validate_effect_params};
use tuxrazer_core::*;
use tuxrazer_remap::RemapService;

pub struct AppCore {
    pub provider: Arc<dyn DeviceProvider>,
    profiles: Result<ProfileStore, TuxError>,
    remap: RemapService,
    lighting: Result<LightingPrefsStore, TuxError>,
    /// Last state seen per device, so the poller emits only real changes.
    last_states: Mutex<HashMap<DeviceId, DeviceState>>,
    /// Bumped whenever `last_states` gets a full read, so a DPI-only read
    /// that started before it is dropped as stale.
    states_gen: AtomicU64,
    /// State changes TuxRazer itself caused outside a command (DPI
    /// cycling); `forward_events` passes them on.
    local_events: broadcast::Sender<DeviceEvent>,
    /// TuxRazer's DPI cycling per device (`dpi_cycle`), while a profile
    /// keeps its DPI button in driver mode without binding DPI click.
    dpi_cyclers: Mutex<HashMap<DeviceId, Cycler>>,
    /// Zones covered by All LEDs that a `main` write repainted since they
    /// were last written directly: the daemon's report for them is outdated.
    repainted: Mutex<HashMap<DeviceId, Vec<LightingZone>>>,
}

struct Cycler {
    hidraw: PathBuf,
    /// `None` when the node could not be opened (see `note`).
    task: Option<tokio::task::JoinHandle<()>>,
    note: dpi_cycle::Note,
}

impl Drop for Cycler {
    fn drop(&mut self) {
        if let Some(t) = &self.task {
            t.abort();
        }
    }
}

impl AppCore {
    pub fn new(provider: Arc<dyn DeviceProvider>, profiles: TuxResult<ProfileStore>) -> Self {
        Self {
            provider,
            profiles,
            remap: RemapService::new(),
            lighting: Err(TuxError::new(
                ErrorKind::Io,
                "Lighting preferences are not available",
            )),
            last_states: Mutex::new(HashMap::new()),
            states_gen: AtomicU64::new(0),
            local_events: broadcast::channel(16).0,
            dpi_cyclers: Mutex::new(HashMap::new()),
            repainted: Mutex::new(HashMap::new()),
        }
    }

    /// Replaces the remap service (tests: fake sysfs, private bus).
    pub fn with_remap(mut self, remap: RemapService) -> Self {
        self.remap = remap;
        self
    }

    /// Sets where per-device lighting overrides are stored.
    pub fn with_lighting_prefs(mut self, store: TuxResult<LightingPrefsStore>) -> Self {
        self.lighting = store;
        self
    }

    fn store(&self) -> TuxResult<&ProfileStore> {
        self.profiles.as_ref().map_err(Clone::clone)
    }

    pub(crate) fn remember(&self, id: &str, state: &DeviceState) {
        let mut last = self.last_states.lock().unwrap_or_else(|e| e.into_inner());
        self.states_gen.fetch_add(1, Ordering::AcqRel);
        last.insert(id.to_owned(), state.clone());
    }

    pub(crate) fn local_events(&self) -> broadcast::Receiver<DeviceEvent> {
        self.local_events.subscribe()
    }

    #[cfg(test)]
    pub(crate) fn send_local(&self, ev: DeviceEvent) {
        let _ = self.local_events.send(ev);
    }

    /// Tracks which covered zones a successful write made outdated.
    fn note_write(&self, id: &str, caps: &Capabilities, change: &SettingChange) {
        let zone = match change {
            SettingChange::Brightness { zone, .. } | SettingChange::Effect { zone, .. } => *zone,
            _ => return,
        };
        let mut g = self.repainted.lock().unwrap_or_else(|e| e.into_inner());
        if zone == LightingZone::Main {
            let covered = zones_covered_by_main(caps);
            if !covered.is_empty() {
                g.insert(id.to_owned(), covered);
            }
        } else if let Some(zones) = g.get_mut(id) {
            zones.retain(|z| *z != zone);
        }
    }

    fn repainted_zones(&self, id: &str) -> Vec<LightingZone> {
        self.repainted
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    pub async fn backend_status(&self) -> BackendStatus {
        self.provider.status().await
    }

    pub async fn list_devices(&self) -> TuxResult<Vec<Device>> {
        self.provider.list_devices().await
    }

    pub async fn device(&self, id: &str) -> TuxResult<Device> {
        validate_device_id(id)?;
        if let Some(d) = self
            .provider
            .list_devices()
            .await?
            .into_iter()
            .find(|d| d.id == id)
        {
            return Ok(d);
        }
        // Let the provider tell an unplugged device (`Disconnected`) from an
        // unknown id (`NotFound`).
        let not_found = || TuxError::new(ErrorKind::NotFound, format!("Device '{id}' not found"));
        match self.provider.device_state(id).await {
            Err(e) => Err(e),
            Ok(_) => Err(not_found()),
        }
    }

    pub async fn device_state(&self, id: &str) -> TuxResult<DeviceState> {
        validate_device_id(id)?;
        let st = self.provider.device_state(id).await?;
        self.remember(id, &st);
        Ok(st)
    }

    /// Validates, writes, then re-reads the state.
    pub async fn apply_setting(&self, id: &str, change: &SettingChange) -> TuxResult<DeviceState> {
        let dev = self.device(id).await?;
        validate_change(&dev.capabilities, change)?;
        self.provider.apply(id, change).await?;
        self.note_write(id, &dev.capabilities, change);
        self.device_state(id).await
    }

    pub fn list_profiles(&self) -> TuxResult<Vec<Profile>> {
        let (ok, bad) = self.store()?.list_detailed()?;
        for (path, e) in bad {
            tracing::warn!("Skipping profile {}: {e}", path.display());
        }
        Ok(ok)
    }

    pub fn save_profile(&self, profile: &Profile) -> TuxResult<Profile> {
        if !profile.id.is_empty() {
            validate_profile_id(&profile.id)?;
        }
        for s in &profile.settings {
            match s {
                SettingChange::Effect { effect, .. } => validate_effect_params(effect)?,
                SettingChange::Brightness { value, .. }
                    if !value.is_finite() || !(0.0..=100.0).contains(value) =>
                {
                    return Err(TuxError::new(
                        ErrorKind::Invalid,
                        "Brightness must be between 0 and 100",
                    ));
                }
                _ => {}
            }
        }
        self.store()?.save(profile)
    }

    pub fn delete_profile(&self, id: &str) -> TuxResult<()> {
        self.store()?.delete(id)
    }

    /// Writes only the settings that differ from the current state. Returns
    /// the report and, if anything was written, the re-read state.
    pub async fn apply_profile(
        &self,
        profile_id: &str,
        device_id: &str,
    ) -> TuxResult<(ApplyReport, Option<DeviceState>)> {
        validate_profile_id(profile_id)?;
        let profile = self.store()?.load(profile_id)?;
        let dev = self.device(device_id).await?;
        if !profile_targets(&profile, &dev) {
            return Err(TuxError::new(
                ErrorKind::Invalid,
                "This profile was made for a different device",
            ));
        }
        let current = self.provider.device_state(device_id).await?;
        // All LEDs first, then the zones it covers (see `plan_apply`).
        let (to_write, unchanged) = plan_apply(&dev.capabilities, &current, &profile.settings);
        let mut report = ApplyReport {
            applied: vec![],
            unchanged,
            failed: vec![],
        };
        for change in to_write {
            let res = match validate_change(&dev.capabilities, &change) {
                Ok(()) => self.provider.apply(device_id, &change).await,
                Err(e) => Err(e),
            };
            match res {
                Ok(()) => {
                    self.note_write(device_id, &dev.capabilities, &change);
                    report.applied.push(change);
                }
                Err(error) => report.failed.push(FailedChange { change, error }),
            }
        }
        let state = if report.applied.is_empty() {
            None
        } else {
            self.device_state(device_id).await.ok()
        };
        Ok((report, state))
    }

    pub async fn profile_from_device(&self, device_id: &str, name: &str) -> TuxResult<Profile> {
        let dev = self.device(device_id).await?;
        let state = self.provider.device_state(device_id).await?;
        let prefs = self.stored_lighting_prefs(&dev.id);
        let now = now_rfc3339();
        let p = Profile {
            schema_version: PROFILE_SCHEMA_VERSION,
            id: new_profile_id(),
            name: name.trim().to_owned(),
            device_id: Some(dev.id.clone()),
            vid_pid: dev.vid_pid,
            settings: profile_settings(
                &dev.capabilities,
                &state,
                &prefs,
                &self.repainted_zones(&dev.id),
            ),
            created_at: now.clone(),
            updated_at: now,
        };
        check_profile(&p)?;
        Ok(p)
    }

    // --------------------------------------------------- lighting overrides

    fn lighting_store(&self) -> TuxResult<&LightingPrefsStore> {
        self.lighting.as_ref().map_err(Clone::clone)
    }

    /// Stored overrides, or none (every zone follows All LEDs) if unreadable.
    fn stored_lighting_prefs(&self, device_id: &str) -> DeviceLightingPrefs {
        self.lighting_store()
            .and_then(|s| s.get(device_id))
            .unwrap_or_else(|e| {
                tracing::warn!("Ignoring lighting preferences: {e}");
                DeviceLightingPrefs::default()
            })
    }

    /// Reads the stored overrides; never touches the device.
    pub fn lighting_prefs(&self, device_id: &str) -> TuxResult<DeviceLightingPrefs> {
        validate_device_id(device_id)?;
        self.lighting_store()?.get(device_id)
    }

    /// Stores the overrides; never touches the device.
    pub fn save_lighting_prefs(
        &self,
        device_id: &str,
        prefs: &DeviceLightingPrefs,
    ) -> TuxResult<DeviceLightingPrefs> {
        validate_device_id(device_id)?;
        check_device_prefs(prefs)?;
        self.lighting_store()?.set(device_id, prefs)
    }

    // ------------------------------------------------------------ remapping

    pub async fn remap_status(&self) -> RemapStatus {
        self.remap.status().await
    }

    /// The device and the full list (a docked device needs its dock).
    async fn device_and_all(&self, id: &str) -> TuxResult<(Device, Vec<Device>)> {
        let dev = self.device(id).await?;
        let all = self.provider.list_devices().await?;
        Ok((dev, all))
    }

    pub async fn device_remap_state(&self, device_id: &str) -> TuxResult<DeviceRemapState> {
        let (dev, all) = self.device_and_all(device_id).await?;
        let st = self.remap.device_state(&dev, &all).await?;
        Ok(self.with_cycle_note(st))
    }

    /// Starts and stops TuxRazer's DPI cycling to match the remap service
    /// (after every apply, stop, delete and re-added device). Must run
    /// inside a tokio runtime.
    pub fn sync_dpi_cycling(&self) {
        let targets = self.remap.dpi_cycle_targets();
        let mut cyclers = self.dpi_cyclers.lock().unwrap_or_else(|e| e.into_inner());
        cyclers.retain(|id, c| {
            let finished = c.task.as_ref().is_none_or(|t| t.is_finished());
            !finished
                && targets
                    .iter()
                    .any(|t| t.device_id == *id && t.hidraw == c.hidraw)
        });
        for t in targets {
            if cyclers.contains_key(&t.device_id) {
                continue;
            }
            let note: dpi_cycle::Note = Arc::default();
            let task = match dpi_cycle::ReportReader::open(&t.hidraw) {
                Ok(reader) => Some(tokio::spawn(dpi_cycle::run(
                    reader,
                    t.hidraw.clone(),
                    self.provider.clone(),
                    t.device_id.clone(),
                    note.clone(),
                    self.local_events.clone(),
                ))),
                Err(e) => {
                    tracing::warn!("Cannot watch the DPI button at {}: {e}", t.hidraw.display());
                    *note.lock().unwrap_or_else(|p| p.into_inner()) =
                        Some(dpi_cycle::unreadable_note(&t.hidraw, &e));
                    None
                }
            };
            cyclers.insert(
                t.device_id,
                Cycler {
                    hidraw: t.hidraw,
                    task,
                    note,
                },
            );
        }
    }

    /// Whether TuxRazer is cycling `device_id`'s DPI now.
    pub fn dpi_cycling(&self, device_id: &str) -> bool {
        self.dpi_cyclers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(device_id)
            .is_some_and(|c| c.task.as_ref().is_some_and(|t| !t.is_finished()))
    }

    /// Adds the DPI cycler's note (e.g. hidraw not readable) to `st`.
    fn with_cycle_note(&self, mut st: DeviceRemapState) -> DeviceRemapState {
        if st.dpi_cycle_note.is_none() && st.driver_mode == Some(true) {
            st.dpi_cycle_note = self
                .dpi_cyclers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&st.device_id)
                .and_then(|c| c.note.lock().unwrap_or_else(|p| p.into_inner()).clone());
        }
        st
    }

    /// A device appeared (hotplug, OpenRazer restart): re-asserts driver
    /// mode if the profile TuxRazer applied to it needs it.
    pub async fn remap_device_added(&self, device: &Device) -> TuxResult<()> {
        let all = self.provider.list_devices().await?;
        let res = self.remap.device_added(device, &all).await;
        self.sync_dpi_cycling();
        res.map(|_| ())
    }

    pub fn list_remap_profiles(&self, device_id: Option<&str>) -> TuxResult<Vec<RemapProfile>> {
        if let Some(d) = device_id {
            validate_device_id(d)?;
        }
        self.remap.list(device_id)
    }

    /// Saves after validation; inputs are checked against the device when
    /// it is connected and its input nodes are found.
    pub async fn save_remap_profile(&self, profile: &RemapProfile) -> TuxResult<RemapProfile> {
        validate_device_id(&profile.device_id)?;
        let nodes = match self.device_and_all(&profile.device_id).await {
            Ok((dev, all)) => self.remap.nodes(&dev, &all).await.ok().flatten(),
            Err(_) => None,
        };
        self.remap.save(profile, nodes.as_ref())
    }

    pub async fn delete_remap_profile(&self, id: &str) -> TuxResult<()> {
        let res = self.remap.delete(id).await;
        self.sync_dpi_cycling();
        res
    }

    /// Only on explicit request: validates, compiles, writes the preset and
    /// asks input-remapper to apply it.
    pub async fn apply_remap_profile(&self, id: &str) -> TuxResult<DeviceRemapState> {
        let profile = self.remap.load(id)?;
        let (dev, all) = self.device_and_all(&profile.device_id).await?;
        let res = self.remap.apply(&profile, &dev, &all).await;
        self.sync_dpi_cycling();
        res.map(|st| self.with_cycle_note(st))
    }

    pub async fn stop_remap(&self, device_id: &str) -> TuxResult<DeviceRemapState> {
        let (dev, all) = self.device_and_all(device_id).await?;
        let res = self.remap.stop(&dev, &all).await;
        self.sync_dpi_cycling();
        res.map(|st| self.with_cycle_note(st))
    }

    /// One read-only polling pass: `StateChanged` for devices whose state
    /// differs from the last one seen. First sightings only set the baseline.
    pub async fn poll_once(&self) -> Vec<DeviceEvent> {
        let Ok(devices) = self.provider.list_devices().await else {
            return vec![];
        };
        let mut events = Vec::new();
        let mut seen = Vec::with_capacity(devices.len());
        for d in devices {
            seen.push(d.id.clone());
            let Ok(state) = self.provider.device_state(&d.id).await else {
                continue;
            };
            let mut last = self.last_states.lock().unwrap_or_else(|e| e.into_inner());
            let changed = last.get(&d.id).is_some_and(|prev| *prev != state);
            self.states_gen.fetch_add(1, Ordering::AcqRel);
            last.insert(d.id.clone(), state.clone());
            if changed {
                events.push(DeviceEvent::StateChanged { id: d.id, state });
            }
        }
        self.last_states
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|id, _| seen.contains(id));
        events
    }

    /// Re-reads only `id`'s DPI and stages. Returns `StateChanged` (the
    /// last full state with them updated) if they changed; nothing before
    /// the device's first full read or if a full read happened meanwhile.
    pub async fn poll_dpi_once(&self, id: &str) -> TuxResult<Option<DeviceEvent>> {
        let generation = self.states_gen.load(Ordering::Acquire);
        let reading = self.provider.dpi_reading(id).await?;
        let mut last = self.last_states.lock().unwrap_or_else(|e| e.into_inner());
        if self.states_gen.load(Ordering::Acquire) != generation {
            return Ok(None);
        }
        let Some(prev) = last.get_mut(id) else {
            return Ok(None);
        };
        // A value that could not be read keeps the last one.
        let mut state = prev.clone();
        if reading.dpi.is_some() {
            state.dpi = reading.dpi;
        }
        if reading.stages.is_some() {
            state.dpi_stages = reading.stages;
        }
        if state == *prev {
            return Ok(None);
        }
        *prev = state.clone();
        Ok(Some(DeviceEvent::StateChanged {
            id: id.to_owned(),
            state,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxrazer_mock::{MockProvider, fixtures};

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

    fn setup() -> (MockProvider, AppCore, tempfile::TempDir) {
        let mock = MockProvider::new();
        let dir = tempfile::tempdir().unwrap();
        let core = AppCore::new(Arc::new(mock.clone()), Ok(ProfileStore::new(dir.path())));
        (mock, core, dir)
    }

    #[tokio::test]
    async fn apply_setting_validates_and_rereads() {
        let (_m, core, _d) = setup();
        let st = core
            .apply_setting(fixtures::COBRA_ID, &SettingChange::PollRate { hz: 500 })
            .await
            .unwrap();
        assert_eq!(st.poll_rate, Some(500));
        let e = core
            .apply_setting(fixtures::COBRA_ID, &SettingChange::PollRate { hz: 8000 })
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid);
        let e = core
            .apply_setting("../x", &SettingChange::PollRate { hz: 500 })
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid);
        let e = core
            .apply_setting("NOPE", &SettingChange::PollRate { hz: 500 })
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound);
    }

    #[tokio::test]
    async fn unplugged_device_is_disconnected() {
        let (m, core, _d) = setup();
        m.disconnect(fixtures::COBRA_ID);
        let e = core
            .apply_setting(fixtures::COBRA_ID, &SettingChange::PollRate { hz: 500 })
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Disconnected);
    }

    #[tokio::test]
    async fn profile_roundtrip_writes_only_diff() {
        let (_m, core, _d) = setup();
        let p = core
            .profile_from_device(fixtures::COBRA_ID, "Default")
            .await
            .unwrap();
        assert!(!p.settings.is_empty());
        let mut p = core.save_profile(&p).unwrap();
        assert_eq!(core.list_profiles().unwrap().len(), 1);

        // Nothing differs yet.
        let (r, st) = core.apply_profile(&p.id, fixtures::COBRA_ID).await.unwrap();
        assert!(r.applied.is_empty() && r.failed.is_empty() && st.is_none());
        assert_eq!(r.unchanged.len(), p.settings.len());

        // Change one setting plus an unsupported one.
        p.settings.push(SettingChange::Effect {
            zone: LightingZone::Logo,
            effect: Effect::Static { color: RED },
        });
        p.settings.push(SettingChange::Effect {
            zone: LightingZone::Scroll,
            effect: Effect::Spectrum,
        });
        let p = core.save_profile(&p).unwrap();
        let (r, st) = core.apply_profile(&p.id, fixtures::COBRA_ID).await.unwrap();
        assert_eq!(r.applied.len(), 1);
        assert_eq!(r.failed.len(), 1);
        assert_eq!(r.failed[0].error.kind, ErrorKind::Unsupported);
        assert!(st.is_some());

        // Wrong device.
        let e = core
            .apply_profile(&p.id, fixtures::HUNTSMAN_ID)
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid);

        core.delete_profile(&p.id).unwrap();
        assert!(core.list_profiles().unwrap().is_empty());
    }

    const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };

    fn logo_of(lighting: &[ZoneState]) -> ZoneState {
        lighting
            .iter()
            .find(|z| z.zone == LightingZone::Logo)
            .cloned()
            .unwrap()
    }

    fn effect(zone: LightingZone, effect: Effect) -> SettingChange {
        SettingChange::Effect { zone, effect }
    }

    fn lighting_core() -> (MockProvider, AppCore, tempfile::TempDir) {
        let (m, core, dir) = setup();
        let core = core.with_lighting_prefs(Ok(LightingPrefsStore::new(
            dir.path().join("cfg").join("lighting.json"),
        )));
        (m, core, dir)
    }

    fn custom_logo(effect: Option<Effect>, brightness: Option<f64>) -> DeviceLightingPrefs {
        DeviceLightingPrefs {
            zones: vec![tuxrazer_core::lighting::ZoneOverride {
                zone: LightingZone::Logo,
                follow_main: false,
                effect,
                brightness,
            }],
        }
    }

    #[tokio::test]
    async fn lighting_prefs_are_stored_without_device_writes() {
        let (m, core, _d) = lighting_core();
        let id = fixtures::COBRA_ID;
        let before = m.device_state(id).await.unwrap();
        assert_eq!(
            core.lighting_prefs(id).unwrap(),
            DeviceLightingPrefs::default()
        );
        let prefs = custom_logo(Some(Effect::Static { color: RED }), Some(40.0));
        assert_eq!(core.save_lighting_prefs(id, &prefs).unwrap(), prefs);
        assert_eq!(core.lighting_prefs(id).unwrap(), prefs);
        assert_eq!(m.device_state(id).await.unwrap(), before);

        // Validated input.
        let e = core.lighting_prefs("../x").unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid);
        let mut bad = prefs.clone();
        bad.zones[0].zone = LightingZone::Main;
        assert_eq!(
            core.save_lighting_prefs(id, &bad).unwrap_err().kind,
            ErrorKind::Invalid
        );
        bad = prefs.clone();
        bad.zones[0].brightness = Some(101.0);
        assert_eq!(
            core.save_lighting_prefs(id, &bad).unwrap_err().kind,
            ErrorKind::Invalid
        );

        // Without a store the commands fail cleanly.
        let (_m, plain, _d) = setup();
        assert_eq!(plain.lighting_prefs(id).unwrap_err().kind, ErrorKind::Io);
    }

    #[tokio::test]
    async fn apply_profile_writes_all_leds_before_overrides() {
        let (m, core, _d) = lighting_core();
        let id = fixtures::COBRA_ID;
        // The logo reports red, then an All LEDs write repaints it: the
        // daemon keeps reporting red while the logo really shows spectrum.
        core.apply_setting(
            id,
            &effect(LightingZone::Logo, Effect::Static { color: RED }),
        )
        .await
        .unwrap();
        core.apply_setting(id, &effect(LightingZone::Main, Effect::Spectrum))
            .await
            .unwrap();
        assert_eq!(
            logo_of(&m.device_state(id).await.unwrap().lighting).effect,
            Some(Effect::Static { color: RED })
        );
        assert_eq!(
            logo_of(&m.actual_lighting(id).unwrap()).effect,
            Some(Effect::Spectrum)
        );

        // A profile listing the logo first: main is still written first, and
        // the logo is written although the daemon reports it as current.
        let mut p = core.profile_from_device(id, "Logo red").await.unwrap();
        p.settings = vec![
            effect(LightingZone::Logo, Effect::Static { color: RED }),
            effect(LightingZone::Main, Effect::Static { color: BLUE }),
        ];
        let p = core.save_profile(&p).unwrap();
        let (r, _) = core.apply_profile(&p.id, id).await.unwrap();
        assert_eq!(
            r.applied,
            vec![
                effect(LightingZone::Main, Effect::Static { color: BLUE }),
                effect(LightingZone::Logo, Effect::Static { color: RED }),
            ]
        );
        let actual = m.actual_lighting(id).unwrap();
        assert_eq!(logo_of(&actual).effect, Some(Effect::Static { color: RED }));
        assert_eq!(
            actual[0].effect,
            Some(Effect::Static { color: BLUE }),
            "main"
        );
    }

    #[tokio::test]
    async fn profile_from_device_captures_overrides() {
        let (_m, core, _d) = lighting_core();
        let id = fixtures::COBRA_ID;
        let logo_settings = |p: &Profile| -> Vec<SettingChange> {
            p.settings
                .iter()
                .filter(|c| {
                    matches!(
                        c,
                        SettingChange::Effect {
                            zone: LightingZone::Logo,
                            ..
                        } | SettingChange::Brightness {
                            zone: LightingZone::Logo,
                            ..
                        }
                    )
                })
                .cloned()
                .collect()
        };
        // Fresh: the logo is captured as reported (wave, 50%).
        let p = core.profile_from_device(id, "A").await.unwrap();
        assert!(logo_settings(&p).contains(&effect(
            LightingZone::Logo,
            Effect::Wave {
                direction: WaveDirection::Right
            }
        )));

        // Following All LEDs after a main write: captured as main.
        core.apply_setting(
            id,
            &effect(LightingZone::Main, Effect::Static { color: BLUE }),
        )
        .await
        .unwrap();
        let p = core.profile_from_device(id, "B").await.unwrap();
        assert!(
            logo_settings(&p).contains(&effect(LightingZone::Logo, Effect::Static { color: BLUE }))
        );

        // A custom logo: its own stored configuration.
        let prefs = custom_logo(Some(Effect::Static { color: RED }), Some(10.0));
        core.save_lighting_prefs(id, &prefs).unwrap();
        let p = core.profile_from_device(id, "C").await.unwrap();
        assert_eq!(
            logo_settings(&p),
            vec![
                SettingChange::Brightness {
                    zone: LightingZone::Logo,
                    value: 10.0
                },
                effect(LightingZone::Logo, Effect::Static { color: RED }),
            ]
        );

        // Writing the logo directly makes its report trustworthy again.
        core.save_lighting_prefs(id, &DeviceLightingPrefs::default())
            .unwrap();
        core.apply_setting(id, &effect(LightingZone::Logo, Effect::Spectrum))
            .await
            .unwrap();
        let p = core.profile_from_device(id, "D").await.unwrap();
        assert!(logo_settings(&p).contains(&effect(LightingZone::Logo, Effect::Spectrum)));
    }

    #[tokio::test]
    async fn save_profile_rejects_bad_values() {
        let (_m, core, _d) = setup();
        let mut p = core
            .profile_from_device(fixtures::HUNTSMAN_ID, "K")
            .await
            .unwrap();
        p.settings = vec![SettingChange::Effect {
            zone: LightingZone::Main,
            effect: Effect::StarlightRandom { speed: 9 },
        }];
        assert_eq!(core.save_profile(&p).unwrap_err().kind, ErrorKind::Invalid);
        p.settings.clear();
        p.id = "../../etc".into();
        assert_eq!(core.save_profile(&p).unwrap_err().kind, ErrorKind::Invalid);
        assert_eq!(
            core.profile_from_device(fixtures::HUNTSMAN_ID, "  ")
                .await
                .unwrap_err()
                .kind,
            ErrorKind::Invalid
        );
    }

    #[tokio::test]
    async fn poller_emits_only_on_change() {
        let (m, core, _d) = setup();
        assert!(core.poll_once().await.is_empty()); // baseline
        assert!(core.poll_once().await.is_empty());
        m.set_battery(
            fixtures::COBRA_ID,
            Some(BatteryState {
                percent: 5.0,
                charging: Some(true),
            }),
        );
        let ev = core.poll_once().await;
        assert_eq!(ev.len(), 1);
        assert!(matches!(&ev[0], DeviceEvent::StateChanged { id, state }
            if id == fixtures::COBRA_ID && state.battery.unwrap().percent == 5.0));
        assert!(core.poll_once().await.is_empty());
        // Own writes update the baseline: no echo event.
        core.apply_setting(
            fixtures::COBRA_ID,
            &SettingChange::IdleTime { seconds: 600 },
        )
        .await
        .unwrap();
        assert!(core.poll_once().await.is_empty());
        m.set_backend_available(false);
        assert!(core.poll_once().await.is_empty());
    }

    #[tokio::test]
    async fn missing_profile_dir_is_reported() {
        let core = AppCore::new(
            Arc::new(MockProvider::new()),
            Err(TuxError::new(ErrorKind::Io, "no config dir")),
        );
        assert_eq!(core.list_profiles().unwrap_err().kind, ErrorKind::Io);
    }

    fn remap_core(dir: &std::path::Path) -> AppCore {
        use tuxrazer_remap::files::IrConfigDir;
        use tuxrazer_remap::sysfs::Sysfs;
        use tuxrazer_remap::{ControlClient, RemapConfig, RemapStore};
        let remap = RemapService::with_config(RemapConfig {
            store: Ok(RemapStore::new(dir.join("remaps"))),
            ir_dir: Ok(IrConfigDir::new(dir.join("input-remapper-2"))),
            sysfs: Sysfs::new(dir.join("no-sysfs")),
            install_root: dir.to_path_buf(),
            path_env: None,
            // Never the real system bus.
            client: ControlClient::with_address("unix:path=/nonexistent/tuxrazer-test-bus"),
            device_mode: tuxrazer_remap::DeviceModeClient::with_address(
                "unix:path=/nonexistent/tuxrazer-test-bus",
            ),
            layout_override: None,
        });
        AppCore::new(Arc::new(MockProvider::new()), Ok(ProfileStore::new(dir))).with_remap(remap)
    }

    #[tokio::test]
    async fn remap_commands_over_the_mock() {
        use tuxrazer_core::remap::*;
        let dir = tempfile::tempdir().unwrap();
        let core = remap_core(dir.path());
        let p = RemapProfile {
            schema_version: REMAP_SCHEMA_VERSION,
            id: "remap-1234-abcd".into(),
            name: "Side".into(),
            device_id: fixtures::COBRA_ID.into(),
            bindings: vec![Binding {
                input: "BTN_SIDE".into(),
                action: RemapAction::Keys {
                    combo: vec!["KEY_BACK".into()],
                },
            }],
            created_at: String::new(),
            updated_at: String::new(),
        };
        // Mock devices have no evdev nodes: structural checks only.
        let saved = core.save_remap_profile(&p).await.unwrap();
        assert_eq!(saved.id, p.id);
        let mut bad = p.clone();
        bad.bindings[0].input = "REL_X".into();
        assert_eq!(
            core.save_remap_profile(&bad).await.unwrap_err().kind,
            ErrorKind::Invalid
        );
        assert_eq!(
            core.list_remap_profiles(Some(fixtures::COBRA_ID))
                .unwrap()
                .len(),
            1
        );
        assert!(
            core.list_remap_profiles(Some(fixtures::HUNTSMAN_ID))
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            core.list_remap_profiles(Some("../x")).unwrap_err().kind,
            ErrorKind::Invalid
        );

        let st = core.device_remap_state(fixtures::COBRA_ID).await.unwrap();
        assert_eq!(st.group, None);
        assert!(st.inputs.is_empty());
        assert_eq!(
            core.apply_remap_profile(&p.id).await.unwrap_err().kind,
            ErrorKind::NotFound
        );
        assert_eq!(
            core.stop_remap(fixtures::COBRA_ID).await.unwrap_err().kind,
            ErrorKind::NotFound
        );
        let status = core.remap_status().await;
        assert!(!status.installed && !status.daemon_running);
        core.delete_remap_profile(&p.id).await.unwrap();
        assert_eq!(
            core.delete_remap_profile(&p.id).await.unwrap_err().kind,
            ErrorKind::NotFound
        );
    }

    #[tokio::test]
    async fn dpi_poll_reports_only_dpi_changes() {
        let (mock, core, _dir) = setup();
        let id = fixtures::COBRA_ID;
        // No full read yet: nothing to compare with.
        assert_eq!(core.poll_dpi_once(id).await.unwrap(), None);
        let before = core.device_state(id).await.unwrap();
        assert_eq!(core.poll_dpi_once(id).await.unwrap(), None);

        let stages = before.dpi_stages.clone().unwrap();
        let next = stages.active % stages.stages.len() as u8 + 1;
        assert!(mock.set_active_stage(id, next));
        // Not DPI: left for the 30 s poll.
        mock.set_battery(id, None);
        let Some(DeviceEvent::StateChanged { id: got, state }) =
            core.poll_dpi_once(id).await.unwrap()
        else {
            panic!("no StateChanged");
        };
        assert_eq!(got, id);
        assert_eq!(state.dpi_stages.as_ref().unwrap().active, next);
        assert_eq!(state.dpi, Some(stages.stages[usize::from(next) - 1]));
        assert_eq!(state.battery, before.battery);
        assert_eq!(state.lighting, before.lighting);
        assert_eq!(core.poll_dpi_once(id).await.unwrap(), None, "reported once");
        // The full poll then sees only the battery change.
        let ev = core.poll_once().await;
        assert!(matches!(&ev[..], [DeviceEvent::StateChanged { state, .. }]
            if state.battery.is_none() && state.dpi_stages.as_ref().unwrap().active == next));

        assert!(mock.disconnect(id));
        assert_eq!(
            core.poll_dpi_once(id).await.unwrap_err().kind,
            ErrorKind::Disconnected
        );
    }
}
