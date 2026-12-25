// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { clampDpi, parseDpiInput, snapDpi, validateDpi } from "./dpi";

const caps = { min: 100, max: 26000, step: 50 };

describe("clampDpi", () => {
  it("clamps to min/max and rounds", () => {
    expect(clampDpi(50, caps)).toBe(100);
    expect(clampDpi(30000, caps)).toBe(26000);
    expect(clampDpi(1234.6, caps)).toBe(1235);
  });
  it("maps NaN / Infinity to min", () => {
    expect(clampDpi(Number.NaN, caps)).toBe(100);
    expect(clampDpi(Number.POSITIVE_INFINITY, caps)).toBe(100);
  });
});

describe("snapDpi", () => {
  it("snaps to the step grid starting at min", () => {
    expect(snapDpi(1620, caps)).toBe(1600);
    expect(snapDpi(1630, caps)).toBe(1650);
    expect(snapDpi(99999, caps)).toBe(26000);
  });
  it("keeps an off-grid max reachable", () => {
    expect(snapDpi(25990, { min: 100, max: 25990, step: 100 })).toBe(25990);
  });
  it("is a plain clamp for step 1", () => {
    expect(snapDpi(1234, { ...caps, step: 1 })).toBe(1234);
  });
});

describe("parseDpiInput / validateDpi", () => {
  it("parses whole numbers only", () => {
    expect(parseDpiInput(" 800 ")).toBe(800);
    expect(parseDpiInput("8e2")).toBeNull();
    expect(parseDpiInput("-5")).toBeNull();
    expect(parseDpiInput("")).toBeNull();
  });
  it("explains out-of-range values", () => {
    expect(validateDpi(800, caps)).toBeNull();
    expect(validateDpi(50, caps)).toMatch(/Minimum is 100/);
    expect(validateDpi(26001, caps)).toMatch(/Maximum is 26000/);
    expect(validateDpi(null, caps)).toMatch(/whole number/);
    expect(validateDpi(100.5, caps)).toMatch(/whole number/);
  });
});
