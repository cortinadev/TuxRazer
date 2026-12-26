// SPDX-License-Identifier: GPL-3.0-or-later
// Data-driven layout of the Buttons diagram: which side of the mouse outline
// each remappable input sits on, and where its leader line points. Inputs the
// backend reports but that have no known spot on a generic mouse still get a
// callout (without a leader line), so new inputs appear without UI changes.
//
// Product photos (opt-in, downloaded from the URL the backend reports) are
// calibrated per image URL in `PHOTO_CALIBRATIONS`; an image without an entry
// is shown in the device header only, and the Buttons diagram keeps the
// line-art.

import type { LightingZone } from "../bindings/LightingZone";
import type { RemapInput } from "../bindings/RemapInput";

export type Side = "left" | "right";

/** A point on the mouse outline, in `MOUSE_VIEWBOX` units (or image px). */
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

export type SpotName = keyof typeof MOUSE_SPOTS;
export type Spots = Readonly<Partial<Record<SpotName, Anchor>>>;

const BY_CODE: Record<string, SpotName> = {
  BTN_LEFT: "left",
  BTN_RIGHT: "right",
  BTN_MIDDLE: "wheel",
  BTN_EXTRA: "forward",
  BTN_FORWARD: "forward",
  BTN_SIDE: "back",
  BTN_BACK: "back",
};

type InputKey = Pick<RemapInput, "code" | "label" | "requiresDriverMode">;

/** Which spot an input belongs to, or null when it has no known spot. */
export function spotFor(input: InputKey): SpotName | null {
  const known = BY_CODE[input.code];
  if (known) return known;
  // A DPI button (click or hold) exposed as its own input: the Cobra's
  // driver-mode keys (KEY_F23/KEY_F24), or anything named after DPI.
  if (input.requiresDriverMode || /dpi/i.test(input.code) || /\bdpi\b/i.test(input.label))
    return "dpi";
  return null;
}

/** Where an input sits on the outline (or photo), or null without a spot. */
export function anchorFor(input: InputKey, spots: Spots = MOUSE_SPOTS): Anchor | null {
  const spot = spotFor(input);
  return spot ? (spots[spot] ?? null) : null;
}

/** Inputs drawn around the mouse outline: mouse buttons and the DPI button. */
export function isMouseDiagramInput(input: RemapInput): boolean {
  return input.kind === "mouseButton" || spotFor(input) === "dpi";
}

/** Where a product photo's buttons are, in the image's own pixels. */
export interface PhotoCalibration {
  /** The image's intrinsic size. */
  width: number;
  height: number;
  /** The part of the image the diagram shows (the mouse, without margins). */
  view: { x: number; y: number; width: number; height: number };
  spots: Spots;
  /**
   * Where each lighting zone glows on the photo, as an SVG path in image px:
   * `fill` paints a closed shape, `stroke` (with its width) traces a strip.
   */
  lights?: Readonly<Partial<Record<LightingZone, PhotoLight>>>;
}

export interface PhotoLight {
  d: string;
  /** Stroke width for a strip; omitted for a filled shape. */
  stroke?: number;
}

/**
 * Calibrated product photos, keyed by the exact image URL the backend reports
 * (OpenRazer's `getDeviceImage`). A docked device reports the same URL as the
 * device itself, so one entry covers both.
 */
export const PHOTO_CALIBRATIONS: Readonly<Record<string, PhotoCalibration>> = {
  // Razer Cobra HyperSpeed: 600×600 top-down view, measured on the image.
  "https://dl.razerzone.com/src2/15141/15141-1-en-v1.png": {
    width: 600,
    height: 600,
    view: { x: 166, y: 85, width: 260, height: 480 },
    spots: {
      left: { x: 232, y: 165, side: "left" },
      right: { x: 362, y: 165, side: "right" },
      wheel: { x: 296, y: 180, side: "right" },
      // The DPI button sits right behind the wheel.
      dpi: { x: 296, y: 254, side: "right" },
      // Side buttons on the left edge: forward in front, back behind it.
      forward: { x: 193, y: 256, side: "left" },
      back: { x: 197, y: 320, side: "left" },
    },
    lights: {
      // The underglow strip around the back of the mouse (All LEDs).
      main: { d: "M 196 432 C 196 502 232 532 298 532 C 364 532 400 502 400 432", stroke: 18 },
      // The logo on the palm rest.
      logo: { d: "M 266 446 a 32 18 0 1 0 64 0 a 32 18 0 1 0 -64 0 Z" },
    },
  },
  // Razer Mouse Dock Pro: 600×600, the dock plus its wireless puck. Lighting
  // only (no buttons).
  "https://dl.razerzone.com/src2/6229/6229-1-en-v2.png": {
    width: 600,
    height: 600,
    view: { x: 30, y: 20, width: 540, height: 560 },
    spots: {},
    lights: {
      // The ring around the dock's base.
      main: {
        d: "M 48 300 A 120 120 0 0 1 288 300 L 288 432 A 120 120 0 0 1 48 432 Z",
        stroke: 16,
      },
    },
  },
  // Razer Huntsman V2 Tenkeyless: 600×601 with the wrist rest. Lighting only.
  "https://dl.razerzone.com/src/5638/5638-1-en-v1.png": {
    width: 600,
    height: 601,
    view: { x: 40, y: 80, width: 520, height: 395 },
    spots: {},
    lights: {
      // Every key (per-key backlight; one zone in OpenRazer).
      main: { d: "M 52 152 H 546 V 336 H 52 Z" },
    },
  },
  // TuxRazer's own placeholder, served by the mock backend (MOCK_IMAGE_URL).
  "mock://tuxrazer/mouse-placeholder.png": {
    width: 600,
    height: 600,
    view: { x: 170, y: 90, width: 260, height: 450 },
    spots: {
      left: { x: 245, y: 170, side: "left" },
      right: { x: 355, y: 170, side: "right" },
      wheel: { x: 300, y: 176, side: "right" },
      dpi: { x: 300, y: 251, side: "right" },
      forward: { x: 193, y: 268, side: "left" },
      back: { x: 193, y: 332, side: "left" },
    },
    lights: {
      logo: { d: "M 282 425 a 18 18 0 1 0 36 0 a 18 18 0 1 0 -36 0 Z" },
    },
  },
};

/** The calibration for `url`, if any. */
export function photoCalibrationOf(url: string): PhotoCalibration | null {
  return Object.hasOwn(PHOTO_CALIBRATIONS, url) ? (PHOTO_CALIBRATIONS[url] ?? null) : null;
}

/**
 * The calibration for `url` if it covers every input that has a spot;
 * otherwise null, and the diagram keeps the line-art.
 */
export function photoCalibrationFor(
  url: string,
  inputs: readonly InputKey[],
): PhotoCalibration | null {
  const cal = photoCalibrationOf(url);
  if (!cal) return null;
  const covered = inputs.every((i) => {
    const spot = spotFor(i);
    return spot === null || cal.spots[spot] !== undefined;
  });
  return covered ? cal : null;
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
export function layoutCallouts(
  inputs: readonly RemapInput[],
  minRows = 3,
  spots: Spots = MOUSE_SPOTS,
): CalloutLayout {
  const placed = inputs.map((input) => ({ input, anchor: anchorFor(input, spots) }));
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
