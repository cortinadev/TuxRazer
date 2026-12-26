// SPDX-License-Identifier: GPL-3.0-or-later
import type { Capabilities } from "../bindings/Capabilities";
import { usableZones } from "./capabilities";

export type DeviceTab = "performance" | "lighting" | "buttons";

export const DEVICE_TAB_LABELS: Record<DeviceTab, string> = {
  performance: "Performance",
  lighting: "Lighting",
  buttons: "Buttons",
};

/** DPI, polling rate, battery or power settings. */
export function hasPerformance(caps: Capabilities): boolean {
  return (
    caps.dpi !== null ||
    caps.pollRates.length > 0 ||
    caps.battery ||
    caps.idleTime !== null ||
    caps.lowBatteryThreshold !== null
  );
}

/**
 * Tabs of the device page, in order. A tab is listed only when the device has
 * at least one control for it; `buttons` is known only once the remap state
 * has loaded (or the device is a dock with a docked mouse).
 */
export function deviceTabs(caps: Capabilities, buttons: boolean): DeviceTab[] {
  const tabs: DeviceTab[] = [];
  if (hasPerformance(caps)) tabs.push("performance");
  if (usableZones(caps).length > 0) tabs.push("lighting");
  if (buttons) tabs.push("buttons");
  return tabs;
}
