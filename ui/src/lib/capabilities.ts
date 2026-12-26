// SPDX-License-Identifier: GPL-3.0-or-later
import type { Capabilities } from "../bindings/Capabilities";
import type { LightingZone } from "../bindings/LightingZone";

/** Lighting zones that expose at least one control. */
export function usableZones(caps: Capabilities) {
  return caps.lighting.filter((z) => z.effects.length > 0 || z.brightness);
}

/** True when TuxRazer can show at least one card for the device. */
export function hasAnyFeature(caps: Capabilities): boolean {
  return (
    caps.dpi !== null ||
    caps.pollRates.length > 0 ||
    caps.battery ||
    caps.idleTime !== null ||
    caps.lowBatteryThreshold !== null ||
    usableZones(caps).length > 0
  );
}

/**
 * Zones other than `main` that a `main` write also repaints. On devices with
 * extra zones (e.g. mice with a logo), OpenRazer's chroma interface addresses
 * every LED, so `main` really means "all LEDs". Empty when `main` is the only
 * zone (keyboards, docks) or the device has no `main` zone.
 */
export function zonesCoveredByMain(caps: Capabilities): LightingZone[] {
  const zones = usableZones(caps).map((z) => z.zone);
  if (!zones.includes("main")) return [];
  return zones.filter((z) => z !== "main");
}
