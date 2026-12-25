// SPDX-License-Identifier: GPL-3.0-or-later
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DeviceEvent } from "../bindings/DeviceEvent";
import { toTuxError } from "./errors";
import { Commands, DEVICE_EVENT, type TuxApi } from "./types";

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    throw toTuxError(err);
  }
}

export function createTauriApi(): TuxApi {
  return {
    kind: "tauri",
    backendStatus: () => call(Commands.backendStatus),
    listDevices: () => call(Commands.listDevices),
    deviceState: (id) => call(Commands.deviceState, { id }),
    applySetting: (id, change) => call(Commands.applySetting, { id, change }),
    runDiagnostics: () => call(Commands.runDiagnostics),
    listProfiles: () => call(Commands.listProfiles),
    saveProfile: (profile) => call(Commands.saveProfile, { profile }),
    deleteProfile: async (id) => {
      await call<null>(Commands.deleteProfile, { id });
    },
    applyProfile: (profileId, deviceId) => call(Commands.applyProfile, { profileId, deviceId }),
    profileFromDevice: (deviceId, name) => call(Commands.profileFromDevice, { deviceId, name }),
    onDeviceEvent(handler) {
      let unlisten: (() => void) | null = null;
      let cancelled = false;
      listen<DeviceEvent>(DEVICE_EVENT, (e) => handler(e.payload))
        .then((fn) => {
          if (cancelled) fn();
          else unlisten = fn;
        })
        .catch((err: unknown) => {
          console.error("Failed to subscribe to device events", err);
        });
      return () => {
        cancelled = true;
        unlisten?.();
      };
    },
  };
}
