// SPDX-License-Identifier: GPL-3.0-or-later
//! Tauri IPC contract (names shared by `src-tauri` and `ui/src/api`).
//!
//! | command             | args                                         | returns                  |
//! |---------------------|----------------------------------------------|--------------------------|
//! | `backend_status`    | –                                            | `BackendStatus`          |
//! | `list_devices`      | –                                            | `Device[]`               |
//! | `device_state`      | `{ id: string }`                             | `DeviceState`            |
//! | `apply_setting`     | `{ id: string, change: SettingChange }`      | `DeviceState` (re-read)  |
//! | `run_diagnostics`   | –                                            | `DiagnosticReport`       |
//! | `list_profiles`     | –                                            | `Profile[]`              |
//! | `save_profile`      | `{ profile: Profile }`                       | `Profile`                |
//! | `delete_profile`    | `{ id: string }`                             | `null`                   |
//! | `apply_profile`     | `{ profileId: string, deviceId: string }`    | `ApplyReport`            |
//! | `profile_from_device` | `{ deviceId: string, name: string }`       | `Profile` (not saved)    |
//! | `remap_status`      | –                                            | `RemapStatus`            |
//! | `device_remap_state`| `{ deviceId: string }`                       | `DeviceRemapState`       |
//! | `list_remap_profiles` | `{ deviceId: string \| null }`            | `RemapProfile[]`         |
//! | `save_remap_profile`| `{ profile: RemapProfile }`                  | `RemapProfile`           |
//! | `delete_remap_profile` | `{ id: string }`                          | `null`                   |
//! | `apply_remap_profile` | `{ id: string }`                           | `DeviceRemapState`       |
//! | `stop_remap`        | `{ deviceId: string }`                       | `DeviceRemapState`       |
//! | `lighting_prefs`    | `{ deviceId: string }`                       | `DeviceLightingPrefs`    |
//! | `save_lighting_prefs` | `{ deviceId: string, prefs: DeviceLightingPrefs }` | `DeviceLightingPrefs` |
//! | `device_image`      | `{ deviceId: string }`                       | `DeviceImage \| null`    |
//! | `image_prefs`       | –                                            | `ImagePrefs`             |
//! | `set_image_prefs`   | `{ enabled: boolean }`                       | `ImagePrefs`             |
//!
//! `device_image` downloads only while `ImagePrefs.enabled` is on, and only
//! from `images::ALLOWED_IMAGE_HOSTS`; otherwise `src` is `null`.
//!
//! Every command rejects with a serialized `TuxError`.
//! The lighting preference commands only read or write
//! `$XDG_CONFIG_HOME/tuxrazer/lighting.json`; they never touch a device.
//! Events: `DEVICE_EVENT` carries `DeviceEvent`.
//! Backend selection: env `TUXRAZER_PROVIDER` = `openrazer` (default) | `mock`.

pub const DEVICE_EVENT: &str = "tuxrazer://device-event";
pub const PROVIDER_ENV: &str = "TUXRAZER_PROVIDER";
