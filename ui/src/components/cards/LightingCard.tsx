// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, useState } from "react";
import type { Effect } from "../../bindings/Effect";
import type { EffectKind } from "../../bindings/EffectKind";
import type { LightingZone } from "../../bindings/LightingZone";
import type { LightingZoneCaps } from "../../bindings/LightingZoneCaps";
import type { SettingChange } from "../../bindings/SettingChange";
import type { ZoneState } from "../../bindings/ZoneState";
import { hexToRgb, rgbToHex } from "../../lib/color";
import {
  EFFECT_LABELS,
  effectColors,
  makeEffect,
  speedRange,
  withColor,
  withSpeed,
} from "../../lib/effects";
import { ALL_LEDS_LABEL, ZONE_LABELS, formatList, zoneLabel } from "../../lib/format";
import { NumberSlider } from "../NumberSlider";
import { Segmented } from "../Segmented";
import { SettingCard } from "./SettingCard";
import { useApply } from "./useApply";

interface Props {
  deviceId: string;
  caps: LightingZoneCaps;
  state: ZoneState | undefined;
  /** Other zones a write to this card repaints (only for `main`; see `zonesCoveredByMain`). */
  coveredZones?: readonly LightingZone[];
  /** True when an "All LEDs" write may have made this zone's reported state outdated. */
  mayBeOutdated?: boolean;
}

const sameEffect = (a: Effect | null, b: Effect | null) => JSON.stringify(a) === JSON.stringify(b);

export function LightingCard({
  deviceId,
  caps,
  state,
  coveredZones = [],
  mayBeOutdated = false,
}: Props) {
  const id = useId();
  const { status, error, apply, touch } = useApply(deviceId);
  const [draftEffect, setDraftEffect] = useState<Effect | null>(null);
  const [draftBrightness, setDraftBrightness] = useState<number | null>(null);

  const appliedEffect = state?.effect ?? null;
  const appliedBrightness = state?.brightness ?? null;
  const effect = draftEffect ?? appliedEffect;
  const effectDirty = draftEffect !== null && !sameEffect(draftEffect, appliedEffect);
  const brightnessDirty = draftBrightness !== null && draftBrightness !== appliedBrightness;
  const hasEffects = caps.effects.length > 0;

  const editEffect = (e: Effect) => {
    touch();
    setDraftEffect(e);
  };
  const revert = () => {
    setDraftEffect(null);
    setDraftBrightness(null);
  };
  const onApply = () => {
    const changes: SettingChange[] = [];
    if (effectDirty) changes.push({ kind: "effect", zone: caps.zone, effect: draftEffect });
    if (brightnessDirty)
      changes.push({ kind: "brightness", zone: caps.zone, value: draftBrightness });
    void apply(changes, revert);
  };

  const colors = effectColors(effect);
  const speed = effect ? speedRange(effect.kind) : null;
  const allLeds = caps.zone === "main" && coveredZones.length > 0;
  const title =
    caps.zone === "main" && !allLeds
      ? "Lighting"
      : `Lighting: ${zoneLabel(caps.zone, allLeds ? coveredZones : [])}`;
  const hint = allLeds
    ? `Changes every LED on the device, including ${formatList(coveredZones.map((z) => ZONE_LABELS[z]))}.`
    : undefined;

  return (
    <SettingCard
      title={title}
      hint={hint}
      editable={{
        dirty: effectDirty || brightnessDirty,
        status,
        error,
        onApply,
        onRevert: revert,
      }}
    >
      {mayBeOutdated && (
        <p className="zone-note muted small" role="note">
          Updated by {ALL_LEDS_LABEL}. The reported effect may be outdated.
        </p>
      )}

      {hasEffects && (
        <div className="field">
          <label htmlFor={`${id}-effect`}>Effect</label>
          <select
            id={`${id}-effect`}
            value={effect?.kind ?? ""}
            onChange={(e) => editEffect(makeEffect(e.target.value as EffectKind, effect))}
          >
            {!effect && (
              <option value="" disabled>
                Unknown (not reported by the device)
              </option>
            )}
            {caps.effects.map((k) => (
              <option key={k} value={k}>
                {EFFECT_LABELS[k]}
              </option>
            ))}
          </select>
        </div>
      )}

      {effect && colors.length > 0 && (
        <div className="color-row">
          {colors.map((c, i) => (
            <div key={i} className="color-field">
              <input
                id={`${id}-color-${i}`}
                type="color"
                value={rgbToHex(c)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) editEffect(withColor(effect, i, rgb));
                }}
              />
              <label htmlFor={`${id}-color-${i}`}>
                {colors.length > 1 ? `Color ${i + 1}` : "Color"}
              </label>
              <code className="muted" aria-hidden="true">
                {rgbToHex(c)}
              </code>
            </div>
          ))}
        </div>
      )}

      {effect?.kind === "wave" && (
        <Segmented
          legend="Wave direction"
          options={[
            { value: "left", label: "Left" },
            { value: "right", label: "Right" },
          ]}
          value={effect.direction}
          onChange={(direction) => editEffect({ ...effect, direction })}
        />
      )}

      {effect && speed && "speed" in effect && (
        <Segmented
          legend="Speed"
          options={Array.from({ length: speed.max - speed.min + 1 }, (_, i) => {
            const v = speed.min + i;
            const label =
              v === speed.min ? `${v} (fast)` : v === speed.max ? `${v} (slow)` : `${v}`;
            return { value: v, label };
          })}
          value={effect.speed}
          onChange={(v) => editEffect(withSpeed(effect, v))}
        />
      )}

      {caps.brightness && (
        <>
          <NumberSlider
            label="Brightness"
            min={0}
            max={100}
            unit="%"
            format={(v) => `${Math.round(v)}%`}
            hideInput
            value={draftBrightness ?? appliedBrightness ?? 100}
            onChange={(v) => {
              touch();
              setDraftBrightness(v);
            }}
          />
          {appliedBrightness === null && (
            <p className="muted">Current brightness could not be read.</p>
          )}
        </>
      )}
    </SettingCard>
  );
}
