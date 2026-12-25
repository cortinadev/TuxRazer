// SPDX-License-Identifier: GPL-3.0-or-later
import type { Capabilities } from "../bindings/Capabilities";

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
