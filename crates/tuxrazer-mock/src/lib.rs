// SPDX-License-Identifier: GPL-3.0-or-later
//! In-memory `DeviceProvider` with realistic fixtures and test hooks.

pub mod fixtures;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::broadcast;
use tuxrazer_core::lighting::zones_covered_by_main;
use tuxrazer_core::validate::validate_change;
use tuxrazer_core::*;

pub const BACKEND: &str = "mock";

/// A mock device: static description plus mutable state.
#[derive(Debug, Clone, PartialEq)]
pub struct MockDevice {
    pub device: Device,
    pub state: DeviceState,
}

#[derive(Debug)]
struct Inner {
    available: bool,
    devices: Vec<MockDevice>,
    /// Every id ever present, to tell "unplugged" from "never existed".
    seen: BTreeSet<DeviceId>,
    /// What the LEDs really show, per device, once it differs from what is
    /// reported. Like OpenRazer, a write to `main` repaints every LED but the
    /// "daemon" keeps reporting the other zones' previous effects.
    actual: HashMap<DeviceId, Vec<ZoneState>>,
    /// Product image URLs set by tests; none by default.
    image_urls: HashMap<DeviceId, String>,
}

/// Mock backend. Cloning shares the same state.
#[derive(Debug, Clone)]
pub struct MockProvider {
    inner: Arc<Mutex<Inner>>,
    tx: broadcast::Sender<DeviceEvent>,
}

impl Default for MockProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl MockProvider {
    /// Provider with the default fixtures (`fixtures::all()`).
    pub fn new() -> Self {
        Self::with_devices(fixtures::all())
    }

    pub fn with_devices(devices: Vec<MockDevice>) -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            inner: Arc::new(Mutex::new(Inner {
                available: true,
                seen: devices.iter().map(|d| d.device.id.clone()).collect(),
                devices,
                actual: HashMap::new(),
                image_urls: HashMap::new(),
            })),
            tx,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn emit(&self, ev: DeviceEvent) {
        // No receivers is fine.
        let _ = self.tx.send(ev);
    }

    fn status_of(available: bool) -> BackendStatus {
        BackendStatus {
            backend: BACKEND.into(),
            available,
            version: Some(env!("CARGO_PKG_VERSION").into()),
            detail: (!available).then(|| "Mock backend set unavailable".into()),
        }
    }

    /// Test hook: unplug a device. Returns false if it was not present.
    pub fn disconnect(&self, id: &str) -> bool {
        let removed = {
            let mut g = self.lock();
            let before = g.devices.len();
            g.devices.retain(|d| d.device.id != id);
            g.devices.len() != before
        };
        if removed {
            self.emit(DeviceEvent::Removed { id: id.into() });
        }
        removed
    }

    /// Test hook: plug in a device (replaces one with the same id).
    pub fn connect(&self, dev: MockDevice) {
        let device = dev.device.clone();
        {
            let mut g = self.lock();
            g.devices.retain(|d| d.device.id != device.id);
            g.seen.insert(device.id.clone());
            g.actual.remove(&device.id);
            g.devices.push(dev);
        }
        self.emit(DeviceEvent::Added { device });
    }

    /// Test hook: the product image URL the "daemon" reports for a device.
    pub fn set_image_url(&self, id: &str, url: Option<&str>) {
        let mut g = self.lock();
        match url {
            Some(u) => g.image_urls.insert(id.into(), u.into()),
            None => g.image_urls.remove(id),
        };
    }

    /// Test hook: simulate the daemon going away or coming back.
    pub fn set_backend_available(&self, available: bool) {
        let changed = {
            let mut g = self.lock();
            std::mem::replace(&mut g.available, available) != available
        };
        if changed {
            let status = Self::status_of(available);
            self.emit(if available {
                DeviceEvent::BackendUp { status }
            } else {
                DeviceEvent::BackendDown { status }
            });
        }
    }

    /// Test hook: change the battery as the hardware would (no event; the
    /// app's poller notices it).
    pub fn set_battery(&self, id: &str, battery: Option<BatteryState>) -> bool {
        let mut g = self.lock();
        match g.devices.iter_mut().find(|d| d.device.id == id) {
            Some(d) => {
                d.state.battery = battery;
                true
            }
            None => false,
        }
    }

    /// Test hook: the DPI button changed the stage on the mouse itself (no
    /// event). Returns false if the device or its stages are missing.
    pub fn set_active_stage(&self, id: &str, active: u8) -> bool {
        let mut g = self.lock();
        let Some(d) = g.devices.iter_mut().find(|d| d.device.id == id) else {
            return false;
        };
        let Some(st) = d.state.dpi_stages.as_mut() else {
            return false;
        };
        let Some(dpi) = st.stages.get(usize::from(active).wrapping_sub(1)).copied() else {
            return false;
        };
        st.active = active;
        d.state.dpi = Some(dpi);
        true
    }

    /// Test hook: what the device's LEDs really show, which can differ from
    /// the reported state after a write to `main` (see `Inner::actual`).
    pub fn actual_lighting(&self, id: &str) -> Option<Vec<ZoneState>> {
        let g = self.lock();
        let d = g.devices.iter().find(|d| d.device.id == id)?;
        Some(
            g.actual
                .get(id)
                .cloned()
                .unwrap_or_else(|| d.state.lighting.clone()),
        )
    }

    fn with_device<T>(
        &self,
        id: &str,
        f: impl FnOnce(&mut MockDevice) -> TuxResult<T>,
    ) -> TuxResult<T> {
        let mut g = self.lock();
        if !g.available {
            return Err(unavailable());
        }
        let was_seen = g.seen.contains(id);
        match g.devices.iter_mut().find(|d| d.device.id == id) {
            Some(d) => f(d),
            None if was_seen => Err(TuxError::new(
                ErrorKind::Disconnected,
                "The device is no longer available",
            )),
            None => Err(TuxError::new(
                ErrorKind::NotFound,
                format!("Device '{id}' not found"),
            )),
        }
    }
}

fn unavailable() -> TuxError {
    TuxError::new(ErrorKind::BackendUnavailable, "Mock backend is unavailable")
}

fn zone_mut(state: &mut DeviceState, zone: LightingZone) -> &mut ZoneState {
    if let Some(i) = state.lighting.iter().position(|z| z.zone == zone) {
        &mut state.lighting[i]
    } else {
        state.lighting.push(ZoneState {
            zone,
            brightness: None,
            effect: None,
        });
        state.lighting.last_mut().expect("just pushed")
    }
}

/// Applies an already validated change to a state.
fn apply_to_state(state: &mut DeviceState, change: &SettingChange) {
    match change {
        SettingChange::Dpi { dpi } => state.dpi = Some(*dpi),
        SettingChange::DpiStages { stages } => {
            state.dpi = stages.stages.get(usize::from(stages.active) - 1).copied();
            state.dpi_stages = Some(stages.clone());
        }
        SettingChange::PollRate { hz } => state.poll_rate = Some(*hz),
        SettingChange::Brightness { zone, value } => {
            zone_mut(state, *zone).brightness = Some(*value)
        }
        SettingChange::Effect { zone, effect } => {
            zone_mut(state, *zone).effect = Some(effect.clone())
        }
        SettingChange::IdleTime { seconds } => state.idle_time = Some(*seconds),
        SettingChange::LowBatteryThreshold { percent } => {
            state.low_battery_threshold = Some(*percent)
        }
    }
}

/// The same lighting change aimed at another zone.
fn with_zone(change: &SettingChange, zone: LightingZone) -> SettingChange {
    match change {
        SettingChange::Brightness { value, .. } => SettingChange::Brightness {
            zone,
            value: *value,
        },
        SettingChange::Effect { effect, .. } => SettingChange::Effect {
            zone,
            effect: effect.clone(),
        },
        other => other.clone(),
    }
}

/// Converts a broadcast receiver into a stream, skipping lagged items.
pub fn broadcast_stream<T: Clone + Send + 'static>(
    rx: broadcast::Receiver<T>,
) -> BoxStream<'static, T> {
    Box::pin(futures_util::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(v) => return Some((v, rx)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }))
}

#[async_trait]
impl DeviceProvider for MockProvider {
    fn name(&self) -> &'static str {
        BACKEND
    }

    async fn status(&self) -> BackendStatus {
        Self::status_of(self.lock().available)
    }

    async fn list_devices(&self) -> TuxResult<Vec<Device>> {
        let g = self.lock();
        if !g.available {
            return Err(unavailable());
        }
        Ok(g.devices.iter().map(|d| d.device.clone()).collect())
    }

    async fn device_state(&self, id: &str) -> TuxResult<DeviceState> {
        self.with_device(id, |d| Ok(d.state.clone()))
    }

    async fn dpi_reading(&self, id: &str) -> TuxResult<DpiReading> {
        self.with_device(id, |d| Ok(DpiReading::of(&d.state)))
    }

    async fn device_image_url(&self, id: &str) -> TuxResult<Option<String>> {
        self.with_device(id, |_| Ok(()))?;
        Ok(self.lock().image_urls.get(id).cloned())
    }

    async fn apply(&self, id: &str, change: &SettingChange) -> TuxResult<()> {
        let (lighting_before, covered) = self.with_device(id, |d| {
            validate_change(&d.device.capabilities, change)?;
            let before = d.state.lighting.clone();
            apply_to_state(&mut d.state, change);
            Ok((before, zones_covered_by_main(&d.device.capabilities)))
        })?;
        let zone = match change {
            SettingChange::Brightness { zone, .. } | SettingChange::Effect { zone, .. } => *zone,
            _ => return Ok(()),
        };
        let mut g = self.lock();
        let actual = g.actual.entry(id.to_owned()).or_insert(lighting_before);
        let mut actual_state = DeviceState {
            lighting: std::mem::take(actual),
            ..DeviceState::default()
        };
        apply_to_state(&mut actual_state, change);
        if zone == LightingZone::Main {
            for z in &covered {
                apply_to_state(&mut actual_state, &with_zone(change, *z));
            }
        }
        *actual = actual_state.lighting;
        Ok(())
    }

    fn events(&self) -> BoxStream<'static, DeviceEvent> {
        broadcast_stream(self.tx.subscribe())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;
    use std::time::Duration;

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

    async fn next(s: &mut BoxStream<'static, DeviceEvent>) -> DeviceEvent {
        tokio::time::timeout(Duration::from_secs(1), s.next())
            .await
            .expect("event within 1s")
            .expect("stream open")
    }

    #[tokio::test]
    async fn docked_fixture_points_at_dock() {
        let devs = MockProvider::new().list_devices().await.unwrap();
        let by_id = |id: &str| devs.iter().find(|d| d.id == id).unwrap();
        let docked = by_id(fixtures::COBRA_DOCKED_ID);
        assert_eq!(docked.connection, ConnectionKind::Docked);
        assert_eq!(docked.parent_id.as_deref(), Some(fixtures::DOCK_ID));
        assert_eq!(
            docked.vid_pid,
            Some(VidPid {
                vid: 0x1532,
                pid: 0x00DB
            })
        );
        assert_eq!(by_id(fixtures::DOCK_ID).kind, DeviceKind::Accessory);
        assert_eq!(by_id(fixtures::DOCK_ID).connection, ConnectionKind::Wired);
        assert_eq!(
            by_id(fixtures::HUNTSMAN_ID).connection,
            ConnectionKind::Wired
        );
        // Every parent exists; only docked devices have one.
        for d in &devs {
            assert_eq!(
                d.parent_id.is_some(),
                d.connection == ConnectionKind::Docked
            );
            if let Some(p) = &d.parent_id {
                assert!(devs.iter().any(|x| &x.id == p), "{}", d.id);
            }
        }
    }

    #[tokio::test]
    async fn lists_fixtures() {
        let p = MockProvider::new();
        let devs = p.list_devices().await.unwrap();
        assert_eq!(devs.len(), fixtures::all().len());
        assert!(devs.iter().all(|d| d.backend == BACKEND));
        assert!(devs.iter().all(|d| d.name.contains("(mock)")));
        for d in &devs {
            let st = p.device_state(&d.id).await.unwrap();
            // Fixture state is valid for its own capabilities.
            for c in tuxrazer_core::profiles::settings_from_state(&d.capabilities, &st) {
                validate_change(&d.capabilities, &c).unwrap();
            }
        }
        assert!(p.status().await.available);
        assert_eq!(p.name(), "mock");
    }

    #[tokio::test]
    async fn apply_mutates_and_validates() {
        let p = MockProvider::new();
        let id = fixtures::COBRA_ID;
        p.apply(
            id,
            &SettingChange::Dpi {
                dpi: Dpi { x: 3200, y: 3200 },
            },
        )
        .await
        .unwrap();
        p.apply(
            id,
            &SettingChange::Effect {
                zone: LightingZone::Logo,
                effect: Effect::Static { color: RED },
            },
        )
        .await
        .unwrap();
        p.apply(
            id,
            &SettingChange::Brightness {
                zone: LightingZone::Logo,
                value: 10.0,
            },
        )
        .await
        .unwrap();
        let st = p.device_state(id).await.unwrap();
        assert_eq!(st.dpi, Some(Dpi { x: 3200, y: 3200 }));
        let logo = st
            .lighting
            .iter()
            .find(|z| z.zone == LightingZone::Logo)
            .unwrap();
        assert_eq!(logo.effect, Some(Effect::Static { color: RED }));
        assert_eq!(logo.brightness, Some(10.0));

        let e = p
            .apply(id, &SettingChange::PollRate { hz: 8000 })
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid);
        let e = p
            .apply(fixtures::DOCK_ID, &SettingChange::PollRate { hz: 1000 })
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Unsupported);
        let e = p.device_state("NOPE").await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound);
    }

    #[tokio::test]
    async fn main_writes_repaint_covered_zones_but_report_stale() {
        let p = MockProvider::new();
        let id = fixtures::COBRA_ID;
        let zone = |l: &[ZoneState], z: LightingZone| l.iter().find(|s| s.zone == z).cloned();
        let reported_logo = zone(
            &p.device_state(id).await.unwrap().lighting,
            LightingZone::Logo,
        );
        assert_eq!(
            p.actual_lighting(id),
            Some(p.device_state(id).await.unwrap().lighting)
        );

        let red = Effect::Static { color: RED };
        p.apply(
            id,
            &SettingChange::Effect {
                zone: LightingZone::Main,
                effect: red.clone(),
            },
        )
        .await
        .unwrap();
        p.apply(
            id,
            &SettingChange::Brightness {
                zone: LightingZone::Main,
                value: 20.0,
            },
        )
        .await
        .unwrap();
        let reported = p.device_state(id).await.unwrap().lighting;
        let actual = p.actual_lighting(id).unwrap();
        // The "daemon" still reports the logo's previous state...
        assert_eq!(zone(&reported, LightingZone::Logo), reported_logo);
        // ...while the logo really shows the main effect.
        let logo = zone(&actual, LightingZone::Logo).unwrap();
        assert_eq!(logo.effect, Some(red.clone()));
        assert_eq!(logo.brightness, Some(20.0));
        assert_eq!(
            zone(&reported, LightingZone::Main),
            zone(&actual, LightingZone::Main)
        );

        // Writing the logo directly updates both.
        let blue = Effect::Static {
            color: Rgb { r: 0, g: 0, b: 255 },
        };
        p.apply(
            id,
            &SettingChange::Effect {
                zone: LightingZone::Logo,
                effect: blue.clone(),
            },
        )
        .await
        .unwrap();
        let reported = p.device_state(id).await.unwrap().lighting;
        let actual = p.actual_lighting(id).unwrap();
        assert_eq!(
            zone(&reported, LightingZone::Logo).unwrap().effect,
            Some(blue.clone())
        );
        assert_eq!(
            zone(&actual, LightingZone::Logo).unwrap().effect,
            Some(blue)
        );
        assert_eq!(zone(&actual, LightingZone::Main).unwrap().effect, Some(red));

        // Single-zone devices are unaffected; unknown devices have no lighting.
        assert_eq!(
            p.actual_lighting(fixtures::DOCK_ID),
            Some(p.device_state(fixtures::DOCK_ID).await.unwrap().lighting)
        );
        assert_eq!(p.actual_lighting("NOPE"), None);
    }

    #[tokio::test]
    async fn dpi_stages_update_active_dpi() {
        let p = MockProvider::new();
        let stages = DpiStages {
            active: 2,
            stages: vec![Dpi { x: 400, y: 400 }, Dpi { x: 1200, y: 1200 }],
        };
        p.apply(
            fixtures::COBRA_ID,
            &SettingChange::DpiStages {
                stages: stages.clone(),
            },
        )
        .await
        .unwrap();
        let st = p.device_state(fixtures::COBRA_ID).await.unwrap();
        assert_eq!(st.dpi_stages, Some(stages));
        assert_eq!(st.dpi, Some(Dpi { x: 1200, y: 1200 }));
    }

    #[tokio::test]
    async fn hotplug_and_backend_events() {
        let p = MockProvider::new();
        let mut ev = p.events();
        assert!(p.disconnect(fixtures::DOCK_ID));
        assert!(!p.disconnect(fixtures::DOCK_ID));
        assert_eq!(
            next(&mut ev).await,
            DeviceEvent::Removed {
                id: fixtures::DOCK_ID.into()
            }
        );
        assert_eq!(
            p.list_devices().await.unwrap().len(),
            fixtures::all().len() - 1
        );

        p.connect(fixtures::mouse_dock_pro());
        assert!(
            matches!(next(&mut ev).await, DeviceEvent::Added { device } if device.id == fixtures::DOCK_ID)
        );

        p.set_backend_available(false);
        p.set_backend_available(false); // no duplicate event
        assert!(
            matches!(next(&mut ev).await, DeviceEvent::BackendDown { status } if !status.available)
        );
        assert_eq!(
            p.list_devices().await.unwrap_err().kind,
            ErrorKind::BackendUnavailable
        );
        assert_eq!(
            p.device_state(fixtures::COBRA_ID).await.unwrap_err().kind,
            ErrorKind::BackendUnavailable
        );
        assert!(!p.status().await.available);
        p.set_backend_available(true);
        assert!(
            matches!(next(&mut ev).await, DeviceEvent::BackendUp { status } if status.available)
        );
    }

    #[tokio::test]
    async fn battery_hook() {
        let p = MockProvider::new();
        let b = BatteryState {
            percent: 12.0,
            charging: Some(true),
        };
        assert!(p.set_battery(fixtures::COBRA_ID, Some(b)));
        assert!(!p.set_battery("NOPE", None));
        assert_eq!(
            p.device_state(fixtures::COBRA_ID).await.unwrap().battery,
            Some(b)
        );
    }
}
