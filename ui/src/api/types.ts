// SPDX-License-Identifier: GPL-3.0-or-later
// Typed mirror of the IPC table in crates/tuxrazer-core/src/ipc.rs.
import type { ApplyReport } from "../bindings/ApplyReport";
import type { BackendStatus } from "../bindings/BackendStatus";
import type { Device } from "../bindings/Device";
import type { DeviceEvent } from "../bindings/DeviceEvent";
import type { DeviceLightingPrefs } from "../bindings/DeviceLightingPrefs";
import type { DeviceImage } from "../bindings/DeviceImage";
import type { DeviceRemapState } from "../bindings/DeviceRemapState";
import type { DeviceState } from "../bindings/DeviceState";
import type { DiagnosticReport } from "../bindings/DiagnosticReport";
import type { ImagePrefs } from "../bindings/ImagePrefs";
import type { Profile } from "../bindings/Profile";
import type { RemapProfile } from "../bindings/RemapProfile";
import type { RemapStatus } from "../bindings/RemapStatus";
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
  lightingPrefs: "lighting_prefs",
  saveLightingPrefs: "save_lighting_prefs",
  remapStatus: "remap_status",
  deviceRemapState: "device_remap_state",
  listRemapProfiles: "list_remap_profiles",
  saveRemapProfile: "save_remap_profile",
  deleteRemapProfile: "delete_remap_profile",
  applyRemapProfile: "apply_remap_profile",
  stopRemap: "stop_remap",
  deviceImage: "device_image",
  imagePrefs: "image_prefs",
  setImagePrefs: "set_image_prefs",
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
  /**
   * The device's locally stored "All LEDs" overrides (zones not listed follow
   * All LEDs). Reads a config file only; never touches the device.
   */
  lightingPrefs(deviceId: string): Promise<DeviceLightingPrefs>;
  /** Stores the device's overrides. Writes a config file only; never the device. */
  saveLightingPrefs(deviceId: string, prefs: DeviceLightingPrefs): Promise<DeviceLightingPrefs>;
  /** Whether input-remapper is installed, running and supports gestures. */
  remapStatus(): Promise<RemapStatus>;
  /** Remappable inputs of a device and what TuxRazer currently applies to it. */
  deviceRemapState(deviceId: string): Promise<DeviceRemapState>;
  /** Remap profiles for one device, or all of them with `null`. */
  listRemapProfiles(deviceId: string | null): Promise<RemapProfile[]>;
  /** Saves (creates or replaces) a remap profile; does not apply it. */
  saveRemapProfile(profile: RemapProfile): Promise<RemapProfile>;
  deleteRemapProfile(id: string): Promise<void>;
  /** Hands the saved profile to input-remapper and starts injecting. */
  applyRemapProfile(id: string): Promise<DeviceRemapState>;
  /** Stops whatever TuxRazer applied to the device. */
  stopRemap(deviceId: string): Promise<DeviceRemapState>;
  /**
   * The device's product image: `null` when the backend reports none, `src`
   * null while product images are off (no network access then).
   */
  deviceImage(deviceId: string): Promise<DeviceImage | null>;
  /** Whether product images may be downloaded, and whether the user chose. */
  imagePrefs(): Promise<ImagePrefs>;
  /** Saves the choice (also marks the prompt as answered). */
  setImagePrefs(enabled: boolean): Promise<ImagePrefs>;
  onDeviceEvent(handler: (event: DeviceEvent) => void): Unsubscribe;
}
