// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { RemapInput } from "../bindings/RemapInput";
import {
  MOUSE_SPOTS,
  PHOTO_CALIBRATIONS,
  anchorFor,
  isMouseDiagramInput,
  layoutCallouts,
  photoCalibrationFor,
} from "./mouseLayout";

const input = (code: string, label = code): RemapInput => ({
  code,
  kind: "mouseButton",
  label,
  gestureCapable: true,
  requiresDriverMode: false,
});

const COBRA = ["BTN_LEFT", "BTN_RIGHT", "BTN_MIDDLE", "BTN_SIDE", "BTN_EXTRA"].map((c) => input(c));

const column = (codes: readonly RemapInput[], side: "left" | "right") =>
  layoutCallouts(codes)
    .callouts.filter((c) => c.side === side)
    .sort((a, b) => a.slot - b.slot)
    .map((c) => c.input.code);

describe("layoutCallouts", () => {
  it("places the Cobra's buttons on their side, top to bottom", () => {
    expect(column(COBRA, "left")).toEqual(["BTN_LEFT", "BTN_EXTRA", "BTN_SIDE"]);
    expect(column(COBRA, "right")).toEqual(["BTN_RIGHT", "BTN_MIDDLE"]);
    const layout = layoutCallouts(COBRA);
    expect(layout.rows).toBe(3);
    expect(layout.callouts.every((c) => c.anchor !== null)).toBe(true);
  });

  it("keeps the backend's order for the DOM", () => {
    expect(layoutCallouts(COBRA).callouts.map((c) => c.input.code)).toEqual(
      COBRA.map((i) => i.code),
    );
  });

  it("gives a DPI button input (click or hold) a spot without UI changes", () => {
    expect(anchorFor(input("BTN_DPI"))).not.toBeNull();
    const layout = layoutCallouts([...COBRA, input("DPI_CLICK"), input("DPI_HOLD")]);
    const dpi = layout.callouts.filter((c) => c.input.code.startsWith("DPI"));
    expect(dpi).toHaveLength(2);
    expect(dpi.every((c) => c.side === "right" && c.anchor !== null)).toBe(true);
    expect(layout.rows).toBe(4);
  });

  it("puts the Cobra's driver-mode DPI inputs (F23/F24) on the DPI button", () => {
    const dpi = (code: string, label: string): RemapInput => ({
      code,
      kind: "key",
      label,
      gestureCapable: code === "KEY_F24",
      requiresDriverMode: true,
    });
    const inputs = [
      ...COBRA,
      dpi("KEY_F23", "DPI button (click)"),
      dpi("KEY_F24", "DPI button (hold)"),
    ];
    const layout = layoutCallouts(inputs);
    expect(column(inputs, "right")).toEqual(["BTN_RIGHT", "BTN_MIDDLE", "KEY_F23", "KEY_F24"]);
    const spots = layout.callouts.filter((c) => c.input.requiresDriverMode).map((c) => c.anchor);
    expect(spots).toEqual([MOUSE_SPOTS.dpi, MOUSE_SPOTS.dpi]);
    expect(inputs.every(isMouseDiagramInput)).toBe(true);
    // A plain keyboard F23 is not a mouse input.
    expect(isMouseDiagramInput({ ...dpi("KEY_F23", "F23"), requiresDriverMode: false })).toBe(
      false,
    );
  });

  it("still shows inputs with no known spot, on the shorter column and without a leader", () => {
    const layout = layoutCallouts([...COBRA, input("BTN_TASK")]);
    const task = layout.callouts.find((c) => c.input.code === "BTN_TASK");
    expect(task).toMatchObject({ side: "right", anchor: null, slot: 2 });
    expect(layout.left).toBe(3);
    expect(layout.right).toBe(3);
  });

  it("shows only what the backend reports", () => {
    const layout = layoutCallouts([input("BTN_LEFT"), input("BTN_RIGHT")]);
    expect(layout.callouts.map((c) => c.input.code)).toEqual(["BTN_LEFT", "BTN_RIGHT"]);
    expect(layout.rows).toBe(3);
  });
});

describe("photo calibration", () => {
  const COBRA_URL = "https://dl.razerzone.com/src2/15141/15141-1-en-v1.png";
  const dpi = (code: string): RemapInput => ({
    code,
    kind: "key",
    label: code === "KEY_F23" ? "DPI button (click)" : "DPI button (hold)",
    gestureCapable: false,
    requiresDriverMode: true,
  });
  const docked = [...COBRA, dpi("KEY_F23"), dpi("KEY_F24")];

  it("covers every Cobra HyperSpeed input, docked or not", () => {
    for (const inputs of [COBRA, docked]) {
      const cal = photoCalibrationFor(COBRA_URL, inputs);
      expect(cal).not.toBeNull();
      if (!cal) return;
      const layout = layoutCallouts(inputs, 3, cal.spots);
      expect(layout.callouts.every((c) => c.anchor !== null)).toBe(true);
      // Same sides and order as the line-art, so callouts don't jump.
      expect(layout.callouts.map((c) => [c.side, c.slot])).toEqual(
        layoutCallouts(inputs).callouts.map((c) => [c.side, c.slot]),
      );
      for (const c of layout.callouts) {
        expect(c.anchor?.x).toBeGreaterThanOrEqual(cal.view.x);
        expect(c.anchor?.x).toBeLessThanOrEqual(cal.view.x + cal.view.width);
        expect(c.anchor?.y).toBeGreaterThanOrEqual(cal.view.y);
        expect(c.anchor?.y).toBeLessThanOrEqual(cal.view.y + cal.view.height);
      }
    }
  });

  it("anchors the DPI inputs behind the wheel and the side buttons on the left edge", () => {
    const cal = PHOTO_CALIBRATIONS[COBRA_URL];
    if (!cal) throw new Error("missing");
    const { wheel, dpi: dpiSpot, forward, back, left } = cal.spots;
    expect(dpiSpot && wheel && dpiSpot.y > wheel.y).toBe(true);
    expect(forward && back && forward.y < back.y).toBe(true);
    expect(forward && left && forward.x < left.x).toBe(true);
  });

  it("is per image URL: unknown images keep the line-art", () => {
    expect(photoCalibrationFor("https://dl.razerzone.com/src/1/other.png", COBRA)).toBeNull();
    expect(photoCalibrationFor("toString", COBRA)).toBeNull();
    // Inputs without a known spot don't block a calibration.
    expect(photoCalibrationFor(COBRA_URL, [...COBRA, input("BTN_TASK")])).not.toBeNull();
  });

  it("calibrates the mock's placeholder", () => {
    expect(photoCalibrationFor("mock://tuxrazer/mouse-placeholder.png", docked)).not.toBeNull();
  });
});
