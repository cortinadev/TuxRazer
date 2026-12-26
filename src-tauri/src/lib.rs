// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer desktop app: Tauri commands, background tasks and tray.

mod commands;
mod tray;

// Re-exported so `tuxrazer_lib::core::AppCore` etc. keep working.
pub use tuxrazer_app::{POLL_INTERVAL, core, dpi_cycle, images, select_provider};

use std::sync::Arc;
use tauri::{Emitter, Manager, WindowEvent};
use tuxrazer_app::{AppCore, EventSink};
use tuxrazer_core::ipc::DEVICE_EVENT;

fn spawn_background(app: &tauri::AppHandle, core: Arc<AppCore>) {
    let handle = app.clone();
    let sink: EventSink = Arc::new(move |ev| {
        if let Err(e) = handle.emit(DEVICE_EVENT, &ev) {
            tracing::warn!("Cannot emit device event: {e}");
        }
    });
    tauri::async_runtime::spawn(tuxrazer_app::forward_events(core.clone(), sink.clone()));
    tauri::async_runtime::spawn(tuxrazer_app::poll_states(core, sink, POLL_INTERVAL));
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let (core, images) = tuxrazer_app::open_default();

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
