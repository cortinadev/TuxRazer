// SPDX-License-Identifier: GPL-3.0-or-later
import type { Effect } from "../bindings/Effect";
import type { EffectKind } from "../bindings/EffectKind";
import type { Rgb } from "../bindings/Rgb";

export const EFFECT_LABELS: Record<EffectKind, string> = {
  none: "Off",
  static: "Static",
  spectrum: "Spectrum cycle",
  wave: "Wave",
  breathSingle: "Breathing (one color)",
  breathDual: "Breathing (two colors)",
  breathRandom: "Breathing (random)",
  reactive: "Reactive",
  starlightSingle: "Starlight (one color)",
  starlightDual: "Starlight (two colors)",
  starlightRandom: "Starlight (random)",
};

/** Speed range per OpenRazer: 1 = fast. `null` when the effect has no speed. */
export function speedRange(kind: EffectKind): { min: number; max: number } | null {
  switch (kind) {
    case "reactive":
      return { min: 1, max: 4 };
    case "starlightSingle":
    case "starlightDual":
    case "starlightRandom":
      return { min: 1, max: 3 };
    default:
      return null;
  }
}

export const DEFAULT_COLOR: Rgb = { r: 143, g: 155, b: 255 };
const DEFAULT_COLOR_2: Rgb = { r: 255, g: 176, b: 32 };

/** Colors carried by an effect, in order. */
export function effectColors(effect: Effect | null): Rgb[] {
  if (!effect) return [];
  switch (effect.kind) {
    case "static":
    case "breathSingle":
    case "reactive":
    case "starlightSingle":
      return [effect.color];
    case "breathDual":
    case "starlightDual":
      return [effect.color1, effect.color2];
    default:
      return [];
  }
}

/** Builds an effect of `kind`, carrying over colors/speed/direction from `prev`. */
export function makeEffect(kind: EffectKind, prev: Effect | null): Effect {
  const colors = effectColors(prev);
  const c1 = colors[0] ?? DEFAULT_COLOR;
  const c2 = colors[1] ?? DEFAULT_COLOR_2;
  const prevSpeed = prev && "speed" in prev ? prev.speed : 2;
  const range = speedRange(kind);
  const speed = range ? Math.min(range.max, Math.max(range.min, prevSpeed)) : 2;
  const direction = prev?.kind === "wave" ? prev.direction : "right";
  switch (kind) {
    case "none":
    case "spectrum":
    case "breathRandom":
      return { kind };
    case "static":
    case "breathSingle":
      return { kind, color: c1 };
    case "wave":
      return { kind, direction };
    case "breathDual":
      return { kind, color1: c1, color2: c2 };
    case "reactive":
    case "starlightSingle":
      return { kind, color: c1, speed };
    case "starlightDual":
      return { kind, color1: c1, color2: c2, speed };
    case "starlightRandom":
      return { kind, speed };
  }
}

/** Returns a copy of `effect` with color `index` replaced (no-op if absent). */
export function withColor(effect: Effect, index: number, color: Rgb): Effect {
  switch (effect.kind) {
    case "static":
    case "breathSingle":
    case "reactive":
    case "starlightSingle":
      return index === 0 ? { ...effect, color } : effect;
    case "breathDual":
    case "starlightDual":
      return index === 0 ? { ...effect, color1: color } : { ...effect, color2: color };
    default:
      return effect;
  }
}

export function withSpeed(effect: Effect, speed: number): Effect {
  return "speed" in effect ? { ...effect, speed } : effect;
}
