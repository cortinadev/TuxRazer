// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { RemapInput } from "../bindings/RemapInput";
import { anchorFor, layoutCallouts } from "./mouseLayout";

const input = (code: string, label = code): RemapInput => ({
  code,
  kind: "mouseButton",
  label,
  gestureCapable: true,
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
    expect(anchorFor("BTN_DPI")).not.toBeNull();
    const layout = layoutCallouts([...COBRA, input("DPI_CLICK"), input("DPI_HOLD")]);
    const dpi = layout.callouts.filter((c) => c.input.code.startsWith("DPI"));
    expect(dpi).toHaveLength(2);
    expect(dpi.every((c) => c.side === "right" && c.anchor !== null)).toBe(true);
    expect(layout.rows).toBe(4);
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
