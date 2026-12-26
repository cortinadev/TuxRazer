// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { Capabilities } from "../bindings/Capabilities";
import type { SettingChange } from "../bindings/SettingChange";
import {
  NO_LIGHTING_PREFS,
  followsMain,
  lightingPrefsProblem,
  ownZoneConfig,
  planApply,
  withZoneOverride,
  zoneConfigChanges,
} from "./lighting";

const caps: Capabilities = {
  dpi: null,
  pollRates: [500, 1000],
  battery: false,
  chargingStatus: false,
  idleTime: null,
  lowBatteryThreshold: null,
  lighting: [
    { zone: "main", effects: ["static", "spectrum", "wave"], brightness: true },
    { zone: "logo", effects: ["static", "spectrum"], brightness: true },
  ],
};
const red = { r: 255, g: 0, b: 0 };

describe("lighting overrides", () => {
  it("follows All LEDs unless stored otherwise", () => {
    expect(followsMain(NO_LIGHTING_PREFS, "logo")).toBe(true);
    const override = { zone: "logo" as const, followMain: false, effect: null, brightness: null };
    const custom = withZoneOverride(NO_LIGHTING_PREFS, override);
    expect(followsMain(custom, "logo")).toBe(false);
    const back = withZoneOverride(custom, { ...override, followMain: true });
    expect(back.zones).toHaveLength(1);
    expect(followsMain(back, "logo")).toBe(true);
  });

  it("uses the stored own configuration, else the reported state", () => {
    const reported = {
      zone: "logo" as const,
      effect: { kind: "spectrum" as const },
      brightness: 40,
    };
    expect(ownZoneConfig(NO_LIGHTING_PREFS, "logo", reported)).toEqual({
      effect: { kind: "spectrum" },
      brightness: 40,
    });
    const prefs = withZoneOverride(NO_LIGHTING_PREFS, {
      zone: "logo",
      followMain: false,
      effect: { kind: "static", color: red },
      brightness: null,
    });
    expect(ownZoneConfig(prefs, "logo", reported)).toEqual({
      effect: { kind: "static", color: red },
      brightness: 40,
    });
    expect(ownZoneConfig(NO_LIGHTING_PREFS, "logo", undefined)).toEqual({
      effect: null,
      brightness: null,
    });
  });

  it("re-applies effect then brightness, only what the zone supports", () => {
    expect(
      zoneConfigChanges(caps, "logo", { effect: { kind: "spectrum" }, brightness: 10 }),
    ).toEqual([
      { kind: "effect", zone: "logo", effect: { kind: "spectrum" } },
      { kind: "brightness", zone: "logo", value: 10 },
    ]);
    expect(
      zoneConfigChanges(caps, "logo", {
        effect: { kind: "wave", direction: "left" },
        brightness: null,
      }),
    ).toEqual([]);
    expect(
      zoneConfigChanges(caps, "scroll", { effect: { kind: "spectrum" }, brightness: 1 }),
    ).toEqual([]);
  });

  it("validates preferences like the backend", () => {
    expect(lightingPrefsProblem(NO_LIGHTING_PREFS)).toBeNull();
    const z = { zone: "logo" as const, followMain: true, effect: null, brightness: null };
    expect(lightingPrefsProblem({ zones: [{ ...z, zone: "main" }] })).toMatch(/itself/);
    expect(lightingPrefsProblem({ zones: [z, z] })).toMatch(/twice/);
    expect(lightingPrefsProblem({ zones: [{ ...z, brightness: Number.NaN }] })).toMatch(
      /Brightness/,
    );
  });

  it("orders All LEDs before covered zones and forces them after a main write", () => {
    const logo: SettingChange = { kind: "effect", zone: "logo", effect: { kind: "spectrum" } };
    const main: SettingChange = { kind: "effect", zone: "main", effect: { kind: "spectrum" } };
    const poll: SettingChange = { kind: "pollRate", hz: 500 };
    expect(planApply(caps, [logo, main, poll], [])).toEqual({
      write: [main, poll, logo],
      same: [],
    });
    expect(planApply(caps, [main], [logo, poll])).toEqual({ write: [main, logo], same: [poll] });
    expect(planApply(caps, [poll], [logo])).toEqual({ write: [poll], same: [logo] });
  });
});
