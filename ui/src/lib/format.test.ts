// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { Capabilities } from "../bindings/Capabilities";
import { zonesCoveredByMain } from "./capabilities";
import { formatList, zoneLabel } from "./format";

const caps = (zones: Capabilities["lighting"]): Capabilities => ({
  dpi: null,
  pollRates: [],
  battery: false,
  chargingStatus: false,
  idleTime: null,
  lowBatteryThreshold: null,
  lighting: zones,
});
const zone = (z: Capabilities["lighting"][number]["zone"]) => ({
  zone: z,
  effects: ["static" as const],
  brightness: true,
});

describe("zone labels", () => {
  it('calls main "All LEDs" only when it covers other zones', () => {
    expect(zoneLabel("main")).toBe("Main");
    expect(zoneLabel("main", [])).toBe("Main");
    expect(zoneLabel("main", ["logo"])).toBe("All LEDs");
    expect(zoneLabel("logo", ["logo"])).toBe("Logo");
  });

  it("lists the zones a main write covers", () => {
    expect(zonesCoveredByMain(caps([zone("main")]))).toEqual([]);
    expect(zonesCoveredByMain(caps([zone("main"), zone("logo"), zone("scroll")]))).toEqual([
      "logo",
      "scroll",
    ]);
    // No main zone: nothing is covered.
    expect(zonesCoveredByMain(caps([zone("logo"), zone("scroll")]))).toEqual([]);
    // Zones without any control are ignored.
    expect(
      zonesCoveredByMain(caps([zone("main"), { zone: "logo", effects: [], brightness: false }])),
    ).toEqual([]);
  });

  it("formats lists in plain English", () => {
    expect(formatList([])).toBe("");
    expect(formatList(["Logo"])).toBe("Logo");
    expect(formatList(["Logo", "Scroll wheel"])).toBe("Logo and Scroll wheel");
    expect(formatList(["A", "B", "C"])).toBe("A, B and C");
  });
});
