// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { Capabilities } from "../bindings/Capabilities";
import type { LightingZoneCaps } from "../bindings/LightingZoneCaps";
import { deviceTabs, hasPerformance } from "./deviceTabs";

const none: Capabilities = {
  dpi: null,
  pollRates: [],
  battery: false,
  chargingStatus: false,
  idleTime: null,
  lowBatteryThreshold: null,
  lighting: [],
};

describe("deviceTabs", () => {
  it("lists nothing for a device without controls", () => {
    expect(deviceTabs(none, false)).toEqual([]);
    expect(hasPerformance(none)).toBe(false);
  });

  it("shows Performance for DPI, polling rate, battery or power alone", () => {
    expect(deviceTabs({ ...none, pollRates: [1000] }, false)).toEqual(["performance"]);
    expect(deviceTabs({ ...none, battery: true }, false)).toEqual(["performance"]);
    expect(deviceTabs({ ...none, idleTime: { min: 60, max: 900 } }, false)).toEqual([
      "performance",
    ]);
  });

  it("shows Lighting only for zones with a control", () => {
    const dead: LightingZoneCaps = { zone: "logo", effects: [], brightness: false };
    const live: LightingZoneCaps = { zone: "main", effects: ["static"], brightness: true };
    expect(deviceTabs({ ...none, lighting: [dead] }, false)).toEqual([]);
    expect(deviceTabs({ ...none, lighting: [dead, live] }, false)).toEqual(["lighting"]);
  });

  it("adds Buttons last, when remapping is available", () => {
    expect(deviceTabs({ ...none, pollRates: [1000] }, true)).toEqual(["performance", "buttons"]);
  });
});
