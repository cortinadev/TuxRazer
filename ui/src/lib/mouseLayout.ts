// SPDX-License-Identifier: GPL-3.0-or-later
// Data-driven layout of the Buttons diagram: which side of the mouse outline
// each remappable input sits on, and where its leader line points. Inputs the
// backend reports but that have no known spot on a generic mouse still get a
// callout (without a leader line), so new inputs appear without UI changes.

import type { RemapInput } from "../bindings/RemapInput";

export type Side = "left" | "right";

/** A point on the mouse outline, in `MOUSE_VIEWBOX` units. */
export interface Anchor {
  x: number;
  y: number;
  side: Side;
}

export const MOUSE_VIEWBOX = { width: 160, height: 260 } as const;

/** Spots on the generic mouse outline drawn by `MouseArt`. */
export const MOUSE_SPOTS = {
  left: { x: 44, y: 40, side: "left" },
  right: { x: 116, y: 40, side: "right" },
  wheel: { x: 88, y: 50, side: "right" },
  dpi: { x: 80, y: 80, side: "right" },
  forward: { x: 16, y: 128, side: "left" },
  back: { x: 16, y: 158, side: "left" },
} as const satisfies Record<string, Anchor>;

const BY_CODE: Record<string, Anchor> = {
  BTN_LEFT: MOUSE_SPOTS.left,
  BTN_RIGHT: MOUSE_SPOTS.right,
  BTN_MIDDLE: MOUSE_SPOTS.wheel,
  BTN_EXTRA: MOUSE_SPOTS.forward,
  BTN_FORWARD: MOUSE_SPOTS.forward,
  BTN_SIDE: MOUSE_SPOTS.back,
  BTN_BACK: MOUSE_SPOTS.back,
};

/** Where an input sits on the outline, or null when it has no known spot. */
export function anchorFor(
  input: Pick<RemapInput, "code" | "label" | "requiresDriverMode">,
): Anchor | null {
  const known = BY_CODE[input.code];
  if (known) return known;
  // A DPI button (click or hold) exposed as its own input: the Cobra's
  // driver-mode keys (KEY_F23/KEY_F24), or anything named after DPI.
  if (input.requiresDriverMode || /dpi/i.test(input.code) || /\bdpi\b/i.test(input.label))
    return MOUSE_SPOTS.dpi;
  return null;
}

/** Inputs drawn around the mouse outline: mouse buttons and the DPI button. */
export function isMouseDiagramInput(input: RemapInput): boolean {
  return input.kind === "mouseButton" || anchorFor(input) === MOUSE_SPOTS.dpi;
}

export interface Callout {
  input: RemapInput;
  side: Side;
  anchor: Anchor | null;
  /** Position within its side's column, top to bottom. */
  slot: number;
}

export interface CalloutLayout {
  /** In the inputs' original order (the DOM order). */
  callouts: Callout[];
  left: number;
  right: number;
  /** Rows the tallest column needs (at least `minRows`). */
  rows: number;
}

/**
 * Assigns each input a side and a slot. Inputs with an anchor go on its side,
 * ordered top to bottom by the anchor; the rest fill the shorter column.
 */
export function layoutCallouts(inputs: readonly RemapInput[], minRows = 3): CalloutLayout {
  const placed = inputs.map((input) => ({ input, anchor: anchorFor(input) }));
  const columns: Record<Side, { input: RemapInput; anchor: Anchor | null }[]> = {
    left: [],
    right: [],
  };
  for (const p of placed) if (p.anchor) columns[p.anchor.side].push(p);
  for (const side of ["left", "right"] as const) {
    columns[side].sort((a, b) => (a.anchor?.y ?? 0) - (b.anchor?.y ?? 0));
  }
  for (const p of placed) {
    if (p.anchor) continue;
    const side = columns.left.length < columns.right.length ? "left" : "right";
    columns[side].push(p);
  }
  const slotOf = new Map<RemapInput, { side: Side; slot: number }>();
  for (const side of ["left", "right"] as const) {
    columns[side].forEach((p, slot) => slotOf.set(p.input, { side, slot }));
  }
  const callouts = placed.map(({ input, anchor }) => {
    const pos = slotOf.get(input) ?? { side: "right" as const, slot: 0 };
    return { input, anchor, ...pos };
  });
  return {
    callouts,
    left: columns.left.length,
    right: columns.right.length,
    rows: Math.max(minRows, columns.left.length, columns.right.length),
  };
}
