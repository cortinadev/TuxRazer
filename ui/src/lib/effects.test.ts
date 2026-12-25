// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { hexToRgb, rgbToHex } from "./color";
import { makeEffect, speedRange, withColor } from "./effects";
import { describeChange, formatHz } from "./format";

describe("effects", () => {
  it("carries colors over when switching effect", () => {
    const red = { r: 255, g: 0, b: 0 };
    const e = makeEffect("breathDual", { kind: "static", color: red });
    expect(e).toMatchObject({ kind: "breathDual", color1: red });
  });
  it("clamps speed into the new effect's range", () => {
    const e = makeEffect("starlightRandom", {
      kind: "reactive",
      color: { r: 0, g: 0, b: 0 },
      speed: 4,
    });
    expect(e).toEqual({ kind: "starlightRandom", speed: 3 });
    expect(speedRange("wave")).toBeNull();
  });
  it("replaces the right color", () => {
    const e = withColor(makeEffect("breathDual", null), 1, { r: 1, g: 2, b: 3 });
    expect(e).toMatchObject({ color2: { r: 1, g: 2, b: 3 } });
  });
});

describe("color + format", () => {
  it("round-trips hex", () => {
    expect(rgbToHex({ r: 143, g: 155, b: 255 })).toBe("#8f9bff");
    expect(hexToRgb("#8f9bff")).toEqual({ r: 143, g: 155, b: 255 });
    expect(hexToRgb("nope")).toBeNull();
  });
  it("describes changes for reports", () => {
    expect(formatHz(8000)).toBe("8 kHz");
    expect(describeChange({ kind: "dpi", dpi: { x: 800, y: 400 } })).toBe("DPI 800 × 400");
    expect(describeChange({ kind: "brightness", zone: "logo", value: 40 })).toBe(
      "Logo brightness 40%",
    );
  });
});
