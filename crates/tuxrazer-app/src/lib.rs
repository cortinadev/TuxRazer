// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer application layer, independent of the UI toolkit: command logic
//! (`AppCore`), product images, DPI cycling and the background tasks that
//! turn provider events and polling into `DeviceEvent`s for a UI.

pub mod core;
pub mod dpi_cycle;
pub mod images;

pub use crate::core::AppCore;
pub use crate::images::ImageService;

use futures_util::StreamExt;
use std::sync::Arc;
use std::time::Duration;
use tuxrazer_core::ipc::PROVIDER_ENV;
use tuxrazer_core::lighting::LightingPrefsStore;
use tuxrazer_core::profiles::ProfileStore;
use tuxrazer_core::{DeviceEvent, DeviceProvider};

pub const POLL_INTERVAL: Duration = Duration::from_secs(30);
/// DPI-only poll of the device on screen: OpenRazer signals no DPI change.
pub const DPI_POLL_INTERVAL: Duration = Duration::from_secs(1);
/// Pause after a failed DPI read (e.g. a wireless mouse asleep).
pub const DPI_POLL_BACKOFF: Duration = Duration::from_secs(10);

/// Receives every `DeviceEvent` meant for the UI. Called from the async
/// runtime, never from a UI thread.
pub type EventSink = Arc<dyn Fn(DeviceEvent) + Send + Sync>;

/// Picks the backend from `TUXRAZER_PROVIDER` (`openrazer` by default).
pub fn select_provider(value: Option<&str>) -> Arc<dyn DeviceProvider> {
    let value = value.map(|v| v.trim().to_ascii_lowercase());
    match value.as_deref() {
        Some("mock") => Arc::new(tuxrazer_mock::MockProvider::new()),
        None | Some("") | Some("openrazer") => {
            Arc::new(tuxrazer_openrazer::OpenRazerProvider::new())
        }
        Some(other) => {
            tracing::warn!("Unknown {PROVIDER_ENV}={other:?}; using openrazer");
            Arc::new(tuxrazer_openrazer::OpenRazerProvider::new())
        }
    }
}

/// Builds the core and image service from the environment and the default
/// XDG locations, as both shells do at startup.
pub fn open_default() -> (Arc<AppCore>, Arc<ImageService>) {
    let provider = select_provider(std::env::var(PROVIDER_ENV).ok().as_deref());
    tracing::info!("Using {} backend", provider.name());
    let store = ProfileStore::open_default();
    if let Err(e) = &store {
        tracing::warn!("Profiles disabled: {e}");
    }
    let lighting = LightingPrefsStore::open_default();
    if let Err(e) = &lighting {
        tracing::warn!("Lighting preferences disabled: {e}");
    }
    let core = Arc::new(AppCore::new(provider, store).with_lighting_prefs(lighting));
    (core, Arc::new(ImageService::open_default()))
}

/// Forwards provider events and the core's own state changes (DPI
/// cycling) to `sink`, restoring remap state for devices that come back.
/// Runs until the provider's event stream ends.
pub async fn forward_events(core: Arc<AppCore>, sink: EventSink) {
    use tokio::sync::broadcast::error::RecvError;
    let mut events = core.provider.events();
    let mut local = core.local_events();
    loop {
        let ev = tokio::select! {
            ev = events.next() => match ev {
                Some(ev) => ev,
                None => return,
            },
            ev = local.recv() => match ev {
                Ok(ev) => ev,
                Err(RecvError::Lagged(_)) => continue,
                // The core owns the sender.
                Err(RecvError::Closed) => return,
            },
        };
        if let DeviceEvent::StateChanged { id, state } = &ev {
            core.remember(id, state);
        }
        if let DeviceEvent::Added { device } = &ev
            && let Err(e) = core.remap_device_added(device).await
        {
            tracing::warn!(
                "Could not switch {} back to driver mode for its remap profile: {}",
                device.name,
                e.message
            );
        }
        sink(ev);
    }
}

/// Polls device state every `interval` and sends real changes to `sink`.
pub async fn poll_states(core: Arc<AppCore>, sink: EventSink, interval: Duration) {
    let mut tick = tokio::time::interval(interval);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        for ev in core.poll_once().await {
            sink(ev);
        }
    }
}

/// Every `interval`, re-reads only the DPI of the device in `target` and
/// sends real changes to `sink`. Idle while `target` is `None`; ends when
/// its sender is dropped.
pub async fn poll_dpi(
    core: Arc<AppCore>,
    sink: EventSink,
    mut target: tokio::sync::watch::Receiver<Option<String>>,
    interval: Duration,
) {
    let mut wait = interval;
    loop {
        let Some(id) = target.borrow_and_update().clone() else {
            if target.changed().await.is_err() {
                return;
            }
            continue;
        };
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            r = target.changed() => {
                if r.is_err() {
                    return;
                }
                wait = interval;
                continue;
            }
        }
        wait = match core.poll_dpi_once(&id).await {
            Ok(ev) => {
                if let Some(ev) = ev {
                    sink(ev);
                }
                interval
            }
            Err(e) => {
                tracing::debug!("DPI poll of {id} failed: {}", e.message);
                DPI_POLL_BACKOFF
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_selection() {
        assert_eq!(select_provider(Some("mock")).name(), "mock");
        assert_eq!(select_provider(Some(" MOCK ")).name(), "mock");
        assert_eq!(select_provider(Some("OpenRazer")).name(), "openrazer");
        assert_eq!(select_provider(Some("openrazer")).name(), "openrazer");
        assert_eq!(select_provider(None).name(), "openrazer");
        assert_eq!(select_provider(Some("bogus")).name(), "openrazer");
    }

    /// The remap backend's AccessDenied hint names the drop-in the
    /// Diagnostics page proposes.
    #[test]
    fn hardening_drop_in_is_shared() {
        assert_eq!(
            tuxrazer_remap::client::HARDENING_DROP_IN,
            tuxrazer_diag::HARDENING_DROP_IN
        );
        assert!(
            tuxrazer_remap::client::ACCESS_DENIED_HINT.contains(tuxrazer_diag::HARDENING_DROP_IN)
        );
    }

    fn channel_sink() -> (EventSink, tokio::sync::mpsc::UnboundedReceiver<DeviceEvent>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let sink: EventSink = Arc::new(move |ev| {
            let _ = tx.send(ev);
        });
        (sink, rx)
    }

    fn mock_core() -> (tuxrazer_mock::MockProvider, Arc<AppCore>, tempfile::TempDir) {
        let mock = tuxrazer_mock::MockProvider::new();
        let dir = tempfile::tempdir().unwrap();
        let core = Arc::new(AppCore::new(
            Arc::new(mock.clone()),
            Ok(ProfileStore::new(dir.path().join("p"))),
        ));
        (mock, core, dir)
    }

    async fn settle() {
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn dpi_poll_follows_the_target() {
        use tuxrazer_mock::fixtures::COBRA_ID;
        let (mock, core, _dir) = mock_core();
        let (sink, mut rx) = channel_sink();
        let st = core.device_state(COBRA_ID).await.unwrap();
        let n = st.dpi_stages.unwrap().stages.len() as u8;
        let (tx, target) = tokio::sync::watch::channel(None);
        let task = tokio::spawn(poll_dpi(core, sink, target, DPI_POLL_INTERVAL));

        // No target: no reads, whatever changes.
        assert!(mock.set_active_stage(COBRA_ID, 1));
        tokio::time::sleep(DPI_POLL_INTERVAL * 5).await;
        settle().await;
        assert!(rx.try_recv().is_err());

        // A target: the change shows within one interval, once.
        tx.send_replace(Some(COBRA_ID.to_owned()));
        tokio::time::sleep(DPI_POLL_INTERVAL + Duration::from_millis(10)).await;
        settle().await;
        let ev = rx.try_recv().expect("change reported");
        assert!(matches!(&ev, DeviceEvent::StateChanged { state, .. }
            if state.dpi_stages.as_ref().unwrap().active == 1));
        tokio::time::sleep(DPI_POLL_INTERVAL * 3).await;
        settle().await;
        assert!(rx.try_recv().is_err(), "unchanged DPI sends nothing");

        assert!(mock.set_active_stage(COBRA_ID, n));
        tokio::time::sleep(DPI_POLL_INTERVAL).await;
        settle().await;
        assert!(rx.try_recv().is_ok());

        // Paused again.
        tx.send_replace(None);
        settle().await;
        assert!(mock.set_active_stage(COBRA_ID, 1));
        tokio::time::sleep(DPI_POLL_INTERVAL * 5).await;
        settle().await;
        assert!(rx.try_recv().is_err());

        drop(tx);
        tokio::time::timeout(Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn dpi_poll_backs_off_after_errors() {
        let (sink, _rx) = channel_sink();
        let (_tx, target) = tokio::sync::watch::channel(Some("MOCKNOSUCH0001".to_owned()));
        let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let provider = Arc::new(CountingProvider {
            inner: tuxrazer_mock::MockProvider::new(),
            reads: reads.clone(),
        });
        let dir = tempfile::tempdir().unwrap();
        let core = Arc::new(AppCore::new(provider, Ok(ProfileStore::new(dir.path()))));
        tokio::spawn(poll_dpi(core, sink, target, DPI_POLL_INTERVAL));
        tokio::time::sleep(DPI_POLL_INTERVAL + DPI_POLL_BACKOFF * 2 + Duration::from_millis(10))
            .await;
        settle().await;
        assert_eq!(reads.load(std::sync::atomic::Ordering::SeqCst), 3);
    }

    /// Counts `dpi_reading` calls.
    struct CountingProvider {
        inner: tuxrazer_mock::MockProvider,
        reads: Arc<std::sync::atomic::AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl DeviceProvider for CountingProvider {
        fn name(&self) -> &'static str {
            "counting"
        }
        async fn status(&self) -> tuxrazer_core::BackendStatus {
            self.inner.status().await
        }
        async fn list_devices(&self) -> tuxrazer_core::TuxResult<Vec<tuxrazer_core::Device>> {
            self.inner.list_devices().await
        }
        async fn device_state(
            &self,
            id: &str,
        ) -> tuxrazer_core::TuxResult<tuxrazer_core::DeviceState> {
            self.inner.device_state(id).await
        }
        async fn apply(
            &self,
            id: &str,
            c: &tuxrazer_core::SettingChange,
        ) -> tuxrazer_core::TuxResult<()> {
            self.inner.apply(id, c).await
        }
        async fn dpi_reading(
            &self,
            id: &str,
        ) -> tuxrazer_core::TuxResult<tuxrazer_core::DpiReading> {
            self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.inner.dpi_reading(id).await
        }
        fn events(&self) -> futures_util::stream::BoxStream<'static, DeviceEvent> {
            self.inner.events()
        }
    }

    /// The core's own changes (DPI cycling) reach the sink and become the
    /// poller's baseline.
    #[tokio::test]
    async fn forward_events_passes_local_changes() {
        use tuxrazer_mock::fixtures::COBRA_ID;
        let (mock, core, _dir) = mock_core();
        let (sink, mut rx) = channel_sink();
        core.device_state(COBRA_ID).await.unwrap();
        let task = tokio::spawn(forward_events(core.clone(), sink));
        tokio::task::yield_now().await;
        assert!(mock.set_active_stage(COBRA_ID, 1));
        let st = mock.device_state(COBRA_ID).await.unwrap();
        core.send_local(DeviceEvent::StateChanged {
            id: COBRA_ID.into(),
            state: st.clone(),
        });
        let ev = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            ev,
            DeviceEvent::StateChanged {
                id: COBRA_ID.into(),
                state: st
            }
        );
        assert!(core.poll_once().await.is_empty(), "already known");
        task.abort();
    }

    #[tokio::test]
    async fn forward_events_reaches_the_sink() {
        let mock = tuxrazer_mock::MockProvider::new();
        let dir = tempfile::tempdir().unwrap();
        let core = Arc::new(AppCore::new(
            Arc::new(mock.clone()),
            Ok(ProfileStore::new(dir.path().join("p"))),
        ));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let sink: EventSink = Arc::new(move |ev| {
            let _ = tx.send(ev);
        });
        let task = tokio::spawn(forward_events(core, sink));
        tokio::task::yield_now().await;
        assert!(mock.disconnect(tuxrazer_mock::fixtures::COBRA_ID));
        let ev = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(
            matches!(ev, DeviceEvent::Removed { id } if id == tuxrazer_mock::fixtures::COBRA_ID)
        );
        task.abort();
    }
}
