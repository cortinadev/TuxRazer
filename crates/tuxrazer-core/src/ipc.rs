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
//!
//! Every command rejects with a serialized `TuxError`.
//! Events: `DEVICE_EVENT` carries `DeviceEvent`.
//! Backend selection: env `TUXRAZER_PROVIDER` = `openrazer` (default) | `mock`.

pub const DEVICE_EVENT: &str = "tuxrazer://device-event";
pub const PROVIDER_ENV: &str = "TUXRAZER_PROVIDER";
