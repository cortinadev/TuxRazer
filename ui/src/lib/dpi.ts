// SPDX-License-Identifier: GPL-3.0-or-later
import type { DpiCaps } from "../bindings/DpiCaps";

/** Clamps to [min, max] and rounds to an integer. Non-finite input becomes `min`. */
export function clampDpi(value: number, caps: Pick<DpiCaps, "min" | "max">): number {
  if (!Number.isFinite(value)) return caps.min;
  return Math.min(caps.max, Math.max(caps.min, Math.round(value)));
}

/**
 * Snaps to the slider grid (`min + k * step`) and clamps. The backend only
 * validates min/max, so `max` stays reachable even if it is off-grid.
 */
export function snapDpi(value: number, caps: Pick<DpiCaps, "min" | "max" | "step">): number {
  const clamped = clampDpi(value, caps);
  if (caps.step <= 1 || clamped === caps.max) return clamped;
  const snapped = caps.min + Math.round((clamped - caps.min) / caps.step) * caps.step;
  return clampDpi(snapped, caps);
}

/** Parses free text from a numeric field. Returns null for empty / non-numeric. */
export function parseDpiInput(text: string): number | null {
  const trimmed = text.trim();
  if (!/^\d+$/.test(trimmed)) return null;
  return Number.parseInt(trimmed, 10);
}

/** User-facing validation message, or null when the value is acceptable as-is. */
export function validateDpi(
  value: number | null,
  caps: Pick<DpiCaps, "min" | "max">,
): string | null {
  if (value === null || !Number.isFinite(value)) return "Enter a whole number.";
  if (!Number.isInteger(value)) return "DPI must be a whole number.";
  if (value < caps.min) return `Minimum is ${caps.min} DPI.`;
  if (value > caps.max) return `Maximum is ${caps.max} DPI.`;
  return null;
}
