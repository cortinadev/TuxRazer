// SPDX-License-Identifier: GPL-3.0-or-later
//! Thin Tauri wrappers over `AppCore`; names and arguments follow
//! `tuxrazer_core::ipc`.

use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tuxrazer_app::core::AppCore;
use tuxrazer_app::images::ImageService;
use tuxrazer_core::images::{DeviceImage, ImagePrefs};
use tuxrazer_core::ipc::DEVICE_EVENT;
use tuxrazer_core::lighting::DeviceLightingPrefs;
use tuxrazer_core::remap::{DeviceRemapState, RemapProfile, RemapStatus};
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

#[tauri::command]
pub async fn lighting_prefs(
    core: Core<'_>,
    device_id: String,
) -> Result<DeviceLightingPrefs, TuxError> {
    core.lighting_prefs(&device_id)
}

#[tauri::command]
pub async fn save_lighting_prefs(
    core: Core<'_>,
    device_id: String,
    prefs: DeviceLightingPrefs,
) -> Result<DeviceLightingPrefs, TuxError> {
    core.save_lighting_prefs(&device_id, &prefs)
}

#[tauri::command]
pub async fn remap_status(core: Core<'_>) -> Result<RemapStatus, TuxError> {
    Ok(core.remap_status().await)
}

#[tauri::command]
pub async fn device_remap_state(
    core: Core<'_>,
    device_id: String,
) -> Result<DeviceRemapState, TuxError> {
    core.device_remap_state(&device_id).await
}

#[tauri::command]
pub async fn list_remap_profiles(
    core: Core<'_>,
    device_id: Option<String>,
) -> Result<Vec<RemapProfile>, TuxError> {
    core.list_remap_profiles(device_id.as_deref())
}

#[tauri::command]
pub async fn save_remap_profile(
    core: Core<'_>,
    profile: RemapProfile,
) -> Result<RemapProfile, TuxError> {
    core.save_remap_profile(&profile).await
}

#[tauri::command]
pub async fn delete_remap_profile(core: Core<'_>, id: String) -> Result<(), TuxError> {
    core.delete_remap_profile(&id).await
}

#[tauri::command]
pub async fn apply_remap_profile(core: Core<'_>, id: String) -> Result<DeviceRemapState, TuxError> {
    core.apply_remap_profile(&id).await
}

#[tauri::command]
pub async fn stop_remap(core: Core<'_>, device_id: String) -> Result<DeviceRemapState, TuxError> {
    core.stop_remap(&device_id).await
}

type Images<'a> = State<'a, Arc<ImageService>>;

/// Local D-Bus read of the image URL; downloads only if the user opted in.
#[tauri::command]
pub async fn device_image(
    core: Core<'_>,
    images: Images<'_>,
    device_id: String,
) -> Result<Option<DeviceImage>, TuxError> {
    images
        .device_image(core.provider.as_ref(), &device_id)
        .await
}

#[tauri::command]
pub async fn image_prefs(images: Images<'_>) -> Result<ImagePrefs, TuxError> {
    Ok(images.prefs())
}

#[tauri::command]
pub async fn set_image_prefs(images: Images<'_>, enabled: bool) -> Result<ImagePrefs, TuxError> {
    images.set_prefs(enabled)
}
