// SPDX-License-Identifier: GPL-3.0-or-later
// "All LEDs" overrides: on devices where a `main` write repaints every LED,
// each other zone either follows All LEDs (the default) or keeps its own
// configuration, which is re-applied after every `main` write.
import type { Capabilities } from "../bindings/Capabilities";
import type { DeviceLightingPrefs } from "../bindings/DeviceLightingPrefs";
import type { Effect } from "../bindings/Effect";
import type { LightingZone } from "../bindings/LightingZone";
import type { SettingChange } from "../bindings/SettingChange";
import type { ZoneOverride } from "../bindings/ZoneOverride";
import type { ZoneState } from "../bindings/ZoneState";
import { zonesCoveredByMain } from "./capabilities";

/** No stored preference: every zone follows All LEDs. */
export const NO_LIGHTING_PREFS: DeviceLightingPrefs = { zones: [] };

/** Mirrors `MAX_ZONE_OVERRIDES` in crates/tuxrazer-core/src/lighting.rs. */
export const MAX_ZONE_OVERRIDES = 16;

export function zoneOverride(
  prefs: DeviceLightingPrefs,
  zone: LightingZone,
): ZoneOverride | undefined {
  return prefs.zones.find((z) => z.zone === zone);
}

/** Whether `zone` follows All LEDs (true unless stored otherwise). */
export function followsMain(prefs: DeviceLightingPrefs, zone: LightingZone): boolean {
  return zoneOverride(prefs, zone)?.followMain ?? true;
}

/** `prefs` with the override for `next.zone` replaced (or added). */
export function withZoneOverride(
  prefs: DeviceLightingPrefs,
  next: ZoneOverride,
): DeviceLightingPrefs {
  const zones = prefs.zones.some((z) => z.zone === next.zone)
    ? prefs.zones.map((z) => (z.zone === next.zone ? next : z))
    : [...prefs.zones, next];
  return { zones };
}

export interface ZoneConfig {
  effect: Effect | null;
  brightness: number | null;
}

/**
 * A covered zone's own configuration: what the user last applied to it in
 * TuxRazer, else what the daemon reports for it. The daemon keeps reporting
 * the zone's state from before any `main` write, which is its real config.
 */
export function ownZoneConfig(
  prefs: DeviceLightingPrefs,
  zone: LightingZone,
  reported: ZoneState | undefined,
): ZoneConfig {
  const o = zoneOverride(prefs, zone);
  return {
    effect: o?.effect ?? reported?.effect ?? null,
    brightness: o?.brightness ?? reported?.brightness ?? null,
  };
}

/** The lighting zone a change writes to, or null for non-lighting changes. */
export function lightingZoneOf(change: SettingChange): LightingZone | null {
  return change.kind === "effect" || change.kind === "brightness" ? change.zone : null;
}

/**
 * Writes that restore a covered zone's own configuration (effect, then
 * brightness), limited to what the zone supports.
 */
export function zoneConfigChanges(
  caps: Capabilities,
  zone: LightingZone,
  config: ZoneConfig,
): SettingChange[] {
  const zc = caps.lighting.find((z) => z.zone === zone);
  if (!zc) return [];
  const out: SettingChange[] = [];
  if (config.effect && zc.effects.includes(config.effect.kind))
    out.push({ kind: "effect", zone, effect: config.effect });
  if (config.brightness !== null && zc.brightness)
    out.push({ kind: "brightness", zone, value: config.brightness });
  return out;
}

/** Structural checks matching `check_device_prefs`; returns a message or null. */
export function lightingPrefsProblem(prefs: DeviceLightingPrefs): string | null {
  if (prefs.zones.length > MAX_ZONE_OVERRIDES) return "Too many lighting zone overrides";
  const seen = new Set<LightingZone>();
  for (const z of prefs.zones) {
    if (z.zone === "main") return "All LEDs cannot override itself";
    if (seen.has(z.zone)) return "A lighting zone is listed twice";
    seen.add(z.zone);
    if (z.brightness !== null && !(z.brightness >= 0 && z.brightness <= 100))
      return "Brightness must be between 0 and 100";
  }
  return null;
}

/**
 * Orders a profile's writes like the backend's `plan_apply`: All LEDs before
 * the zones it covers, and covered zones written even when reported as current
 * if a `main` write repaints them.
 */
export function planApply(
  caps: Capabilities,
  write: SettingChange[],
  same: SettingChange[],
): { write: SettingChange[]; same: SettingChange[] } {
  const covered = zonesCoveredByMain(caps);
  const isCovered = (c: SettingChange) => {
    const z = lightingZoneOf(c);
    return z !== null && covered.includes(z);
  };
  let w = [...write];
  let s = [...same];
  if (w.some((c) => lightingZoneOf(c) === "main")) {
    w = [...w, ...s.filter(isCovered)];
    s = s.filter((c) => !isCovered(c));
  }
  return { write: [...w.filter((c) => !isCovered(c)), ...w.filter(isCovered)], same: s };
}
