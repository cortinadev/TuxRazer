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

/// Forwards provider events to `sink`, restoring remap state for devices
/// that come back. Runs until the provider's event stream ends.
pub async fn forward_events(core: Arc<AppCore>, sink: EventSink) {
    let mut events = core.provider.events();
    while let Some(ev) = events.next().await {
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
