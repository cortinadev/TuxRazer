// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer desktop app: Tauri commands, background tasks and tray.

mod commands;
pub mod core;
pub mod dpi_cycle;
pub mod images;
mod tray;

use crate::core::AppCore;
use futures_util::StreamExt;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager, WindowEvent};
use tuxrazer_core::ipc::{DEVICE_EVENT, PROVIDER_ENV};
use tuxrazer_core::lighting::LightingPrefsStore;
use tuxrazer_core::profiles::ProfileStore;
use tuxrazer_core::{DeviceEvent, DeviceProvider};

pub const POLL_INTERVAL: Duration = Duration::from_secs(30);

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

fn spawn_background(app: &tauri::AppHandle, core: Arc<AppCore>) {
    let handle = app.clone();
    let events_core = core.clone();
    tauri::async_runtime::spawn(async move {
        let mut events = events_core.provider.events();
        while let Some(ev) = events.next().await {
            if let DeviceEvent::Added { device } = &ev
                && let Err(e) = events_core.remap_device_added(device).await
            {
                tracing::warn!(
                    "Could not switch {} back to driver mode for its remap profile: {}",
                    device.name,
                    e.message
                );
            }
            if let Err(e) = handle.emit(DEVICE_EVENT, &ev) {
                tracing::warn!("Cannot emit device event: {e}");
            }
        }
    });
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(POLL_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            for ev in core.poll_once().await {
                let _ = handle.emit(DEVICE_EVENT, &ev);
            }
        }
    });
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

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
    let images = Arc::new(images::ImageService::open_default());

    let result = tauri::Builder::default()
        .manage(core.clone())
        .manage(images)
        .manage(tray::TrayState::default())
        .invoke_handler(tauri::generate_handler![
            commands::backend_status,
            commands::list_devices,
            commands::device_state,
            commands::apply_setting,
            commands::run_diagnostics,
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
            commands::apply_profile,
            commands::profile_from_device,
            commands::lighting_prefs,
            commands::save_lighting_prefs,
            commands::remap_status,
            commands::device_remap_state,
            commands::list_remap_profiles,
            commands::save_remap_profile,
            commands::delete_remap_profile,
            commands::apply_remap_profile,
            commands::stop_remap,
            commands::device_image,
            commands::image_prefs,
            commands::set_image_prefs,
        ])
        .setup(move |app| {
            tray::init(app.handle());
            spawn_background(app.handle(), core);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.app_handle().state::<tray::TrayState>().present()
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        tracing::error!("TuxRazer failed to start: {e}");
        std::process::exit(1);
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
}
