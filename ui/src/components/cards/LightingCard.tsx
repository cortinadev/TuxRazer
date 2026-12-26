// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, useState } from "react";
import { errorMessage, errorTitle, type TuxApiError } from "../../api/errors";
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
  /**
   * For zones covered by All LEDs: the "Same as All LEDs" switch. While on,
   * the zone's own controls are hidden and `state` is what All LEDs shows.
   */
  follow?: { on: boolean; onChange: (on: boolean) => Promise<void> };
  /** Why this zone's own configuration could not be applied or saved. */
  zoneError?: TuxApiError | null;
}

const sameEffect = (a: Effect | null, b: Effect | null) => JSON.stringify(a) === JSON.stringify(b);

export function LightingCard({
  deviceId,
  caps,
  state,
  coveredZones = [],
  mayBeOutdated = false,
  follow,
  zoneError = null,
}: Props) {
  const id = useId();
  const [switching, setSwitching] = useState(false);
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
    : follow
      ? `Optional: give the ${ZONE_LABELS[caps.zone].toLowerCase()} its own lighting instead of ${ALL_LEDS_LABEL}.`
      : undefined;
  const following = follow?.on ?? false;

  const zoneErrorView = zoneError && (
    <div className="inline-error" role="alert">
      <strong>{errorTitle(zoneError.kind)}:</strong>{" "}
      {`The ${ZONE_LABELS[caps.zone].toLowerCase()}'s own lighting was not applied. `}
      {errorMessage(zoneError)}
    </div>
  );

  const followSwitch = follow && (
    <label className="checkbox follow-switch">
      <input
        type="checkbox"
        role="switch"
        className="switch"
        checked={following}
        disabled={switching || status === "applying"}
        aria-describedby={`${id}-follow-desc`}
        onChange={(e) => {
          const on = e.target.checked;
          revert();
          touch();
          setSwitching(true);
          void follow.onChange(on).finally(() => setSwitching(false));
        }}
      />
      Same as {ALL_LEDS_LABEL}
    </label>
  );

  if (following) {
    return (
      <SettingCard title={title} hint={hint} className="card-override">
        {followSwitch}
        <p id={`${id}-follow-desc`} className="muted small">
          {switching
            ? "Applying…"
            : `Shows the ${ALL_LEDS_LABEL} lighting${
                appliedEffect ? ` (currently ${EFFECT_LABELS[appliedEffect.kind]})` : ""
              }. Turn off to keep its own settings when ${ALL_LEDS_LABEL} changes.`}
        </p>
        {zoneErrorView}
      </SettingCard>
    );
  }

  return (
    <SettingCard
      title={title}
      hint={hint}
      className={allLeds ? "card-primary" : follow ? "card-override" : undefined}
      editable={{
        dirty: effectDirty || brightnessDirty,
        status,
        error,
        onApply,
        onRevert: revert,
      }}
    >
      {followSwitch}
      {follow && (
        <p id={`${id}-follow-desc`} className="muted small">
          Keeps its own settings: TuxRazer re-applies them after every {ALL_LEDS_LABEL} change.
        </p>
      )}
      {zoneErrorView}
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
