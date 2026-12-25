// SPDX-License-Identifier: GPL-3.0-or-later
//! Thin Tauri wrappers over `AppCore`; names and arguments follow
//! `tuxrazer_core::ipc`.

use crate::core::AppCore;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tuxrazer_core::ipc::DEVICE_EVENT;
use tuxrazer_core::*;

type Core<'a> = State<'a, Arc<AppCore>>;

#[tauri::command]
pub async fn backend_status(core: Core<'_>) -> Result<BackendStatus, TuxError> {
    Ok(core.backend_status().await)
}

#[tauri::command]
pub async fn list_devices(core: Core<'_>) -> Result<Vec<Device>, TuxError> {
    core.list_devices().await
}

#[tauri::command]
pub async fn device_state(core: Core<'_>, id: String) -> Result<DeviceState, TuxError> {
    core.device_state(&id).await
}

#[tauri::command]
pub async fn apply_setting(
    core: Core<'_>,
    id: String,
    change: SettingChange,
) -> Result<DeviceState, TuxError> {
    core.apply_setting(&id, &change).await
}

#[tauri::command]
pub async fn run_diagnostics() -> Result<DiagnosticReport, TuxError> {
    Ok(tuxrazer_diag::run().await)
}

#[tauri::command]
pub async fn list_profiles(core: Core<'_>) -> Result<Vec<Profile>, TuxError> {
    core.list_profiles()
}

#[tauri::command]
pub async fn save_profile(core: Core<'_>, profile: Profile) -> Result<Profile, TuxError> {
    core.save_profile(&profile)
}

#[tauri::command]
pub async fn delete_profile(core: Core<'_>, id: String) -> Result<(), TuxError> {
    core.delete_profile(&id)
}

#[tauri::command]
pub async fn apply_profile(
    app: AppHandle,
    core: Core<'_>,
    profile_id: String,
    device_id: String,
) -> Result<ApplyReport, TuxError> {
    let (report, state) = core.apply_profile(&profile_id, &device_id).await?;
    if let Some(state) = state {
        let _ = app.emit(
            DEVICE_EVENT,
            DeviceEvent::StateChanged {
                id: device_id,
                state,
            },
        );
    }
    Ok(report)
}

#[tauri::command]
pub async fn profile_from_device(
    core: Core<'_>,
    device_id: String,
    name: String,
) -> Result<Profile, TuxError> {
    core.profile_from_device(&device_id, &name).await
}
