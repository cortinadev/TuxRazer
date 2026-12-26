// SPDX-License-Identifier: GPL-3.0-or-later
// In-memory TuxApi for plain-browser development, tests and demos.
// Devices are modeled on what OpenRazer reports (docs/research.md section 4.1);
// they are simulations, not evidence that real hardware works.
import type { ApplyReport } from "../bindings/ApplyReport";
import type { BackendStatus } from "../bindings/BackendStatus";
import type { Device } from "../bindings/Device";
import type { DeviceEvent } from "../bindings/DeviceEvent";
import type { DeviceLightingPrefs } from "../bindings/DeviceLightingPrefs";
import type { DeviceImage } from "../bindings/DeviceImage";
import type { ImagePrefs } from "../bindings/ImagePrefs";
import type { DeviceRemapState } from "../bindings/DeviceRemapState";
import type { DeviceState } from "../bindings/DeviceState";
import type { DiagnosticCheck } from "../bindings/DiagnosticCheck";
import type { DiagnosticReport } from "../bindings/DiagnosticReport";
import type { Effect } from "../bindings/Effect";
import type { ErrorKind } from "../bindings/ErrorKind";
import type { Profile } from "../bindings/Profile";
import type { RemapInput } from "../bindings/RemapInput";
import type { RemapProfile } from "../bindings/RemapProfile";
import type { RemapStatus } from "../bindings/RemapStatus";
import type { SettingChange } from "../bindings/SettingChange";
import type { ZoneState } from "../bindings/ZoneState";
import { zonesCoveredByMain } from "../lib/capabilities";
import { keyLabel } from "../lib/evdev";
import { followsMain, lightingPrefsProblem, ownZoneConfig, planApply } from "../lib/lighting";
import { profileIssues } from "../lib/remap";
import { TuxApiError } from "./errors";
import type { TuxApi } from "./types";
// TuxRazer's own generated placeholder (not a vendor image), standing in for
// a downloaded product photo.
import mousePlaceholder from "./mock-assets/mouse-placeholder.png";

/**
 * Image "URL" the mock reports for its mice. Not a real host: nothing is
 * downloaded, and `ui/src/lib/mouseLayout.ts` calibrates the placeholder
 * under this key.
 */
export const MOCK_IMAGE_URL = "mock://tuxrazer/mouse-placeholder.png";

export const MOCK_IDS = {
  keyboard: "MOCK-KBD-0001",
  dock: "MOCK-DOCK-0001",
  mouse: "MOCK-MOUSE-0001",
  /** The Cobra sitting on the Mouse Dock Pro (reached through the dock). */
  dockedMouse: "MOCK-MOUSE-DOCKED-0001",
} as const;

export interface MockControls {
  /** Simulates the OpenRazer daemon stopping (true) or coming back (false). */
  setDaemonDown(down: boolean): void;
  /** Simulates the user lacking access to the daemon / devices. */
  setPermissionDenied(denied: boolean): void;
  /** Unplugs a device (emits `removed`). */
  disconnect(id: string): void;
  /** Plugs a previously disconnected device back in (emits `added`). */
  reconnect(id: string): void;
  /** Lifts the docked mouse off the dock (true) or puts it back (false). */
  liftFromDock(lifted: boolean): void;
  /**
   * What the LEDs physically show, per zone. Unlike the reported state, a
   * write to `main` repaints every zone here (as on a real Cobra HyperSpeed,
   * where the chroma interface addresses all LEDs), while the daemon keeps
   * reporting each other zone's previous effect.
   */
  physicalLighting(id: string): ZoneState[];
  /** Simulates input-remapper's availability. */
  setRemapper(mode: RemapperMode): void;
  /**
   * Makes the applied remap profiles stale (true), as when a driver update
   * changes a device's evdev nodes; applying again clears it.
   */
  setPresetStale(stale: boolean): void;
  /** Makes the next `apply_setting` reject with this error kind. */
  failNextWrite(kind: ErrorKind | null): void;
  /** Current simulation flags, for the dev toolbar. */
  readonly flags: Readonly<MockFlags>;
  /** Simulated product image "downloads" so far (only while images are on). */
  readonly imageDownloads: number;
  /** Ids of all mock devices, connected or not. */
  readonly allDeviceIds: readonly string[];
}

export interface MockFlags {
  daemonDown: boolean;
  permissionDenied: boolean;
  disconnected: readonly string[];
  failNext: ErrorKind | null;
  remapper: RemapperMode;
  presetStale: boolean;
}

/** input-remapper states the mock can simulate. */
export type RemapperMode = "notInstalled" | "daemonStopped" | "noGestures" | "ready";
export const REMAPPER_MODES: readonly { value: RemapperMode; label: string }[] = [
  { value: "ready", label: "Running, gestures supported" },
  { value: "noGestures", label: "Running, no gesture support" },
  { value: "daemonStopped", label: "Installed, daemon stopped" },
  { value: "notInstalled", label: "Not installed" },
];

export interface MockApi extends TuxApi {
  readonly controls: MockControls;
}

export interface MockOptions {
  /** Artificial latency per call, in ms (0 in tests). */
  latencyMs?: number;
  /** Clock for timestamps (tests may pin it). */
  now?: () => Date;
  /** Initial product image preference (default: off, not asked yet). */
  imagePrefs?: ImagePrefs;
}

const WHITE = { r: 255, g: 255, b: 255 };
const INDIGO = { r: 143, g: 155, b: 255 };
const AMBER = { r: 255, g: 176, b: 32 };

function seedDevices(): Device[] {
  const devices: Device[] = [
    {
      id: MOCK_IDS.keyboard,
      name: "Huntsman V2 TKL (mock)",
      kind: "keyboard",
      vidPid: { vid: 0x1532, pid: 0x026b },
      firmware: "v1.0 (mock)",
      backend: "mock",
      connection: "wired",
      parentId: null,
      capabilities: {
        dpi: null,
        pollRates: [125, 250, 500, 1000, 2000, 4000, 8000],
        battery: false,
        chargingStatus: false,
        idleTime: null,
        lowBatteryThreshold: null,
        lighting: [
          {
            zone: "main",
            effects: [
              "none",
              "static",
              "spectrum",
              "wave",
              "breathSingle",
              "breathDual",
              "breathRandom",
              "reactive",
              "starlightSingle",
              "starlightDual",
              "starlightRandom",
            ],
            brightness: true,
          },
        ],
      },
    },
    {
      id: MOCK_IDS.dock,
      name: "Mouse Dock Pro (mock)",
      kind: "accessory",
      vidPid: { vid: 0x1532, pid: 0x00a4 },
      firmware: null,
      backend: "mock",
      connection: "wired",
      parentId: null,
      capabilities: {
        dpi: null,
        pollRates: [],
        battery: false,
        chargingStatus: false,
        idleTime: null,
        lowBatteryThreshold: null,
        lighting: [
          {
            zone: "main",
            effects: [
              "none",
              "static",
              "spectrum",
              "wave",
              "breathSingle",
              "breathDual",
              "breathRandom",
            ],
            brightness: true,
          },
        ],
      },
    },
    {
      id: MOCK_IDS.mouse,
      name: "Cobra HyperSpeed (mock)",
      kind: "mouse",
      vidPid: { vid: 0x1532, pid: 0x00db },
      firmware: "v1.2 (mock)",
      backend: "mock",
      connection: "wireless",
      parentId: null,
      capabilities: {
        dpi: { min: 100, max: 26000, step: 50, separateXy: true, maxStages: 5 },
        pollRates: [125, 500, 1000],
        battery: true,
        chargingStatus: true,
        idleTime: { min: 60, max: 900 },
        lowBatteryThreshold: { min: 5, max: 25 },
        lighting: [
          { zone: "main", effects: ["none", "static", "spectrum", "wave"], brightness: true },
          { zone: "logo", effects: ["none", "static", "spectrum", "wave"], brightness: true },
        ],
      },
    },
  ];
  const cobra = devices.find((d) => d.id === MOCK_IDS.mouse);
  if (cobra) {
    // Same model on the dock: OpenRazer reports it with a "(Docked)" suffix.
    devices.push({
      ...clone(cobra),
      id: MOCK_IDS.dockedMouse,
      name: "Cobra HyperSpeed (Docked) (mock)",
      connection: "docked",
      parentId: MOCK_IDS.dock,
    });
  }
  return devices;
}

function seedStates(): Record<string, DeviceState> {
  const empty: DeviceState = {
    dpi: null,
    dpiStages: null,
    pollRate: null,
    battery: null,
    idleTime: null,
    lowBatteryThreshold: null,
    lighting: [],
  };
  const states: Record<string, DeviceState> = {
    [MOCK_IDS.keyboard]: {
      ...empty,
      pollRate: 1000,
      lighting: [{ zone: "main", brightness: 70, effect: { kind: "wave", direction: "right" } }],
    },
    [MOCK_IDS.dock]: {
      ...empty,
      lighting: [{ zone: "main", brightness: 50, effect: { kind: "static", color: INDIGO } }],
    },
    [MOCK_IDS.mouse]: {
      ...empty,
      dpi: { x: 1600, y: 1600 },
      dpiStages: {
        active: 2,
        stages: [
          { x: 800, y: 800 },
          { x: 1600, y: 1600 },
          { x: 3200, y: 3200 },
          { x: 6400, y: 6400 },
          { x: 12800, y: 12800 },
        ],
      },
      pollRate: 1000,
      battery: { percent: 72, charging: false },
      idleTime: 300,
      lowBatteryThreshold: 15,
      lighting: [
        { zone: "main", brightness: 80, effect: { kind: "spectrum" } },
        // Logo effect not readable: OpenRazer reports "partial support" here.
        { zone: "logo", brightness: 60, effect: null },
      ],
    },
  };
  const mouse = states[MOCK_IDS.mouse];
  if (mouse) {
    states[MOCK_IDS.dockedMouse] = {
      ...clone(mouse),
      battery: { percent: 88, charging: true },
    };
  }
  return states;
}

function seedProfiles(now: string): Profile[] {
  return [
    {
      schemaVersion: 1,
      id: "mock-profile-night",
      name: "Night (mock)",
      deviceId: MOCK_IDS.keyboard,
      vidPid: { vid: 0x1532, pid: 0x026b },
      settings: [
        { kind: "effect", zone: "main", effect: { kind: "static", color: AMBER } },
        { kind: "brightness", zone: "main", value: 25 },
        { kind: "pollRate", hz: 1000 },
      ],
      createdAt: now,
      updatedAt: now,
    },
    {
      schemaVersion: 1,
      id: "mock-profile-desk",
      name: "Desk (mock)",
      deviceId: MOCK_IDS.mouse,
      vidPid: { vid: 0x1532, pid: 0x00db },
      settings: [
        { kind: "dpi", dpi: { x: 1600, y: 1600 } },
        { kind: "pollRate", hz: 1000 },
        { kind: "effect", zone: "logo", effect: { kind: "static", color: WHITE } },
        // Not supported on this zone: shows up under "failed" when applied.
        { kind: "effect", zone: "logo", effect: { kind: "breathSingle", color: WHITE } },
      ],
      createdAt: now,
      updatedAt: now,
    },
  ];
}

const button = (code: string, label: string, gestureCapable: boolean): RemapInput => ({
  code,
  kind: "mouseButton",
  label,
  gestureCapable,
  requiresDriverMode: false,
});

const MOUSE_INPUTS: RemapInput[] = [
  button("BTN_LEFT", "Left button", false),
  button("BTN_RIGHT", "Right button", false),
  button("BTN_MIDDLE", "Wheel click", true),
  button("BTN_SIDE", "Side button (back)", true),
  button("BTN_EXTRA", "Side button (forward)", true),
];

/**
 * The Cobra's DPI button, which reaches evdev only in driver mode through
 * TuxRazer's patched OpenRazer driver (offered on the docked Cobra here).
 */
const DPI_INPUTS: RemapInput[] = [
  {
    code: "KEY_F23",
    kind: "key",
    label: "DPI button (click)",
    gestureCapable: false,
    requiresDriverMode: true,
  },
  {
    code: "KEY_F24",
    kind: "key",
    label: "DPI button (hold)",
    gestureCapable: true,
    requiresDriverMode: true,
  },
];

/** A TKL ANSI layout: what the Huntsman V2 TKL's keyboard interface reports. */
const KEYBOARD_CODES = [
  "KEY_ESC",
  ...Array.from({ length: 12 }, (_, i) => `KEY_F${i + 1}`),
  "KEY_SYSRQ",
  "KEY_SCROLLLOCK",
  "KEY_PAUSE",
  "KEY_GRAVE",
  ..."1234567890".split("").map((d) => `KEY_${d}`),
  "KEY_MINUS",
  "KEY_EQUAL",
  "KEY_BACKSPACE",
  "KEY_TAB",
  ..."QWERTYUIOP".split("").map((l) => `KEY_${l}`),
  "KEY_LEFTBRACE",
  "KEY_RIGHTBRACE",
  "KEY_BACKSLASH",
  "KEY_CAPSLOCK",
  ..."ASDFGHJKL".split("").map((l) => `KEY_${l}`),
  "KEY_SEMICOLON",
  "KEY_APOSTROPHE",
  "KEY_ENTER",
  "KEY_LEFTSHIFT",
  ..."ZXCVBNM".split("").map((l) => `KEY_${l}`),
  "KEY_COMMA",
  "KEY_DOT",
  "KEY_SLASH",
  "KEY_RIGHTSHIFT",
  "KEY_LEFTCTRL",
  "KEY_LEFTMETA",
  "KEY_LEFTALT",
  "KEY_SPACE",
  "KEY_RIGHTALT",
  "KEY_RIGHTMETA",
  "KEY_COMPOSE",
  "KEY_RIGHTCTRL",
  "KEY_INSERT",
  "KEY_HOME",
  "KEY_PAGEUP",
  "KEY_DELETE",
  "KEY_END",
  "KEY_PAGEDOWN",
  "KEY_UP",
  "KEY_LEFT",
  "KEY_DOWN",
  "KEY_RIGHT",
  // Media keys on the keyboard's consumer interface.
  "KEY_MUTE",
  "KEY_VOLUMEDOWN",
  "KEY_VOLUMEUP",
  "KEY_PLAYPAUSE",
  "KEY_NEXTSONG",
  "KEY_PREVIOUSSONG",
];

function seedRemapInputs(): Record<string, RemapInput[]> {
  return {
    [MOCK_IDS.keyboard]: KEYBOARD_CODES.map((code) => ({
      code,
      kind: "key",
      label: keyLabel(code),
      gestureCapable: false,
      requiresDriverMode: false,
    })),
    [MOCK_IDS.mouse]: clone(MOUSE_INPUTS),
    [MOCK_IDS.dockedMouse]: clone([...MOUSE_INPUTS, ...DPI_INPUTS]),
    // The dock's evdev nodes carry the docked mouse's buttons. While a mouse
    // is docked they belong to the mouse (see `remapInputsOf`).
    [MOCK_IDS.dock]: clone(MOUSE_INPUTS),
  };
}

/**
 * input-remapper groups. The dock and the mouse docked on it share one group
 * (one set of evdev nodes), so they share one injection.
 */
const REMAP_GROUPS: Record<string, string> = {
  [MOCK_IDS.keyboard]: "Razer Huntsman V2 Tenkeyless",
  [MOCK_IDS.mouse]: "Razer Cobra HyperSpeed",
  [MOCK_IDS.dock]: "Razer Razer Mouse Dock Pro",
  [MOCK_IDS.dockedMouse]: "Razer Razer Mouse Dock Pro",
};

function seedRemapProfiles(now: string): RemapProfile[] {
  return [
    {
      schemaVersion: 1,
      id: "mock-remap-desktop",
      name: "Desktop (mock)",
      deviceId: MOCK_IDS.mouse,
      bindings: [
        { input: "BTN_EXTRA", action: { kind: "keys", combo: ["KEY_LEFTCTRL", "KEY_T"] } },
      ],
      createdAt: now,
      updatedAt: now,
    },
  ];
}

function clone<T>(value: T): T {
  return structuredClone(value);
}

function sameJson(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

function speedRange(effect: Effect): [number, number] | null {
  switch (effect.kind) {
    case "reactive":
      return [1, 4];
    case "starlightSingle":
    case "starlightDual":
    case "starlightRandom":
      return [1, 3];
    default:
      return null;
  }
}

/** Mirrors `validate::validate_change` closely enough for UI development. */
export function validateChange(device: Device, change: SettingChange): void {
  const caps = device.capabilities;
  const invalid = (msg: string) => new TuxApiError("invalid", msg);
  const unsupported = (msg: string) => new TuxApiError("unsupported", msg);
  switch (change.kind) {
    case "dpi": {
      if (!caps.dpi) throw unsupported("This device has no DPI setting.");
      const { min, max, separateXy } = caps.dpi;
      for (const v of [change.dpi.x, change.dpi.y]) {
        if (!Number.isInteger(v) || v < min || v > max)
          throw invalid(`DPI must be between ${min} and ${max}.`);
      }
      if (!separateXy && change.dpi.x !== change.dpi.y)
        throw invalid("This device does not support separate X/Y DPI.");
      return;
    }
    case "dpiStages": {
      if (!caps.dpi?.maxStages) throw unsupported("This device has no DPI stages.");
      const { stages, active } = change.stages;
      if (stages.length === 0 || stages.length > caps.dpi.maxStages)
        throw invalid(`Between 1 and ${caps.dpi.maxStages} stages are allowed.`);
      if (active < 1 || active > stages.length) throw invalid("Active stage out of range.");
      for (const s of stages) validateChange(device, { kind: "dpi", dpi: s });
      return;
    }
    case "pollRate":
      if (caps.pollRates.length === 0) throw unsupported("Polling rate is not configurable.");
      if (!caps.pollRates.includes(change.hz)) throw invalid(`${change.hz} Hz is not supported.`);
      return;
    case "brightness": {
      const zone = caps.lighting.find((z) => z.zone === change.zone);
      if (!zone?.brightness) throw unsupported(`No brightness control for zone ${change.zone}.`);
      if (!(change.value >= 0 && change.value <= 100)) throw invalid("Brightness must be 0–100.");
      return;
    }
    case "effect": {
      const zone = caps.lighting.find((z) => z.zone === change.zone);
      if (!zone) throw unsupported(`No lighting zone ${change.zone}.`);
      if (!zone.effects.includes(change.effect.kind))
        throw unsupported(`Effect ${change.effect.kind} is not supported on zone ${change.zone}.`);
      const range = speedRange(change.effect);
      if (range && "speed" in change.effect) {
        const s = change.effect.speed;
        if (s < range[0] || s > range[1]) throw invalid(`Speed must be ${range[0]}–${range[1]}.`);
      }
      return;
    }
    case "idleTime": {
      const r = caps.idleTime;
      if (!r) throw unsupported("Idle time is not configurable.");
      if (change.seconds < r.min || change.seconds > r.max)
        throw invalid(`Idle time must be ${r.min}–${r.max} s.`);
      return;
    }
    case "lowBatteryThreshold": {
      const r = caps.lowBatteryThreshold;
      if (!r) throw unsupported("Low-battery threshold is not configurable.");
      if (change.percent < r.min || change.percent > r.max)
        throw invalid(`Threshold must be ${r.min}–${r.max} %.`);
      return;
    }
  }
}

function applyToState(state: DeviceState, change: SettingChange): DeviceState {
  const next = clone(state);
  switch (change.kind) {
    case "dpi":
      next.dpi = clone(change.dpi);
      break;
    case "dpiStages": {
      next.dpiStages = clone(change.stages);
      const active = change.stages.stages[change.stages.active - 1];
      if (active) next.dpi = clone(active);
      break;
    }
    case "pollRate":
      next.pollRate = change.hz;
      break;
    case "brightness":
    case "effect": {
      let zone = next.lighting.find((z) => z.zone === change.zone);
      if (!zone) {
        zone = { zone: change.zone, brightness: null, effect: null };
        next.lighting.push(zone);
      }
      if (change.kind === "brightness") zone.brightness = change.value;
      else zone.effect = clone(change.effect);
      break;
    }
    case "idleTime":
      next.idleTime = change.seconds;
      break;
    case "lowBatteryThreshold":
      next.lowBatteryThreshold = change.percent;
      break;
  }
  return next;
}

/** True when `change` already matches `state` (nothing to write). */
export function changeMatchesState(state: DeviceState, change: SettingChange): boolean {
  switch (change.kind) {
    case "dpi":
      return sameJson(state.dpi, change.dpi);
    case "dpiStages":
      return sameJson(state.dpiStages, change.stages);
    case "pollRate":
      return state.pollRate === change.hz;
    case "brightness":
      return state.lighting.find((z) => z.zone === change.zone)?.brightness === change.value;
    case "effect":
      return sameJson(state.lighting.find((z) => z.zone === change.zone)?.effect, change.effect);
    case "idleTime":
      return state.idleTime === change.seconds;
    case "lowBatteryThreshold":
      return state.lowBatteryThreshold === change.percent;
  }
}

export function createMockApi(options: MockOptions = {}): MockApi {
  const latency = options.latencyMs ?? 0;
  const now = options.now ?? (() => new Date());
  const devices = seedDevices();
  const states = seedStates();
  const physical: Record<string, ZoneState[]> = Object.fromEntries(
    Object.entries(states).map(([id, s]) => [id, clone(s.lighting)]),
  );
  const profiles = new Map(seedProfiles(now().toISOString()).map((p) => [p.id, p]));
  /** Stand-in for `$XDG_CONFIG_HOME/tuxrazer/lighting.json`. */
  const lightingPrefs = new Map<string, DeviceLightingPrefs>();
  const listeners = new Set<(e: DeviceEvent) => void>();
  const flags: MockFlags = {
    daemonDown: false,
    permissionDenied: false,
    disconnected: [],
    failNext: null,
    remapper: "ready",
    presetStale: false,
  };
  const remapInputs = seedRemapInputs();
  const remapProfiles = new Map(
    seedRemapProfiles(now().toISOString()).map((p) => [p.id, p] as const),
  );
  /**
   * Per input-remapper group (or device id when it has none): applied profile
   * id and injection state. A dock and its docked mouse share one entry.
   */
  const injections = new Map<string, { profileId: string | null; state: string }>();
  const injectionKey = (deviceId: string) => REMAP_GROUPS[deviceId] ?? deviceId;
  /** Devices TuxRazer switched to driver mode (their DPI button is remapped). */
  const driverMode = new Set<string>();
  const hasDpiInputs = (deviceId: string) =>
    (remapInputs[deviceId] ?? []).some((i) => i.requiresDriverMode);
  const needsDriverMode = (profile: RemapProfile) =>
    profile.bindings.some(
      (b) => remapInputs[profile.deviceId]?.find((i) => i.code === b.input)?.requiresDriverMode,
    );
  /** Connected devices docked on `deviceId`. */
  const dockedChildren = (deviceId: string) =>
    devices.filter(
      (d) => d.parentId === deviceId && d.id !== deviceId && !flags.disconnected.includes(d.id),
    );
  /** Same rule as the backend: a dock with a docked mouse exposes no inputs. */
  const remapInputsOf = (deviceId: string): RemapInput[] =>
    dockedChildren(deviceId).length > 0 ? [] : (remapInputs[deviceId] ?? []);
  let profileSeq = 0;
  let imagePrefs: ImagePrefs = { ...(options.imagePrefs ?? { enabled: false, asked: false }) };
  /** Images "downloaded" once per URL, as the backend caches them. */
  const imageCache = new Set<string>();

  const emit = (event: DeviceEvent) => {
    for (const l of [...listeners]) l(clone(event));
  };

  const delay = () =>
    latency > 0 ? new Promise<void>((r) => setTimeout(r, latency)) : Promise.resolve();

  const status = (): BackendStatus =>
    flags.daemonDown
      ? {
          backend: "mock",
          available: false,
          version: null,
          detail: "Simulated: daemon is not running.",
        }
      : { backend: "mock", available: true, version: "mock-1", detail: null };

  const requireDaemon = () => {
    if (flags.daemonDown)
      throw new TuxApiError(
        "backendUnavailable",
        "The OpenRazer daemon is not running.",
        "Simulated by the mock backend.",
      );
  };
  const requireAccess = () => {
    requireDaemon();
    if (flags.permissionDenied)
      throw new TuxApiError(
        "permissionDenied",
        "You do not have permission to access Razer devices.",
        "Simulated: user is not in the plugdev group.",
      );
  };
  const connectedDevice = (id: string): Device => {
    const device = devices.find((d) => d.id === id);
    if (!device) throw new TuxApiError("notFound", `No device with id ${id}.`);
    if (flags.disconnected.includes(id))
      throw new TuxApiError("disconnected", `${device.name} is disconnected.`);
    return device;
  };
  const getState = (id: string): DeviceState => {
    const s = states[id];
    if (!s) throw new TuxApiError("internal", `No state for ${id}.`);
    return s;
  };

  const remapStatus = (): RemapStatus => {
    switch (flags.remapper) {
      case "notInstalled":
        return {
          installed: false,
          daemonRunning: false,
          version: null,
          gesturesSupported: false,
          detail: "input-remapper was not found (simulated).",
        };
      case "daemonStopped":
        return {
          installed: true,
          daemonRunning: false,
          version: "2.2.1",
          gesturesSupported: false,
          detail: "The input-remapper service is not running (simulated).",
        };
      case "noGestures":
        return {
          installed: true,
          daemonRunning: true,
          version: "2.2.1",
          gesturesSupported: false,
          detail: "This input-remapper build has no gesture() support (simulated).",
        };
      case "ready":
        return {
          installed: true,
          daemonRunning: true,
          version: "2.2.1+tuxrazer",
          gesturesSupported: true,
          detail: null,
        };
    }
  };
  const remapRunning = () => flags.remapper === "noGestures" || flags.remapper === "ready";
  const requireRemapper = () => {
    const st = remapStatus();
    if (!st.installed)
      throw new TuxApiError("backendUnavailable", "input-remapper is not installed.", st.detail);
    if (!st.daemonRunning)
      throw new TuxApiError("backendUnavailable", "input-remapper is not running.", st.detail);
  };
  const remapDeviceState = (deviceId: string): DeviceRemapState => {
    connectedDevice(deviceId);
    const running = remapRunning();
    const inj = injections.get(injectionKey(deviceId));
    // The group may be running another device's profile (the dock's, applied
    // while the mouse was lifted): report the state, not a foreign profile.
    const own =
      inj?.profileId && remapProfiles.get(inj.profileId)?.deviceId === deviceId
        ? inj.profileId
        : null;
    return {
      deviceId,
      group: running ? (REMAP_GROUPS[deviceId] ?? null) : null,
      inputs: remapInputsOf(deviceId),
      activeProfileId: running ? own : null,
      injectionState: running ? (inj?.state ?? "STOPPED") : null,
      driverMode: hasDpiInputs(deviceId) ? driverMode.has(deviceId) : null,
      presetStale: running && own !== null && flags.presetStale,
      dpiCycleNote: null,
    };
  };
  const checkRemapProfile = (profile: RemapProfile) => {
    if (!devices.some((d) => d.id === profile.deviceId))
      throw new TuxApiError("notFound", `No device with id ${profile.deviceId}.`);
    const issues = profileIssues(profile, remapInputsOf(profile.deviceId), null);
    const [first] = issues;
    if (first) throw new TuxApiError("invalid", first.message);
  };

  const run = async <T>(fn: () => T): Promise<T> => {
    await delay();
    return clone(fn());
  };

  const writeSetting = (id: string, change: SettingChange): DeviceState => {
    const device = connectedDevice(id);
    validateChange(device, change);
    if (flags.failNext) {
      const kind = flags.failNext;
      flags.failNext = null;
      throw new TuxApiError(kind, `Simulated ${kind} error while writing.`, "mock failNextWrite");
    }
    const next = applyToState(getState(id), change);
    states[id] = next;
    if (change.kind === "effect" || change.kind === "brightness") {
      // The reported state only changes for the written zone; physically a
      // `main` write also repaints the zones it covers.
      const zones = [
        change.zone,
        ...(change.zone === "main" ? zonesCoveredByMain(device.capabilities) : []),
      ];
      let lit: DeviceState = { ...next, lighting: physical[id] ?? [] };
      for (const zone of zones) lit = applyToState(lit, { ...change, zone });
      physical[id] = lit.lighting;
    }
    return next;
  };

  const controls: MockControls = {
    get flags() {
      return { ...flags, disconnected: [...flags.disconnected] };
    },
    allDeviceIds: devices.map((d) => d.id),
    get imageDownloads() {
      return imageCache.size;
    },
    physicalLighting(id) {
      return clone(physical[id] ?? []);
    },
    setDaemonDown(down) {
      if (flags.daemonDown === down) return;
      flags.daemonDown = down;
      emit(
        down ? { kind: "backendDown", status: status() } : { kind: "backendUp", status: status() },
      );
    },
    setPermissionDenied(denied) {
      flags.permissionDenied = denied;
    },
    disconnect(id) {
      if (flags.disconnected.includes(id) || !devices.some((d) => d.id === id)) return;
      flags.disconnected = [...flags.disconnected, id];
      if (!flags.daemonDown) emit({ kind: "removed", id });
    },
    reconnect(id) {
      if (!flags.disconnected.includes(id)) return;
      flags.disconnected = flags.disconnected.filter((d) => d !== id);
      const device = devices.find((d) => d.id === id);
      if (device && !flags.daemonDown) emit({ kind: "added", device });
    },
    liftFromDock(lifted) {
      if (lifted) controls.disconnect(MOCK_IDS.dockedMouse);
      else controls.reconnect(MOCK_IDS.dockedMouse);
    },
    failNextWrite(kind) {
      flags.failNext = kind;
    },
    setRemapper(mode) {
      flags.remapper = mode;
      // A stopped/removed daemon drops every injection.
      if (mode === "notInstalled" || mode === "daemonStopped") injections.clear();
    },
    setPresetStale(stale) {
      flags.presetStale = stale;
    },
  };

  return {
    kind: "mock",
    controls,
    backendStatus: () => run(status),
    listDevices: () =>
      run(() => {
        requireAccess();
        return devices.filter((d) => !flags.disconnected.includes(d.id));
      }),
    deviceState: (id) =>
      run(() => {
        requireAccess();
        connectedDevice(id);
        return getState(id);
      }),
    applySetting: (id, change) =>
      run(() => {
        requireAccess();
        const next = writeSetting(id, change);
        queueMicrotask(() => emit({ kind: "stateChanged", id, state: next }));
        return next;
      }),
    runDiagnostics: () => run(() => diagnostics(flags, now())),
    listProfiles: () =>
      run(() => [...profiles.values()].sort((a, b) => a.name.localeCompare(b.name))),
    saveProfile: (profile) =>
      run(() => {
        if (!profile.name.trim()) throw new TuxApiError("invalid", "Profile name is required.");
        const stamp = now().toISOString();
        const existing = profiles.get(profile.id);
        const saved: Profile = {
          ...clone(profile),
          name: profile.name.trim(),
          createdAt: existing?.createdAt ?? profile.createdAt,
          updatedAt: stamp,
        };
        profiles.set(saved.id, saved);
        return saved;
      }),
    deleteProfile: (id) =>
      run(() => {
        if (!profiles.delete(id)) throw new TuxApiError("notFound", "Profile not found.");
      }),
    applyProfile: (profileId, deviceId) =>
      run(() => {
        requireAccess();
        const profile = profiles.get(profileId);
        if (!profile) throw new TuxApiError("notFound", "Profile not found.");
        const device = connectedDevice(deviceId);
        const current = getState(deviceId);
        // Same order as the backend: All LEDs first, then the zones it covers.
        const plan = planApply(
          device.capabilities,
          profile.settings.filter((c) => !changeMatchesState(current, c)),
          profile.settings.filter((c) => changeMatchesState(current, c)),
        );
        const report: ApplyReport = { applied: [], unchanged: plan.same, failed: [] };
        for (const change of plan.write) {
          try {
            writeSetting(deviceId, change);
            report.applied.push(change);
          } catch (err) {
            const e = err instanceof TuxApiError ? err : new TuxApiError("internal", String(err));
            report.failed.push({ change, error: e.toJSON() });
          }
        }
        if (report.applied.length > 0) {
          const state = getState(deviceId);
          queueMicrotask(() => emit({ kind: "stateChanged", id: deviceId, state }));
        }
        return report;
      }),
    profileFromDevice: (deviceId, name) =>
      run(() => {
        requireAccess();
        const device = connectedDevice(deviceId);
        const s = getState(deviceId);
        const settings: SettingChange[] = [];
        if (s.dpi) settings.push({ kind: "dpi", dpi: s.dpi });
        if (s.dpiStages) settings.push({ kind: "dpiStages", stages: s.dpiStages });
        if (s.pollRate !== null) settings.push({ kind: "pollRate", hz: s.pollRate });
        // Covered zones as the backend captures them: a custom zone with its
        // own configuration, a zone following All LEDs with what it shows.
        const covered = zonesCoveredByMain(device.capabilities);
        const prefs = lightingPrefs.get(deviceId) ?? { zones: [] };
        for (const reported of s.lighting) {
          let z: { effect: Effect | null; brightness: number | null } = reported;
          if (covered.includes(reported.zone)) {
            z = followsMain(prefs, reported.zone)
              ? (physical[deviceId]?.find((p) => p.zone === reported.zone) ?? reported)
              : ownZoneConfig(prefs, reported.zone, reported);
          }
          if (z.effect) settings.push({ kind: "effect", zone: reported.zone, effect: z.effect });
          if (z.brightness !== null)
            settings.push({ kind: "brightness", zone: reported.zone, value: z.brightness });
        }
        if (s.idleTime !== null) settings.push({ kind: "idleTime", seconds: s.idleTime });
        if (s.lowBatteryThreshold !== null)
          settings.push({ kind: "lowBatteryThreshold", percent: s.lowBatteryThreshold });
        const stamp = now().toISOString();
        profileSeq += 1;
        return {
          schemaVersion: 1,
          id: `mock-profile-${Date.now().toString(36)}-${profileSeq}`,
          name,
          deviceId,
          vidPid: device.vidPid,
          settings,
          createdAt: stamp,
          updatedAt: stamp,
        } satisfies Profile;
      }),
    lightingPrefs: (deviceId) =>
      run(() => {
        if (!/^[A-Za-z0-9_-]{1,64}$/.test(deviceId))
          throw new TuxApiError("invalid", "Device id is not valid.");
        return clone(lightingPrefs.get(deviceId) ?? { zones: [] });
      }),
    saveLightingPrefs: (deviceId, prefs) =>
      run(() => {
        if (!/^[A-Za-z0-9_-]{1,64}$/.test(deviceId))
          throw new TuxApiError("invalid", "Device id is not valid.");
        const problem = lightingPrefsProblem(prefs);
        if (problem) throw new TuxApiError("invalid", problem);
        if (prefs.zones.length === 0) lightingPrefs.delete(deviceId);
        else lightingPrefs.set(deviceId, clone(prefs));
        return clone(prefs);
      }),
    remapStatus: () => run(remapStatus),
    deviceRemapState: (deviceId) => run(() => remapDeviceState(deviceId)),
    listRemapProfiles: (deviceId) =>
      run(() =>
        [...remapProfiles.values()]
          .filter((p) => deviceId === null || p.deviceId === deviceId)
          .sort((a, b) => a.name.localeCompare(b.name)),
      ),
    saveRemapProfile: (profile) =>
      run(() => {
        checkRemapProfile(profile);
        const existing = remapProfiles.get(profile.id);
        const saved: RemapProfile = {
          ...clone(profile),
          name: profile.name.trim(),
          createdAt: existing?.createdAt ?? profile.createdAt,
          updatedAt: now().toISOString(),
        };
        remapProfiles.set(saved.id, saved);
        return saved;
      }),
    deleteRemapProfile: (id) =>
      run(() => {
        const deleted = remapProfiles.get(id);
        if (!deleted || !remapProfiles.delete(id))
          throw new TuxApiError("notFound", "Remap profile not found.");
        // Deleting the applied profile returns its mouse to normal mode.
        if ([...injections.values()].some((inj) => inj.profileId === id))
          driverMode.delete(deleted.deviceId);
        // Deleting the applied profile stops it.
        for (const [key, inj] of injections)
          if (inj.profileId === id) injections.set(key, { profileId: null, state: "STOPPED" });
      }),
    applyRemapProfile: (id) =>
      run(() => {
        const profile = remapProfiles.get(id);
        if (!profile) throw new TuxApiError("notFound", "Remap profile not found.");
        connectedDevice(profile.deviceId);
        requireRemapper();
        const [child] = dockedChildren(profile.deviceId);
        if (child)
          throw new TuxApiError(
            "unsupported",
            "This dock's buttons belong to the docked mouse.",
            `Remap them on ${child.name}.`,
          );
        checkRemapProfile(profile);
        if (
          !remapStatus().gesturesSupported &&
          profile.bindings.some((b) => b.action.kind === "gesture")
        )
          throw new TuxApiError(
            "unsupported",
            "This input-remapper build cannot run gestures.",
            "Remove the gesture bindings or install a build with gesture support.",
          );
        injections.set(injectionKey(profile.deviceId), { profileId: id, state: "RUNNING" });
        if (needsDriverMode(profile)) driverMode.add(profile.deviceId);
        else driverMode.delete(profile.deviceId);
        flags.presetStale = false;
        return remapDeviceState(profile.deviceId);
      }),
    deviceImage: (deviceId) =>
      run((): DeviceImage | null => {
        requireAccess();
        const device = connectedDevice(deviceId);
        if (device.kind !== "mouse") return null;
        if (!imagePrefs.enabled) return { url: MOCK_IMAGE_URL, src: null };
        imageCache.add(MOCK_IMAGE_URL);
        return { url: MOCK_IMAGE_URL, src: mousePlaceholder };
      }),
    imagePrefs: () => run(() => imagePrefs),
    setImagePrefs: (enabled) =>
      run(() => {
        imagePrefs = { enabled, asked: true };
        return imagePrefs;
      }),
    stopRemap: (deviceId) =>
      run(() => {
        connectedDevice(deviceId);
        requireRemapper();
        injections.set(injectionKey(deviceId), { profileId: null, state: "STOPPED" });
        driverMode.delete(deviceId);
        return remapDeviceState(deviceId);
      }),
    onDeviceEvent(handler) {
      listeners.add(handler);
      return () => listeners.delete(handler);
    },
  };
}

function diagnostics(flags: MockFlags, at: Date): DiagnosticReport {
  const checks: DiagnosticCheck[] = [
    {
      id: "modules.loaded",
      title: "OpenRazer kernel modules loaded",
      status: "pass",
      detail: "razerkbd, razermouse and razeraccessory are loaded (simulated).",
      fix: null,
    },
    flags.daemonDown
      ? {
          id: "daemon.running",
          title: "OpenRazer daemon running",
          status: "fail",
          detail: "openrazer-daemon is not on the session bus (simulated).",
          fix: {
            summary: "Start the daemon for your user session.",
            commands: ["systemctl --user enable --now openrazer-daemon.service"],
            requiresRoot: false,
          },
        }
      : {
          id: "daemon.running",
          title: "OpenRazer daemon running",
          status: "pass",
          detail: "org.razer is available on the session bus (simulated).",
          fix: null,
        },
    flags.permissionDenied
      ? {
          id: "user.plugdev",
          title: "User is in the plugdev group",
          status: "fail",
          detail: "Your user is not a member of plugdev (simulated).",
          fix: {
            summary: "Add your user to plugdev, then log out and back in.",
            commands: ['sudo gpasswd -a "$USER" plugdev'],
            requiresRoot: true,
          },
        }
      : {
          id: "user.plugdev",
          title: "User is in the plugdev group",
          status: "pass",
          detail: "Membership confirmed (simulated).",
          fix: null,
        },
    {
      id: "openrgb.conflict",
      title: "No conflicting RGB software",
      status: "warn",
      detail: "OpenRGB is installed; running both may fight over lighting (simulated).",
      fix: {
        summary: "Close OpenRGB, or disable its Razer controllers, while using TuxRazer.",
        commands: ["pkill -x openrgb"],
        requiresRoot: false,
      },
    },
    remapperCheck(flags.remapper),
    {
      id: "dkms.status",
      title: "DKMS module built for running kernel",
      status: "skipped",
      detail: "Skipped: modules are already loaded (simulated).",
      fix: null,
    },
  ];
  return { distro: "arch", checks, generatedAt: at.toISOString() };
}

function remapperCheck(mode: RemapperMode): DiagnosticCheck {
  const base = {
    id: "inputremapper.available",
    title: "input-remapper available (button remapping)",
  };
  switch (mode) {
    case "notInstalled":
      return {
        ...base,
        status: "warn",
        detail: "input-remapper is not installed; button remapping is unavailable (simulated).",
        fix: {
          summary: "Install input-remapper and enable its service.",
          commands: [
            "sudo pacman -S input-remapper",
            "sudo systemctl enable --now input-remapper.service",
          ],
          requiresRoot: true,
        },
      };
    case "daemonStopped":
      return {
        ...base,
        status: "warn",
        detail: "input-remapper is installed but its service is not running (simulated).",
        fix: {
          summary: "Start the input-remapper service.",
          commands: ["sudo systemctl enable --now input-remapper.service"],
          requiresRoot: true,
        },
      };
    case "noGestures":
      return {
        ...base,
        status: "warn",
        detail: "input-remapper 2.2.1 is running, without gesture support (simulated).",
        fix: null,
      };
    case "ready":
      return {
        ...base,
        status: "pass",
        detail: "input-remapper is running with gesture support (simulated).",
        fix: null,
      };
  }
}
