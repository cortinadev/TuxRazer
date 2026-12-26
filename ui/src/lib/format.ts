// SPDX-License-Identifier: GPL-3.0-or-later
import type { DeviceKind } from "../bindings/DeviceKind";
import type { LightingZone } from "../bindings/LightingZone";
import type { SettingChange } from "../bindings/SettingChange";
import type { VidPid } from "../bindings/VidPid";
import { rgbToHex } from "./color";
import { EFFECT_LABELS, effectColors } from "./effects";

export const ZONE_LABELS: Record<LightingZone, string> = {
  main: "Main",
  logo: "Logo",
  scroll: "Scroll wheel",
  backlight: "Backlight",
  left: "Left side",
  right: "Right side",
  charging: "Charging",
  fastCharging: "Fast charging",
  fullyCharged: "Fully charged",
};

/** Label of the `main` zone when it also drives the device's other zones. */
export const ALL_LEDS_LABEL = "All LEDs";

/** "A", "A and B", "A, B and C". */
export function formatList(items: readonly string[]): string {
  if (items.length <= 1) return items.join("");
  return `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
}

/**
 * Display label for a lighting zone. `coveredByMain` lists the other zones a
 * `main` write repaints (see `zonesCoveredByMain`); when non-empty, `main` is
 * shown as "All LEDs".
 */
export function zoneLabel(zone: LightingZone, coveredByMain: readonly LightingZone[] = []): string {
  return zone === "main" && coveredByMain.length > 0 ? ALL_LEDS_LABEL : ZONE_LABELS[zone];
}

export const KIND_LABELS: Record<DeviceKind, string> = {
  keyboard: "Keyboard",
  mouse: "Mouse",
  mousemat: "Mouse mat",
  headset: "Headset",
  keypad: "Keypad",
  accessory: "Accessory",
  unknown: "Unknown device",
};

export function formatHz(hz: number): string {
  return hz >= 1000 ? `${hz / 1000} kHz` : `${hz} Hz`;
}

export function formatVidPid(v: VidPid | null): string | null {
  if (!v) return null;
  const h = (n: number) => n.toString(16).padStart(4, "0").toUpperCase();
  return `${h(v.vid)}:${h(v.pid)}`;
}

export function formatDuration(seconds: number): string {
  if (seconds < 60) return `${seconds} s`;
  const m = Math.floor(seconds / 60);
  const s = seconds % 60;
  return s === 0 ? `${m} min` : `${m} min ${s} s`;
}

export function formatTimestamp(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleString();
}

/** One-line, human-readable description of a setting change. */
export function describeChange(c: SettingChange): string {
  switch (c.kind) {
    case "dpi":
      return c.dpi.x === c.dpi.y ? `DPI ${c.dpi.x}` : `DPI ${c.dpi.x} × ${c.dpi.y}`;
    case "dpiStages":
      return `DPI stages: ${c.stages.stages.map((s) => s.x).join(" / ")} (active ${c.stages.active})`;
    case "pollRate":
      return `Polling rate ${formatHz(c.hz)}`;
    case "brightness":
      return `${ZONE_LABELS[c.zone]} brightness ${Math.round(c.value)}%`;
    case "effect": {
      const colors = effectColors(c.effect).map(rgbToHex);
      const extra = colors.length ? ` ${colors.join(", ")}` : "";
      return `${ZONE_LABELS[c.zone]} lighting: ${EFFECT_LABELS[c.effect.kind]}${extra}`;
    }
    case "idleTime":
      return `Sleep after ${formatDuration(c.seconds)}`;
    case "lowBatteryThreshold":
      return `Low-battery warning at ${c.percent}%`;
  }
}
