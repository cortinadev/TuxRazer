// SPDX-License-Identifier: GPL-3.0-or-later
//! In-memory `DeviceProvider` with realistic fixtures and test hooks.

pub mod fixtures;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::broadcast;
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
            g.devices.push(dev);
        }
        self.emit(DeviceEvent::Added { device });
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

    async fn apply(&self, id: &str, change: &SettingChange) -> TuxResult<()> {
        self.with_device(id, |d| {
            validate_change(&d.device.capabilities, change)?;
            apply_to_state(&mut d.state, change);
            Ok(())
        })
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
