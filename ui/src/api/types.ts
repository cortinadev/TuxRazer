// SPDX-License-Identifier: GPL-3.0-or-later
// Typed mirror of the IPC table in crates/tuxrazer-core/src/ipc.rs.
import type { ApplyReport } from "../bindings/ApplyReport";
import type { BackendStatus } from "../bindings/BackendStatus";
import type { Device } from "../bindings/Device";
import type { DeviceEvent } from "../bindings/DeviceEvent";
import type { DeviceState } from "../bindings/DeviceState";
import type { DiagnosticReport } from "../bindings/DiagnosticReport";
import type { Profile } from "../bindings/Profile";
import type { SettingChange } from "../bindings/SettingChange";

/** Tauri event name carrying a `DeviceEvent` (ipc.rs `DEVICE_EVENT`). */
export const DEVICE_EVENT = "tuxrazer://device-event";

/** Command names, exactly as registered by `src-tauri`. */
export const Commands = {
  backendStatus: "backend_status",
  listDevices: "list_devices",
  deviceState: "device_state",
  applySetting: "apply_setting",
  runDiagnostics: "run_diagnostics",
  listProfiles: "list_profiles",
  saveProfile: "save_profile",
  deleteProfile: "delete_profile",
  applyProfile: "apply_profile",
  profileFromDevice: "profile_from_device",
} as const;

export type Unsubscribe = () => void;

/**
 * Every method rejects with a `TuxApiError` (a normalized `TuxError`).
 */
export interface TuxApi {
  /** "tauri" or "mock". */
  readonly kind: "tauri" | "mock";
  backendStatus(): Promise<BackendStatus>;
  listDevices(): Promise<Device[]>;
  deviceState(id: string): Promise<DeviceState>;
  /** Writes one setting and returns the re-read device state. */
  applySetting(id: string, change: SettingChange): Promise<DeviceState>;
  runDiagnostics(): Promise<DiagnosticReport>;
  listProfiles(): Promise<Profile[]>;
  saveProfile(profile: Profile): Promise<Profile>;
  deleteProfile(id: string): Promise<void>;
  applyProfile(profileId: string, deviceId: string): Promise<ApplyReport>;
  /** Builds (but does not save) a profile from the device's current state. */
  profileFromDevice(deviceId: string, name: string): Promise<Profile>;
  onDeviceEvent(handler: (event: DeviceEvent) => void): Unsubscribe;
}
