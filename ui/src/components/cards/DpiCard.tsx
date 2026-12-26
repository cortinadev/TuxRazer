// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from "react";
import type { Dpi } from "../../bindings/Dpi";
import type { DpiCaps } from "../../bindings/DpiCaps";
import type { DpiStages } from "../../bindings/DpiStages";
import type { SettingChange } from "../../bindings/SettingChange";
import { clampDpi, snapDpi, validateDpi } from "../../lib/dpi";
import { NumberSlider } from "../NumberSlider";
import { SettingCard } from "./SettingCard";
import { useApply } from "./useApply";

interface Props {
  deviceId: string;
  caps: DpiCaps;
  dpi: Dpi | null;
  stages: DpiStages | null;
}

const sameDpi = (a: Dpi | null, b: Dpi | null) => a?.x === b?.x && a?.y === b?.y;

export function DpiCard({ deviceId, caps, dpi, stages }: Props) {
  const { status, error, apply, touch } = useApply(deviceId);
  const [draftDpi, setDraftDpi] = useState<Dpi | null>(null);
  const [draftActive, setDraftActive] = useState<number | null>(null);
  const [locked, setLocked] = useState(() => !dpi || dpi.x === dpi.y);

  const applied = dpi ?? { x: caps.min, y: caps.min };
  const shown = draftDpi ?? applied;
  const stagesSupported = caps.maxStages !== null && stages !== null && stages.stages.length > 0;
  const activeShown = draftActive ?? stages?.active ?? null;

  const activeChanged = draftActive !== null && draftActive !== stages?.active;
  const baseline = activeChanged ? (stages?.stages[draftActive - 1] ?? applied) : applied;
  const dpiChanged = draftDpi !== null && !sameDpi(draftDpi, dpi ? baseline : null);
  const dirty = activeChanged || dpiChanged;

  const edit = (next: Dpi) => {
    touch();
    setDraftDpi(next);
  };
  const setAxis = (axis: "x" | "y", v: number) => {
    if (locked || !caps.separateXy) edit({ x: v, y: v });
    else edit({ ...shown, [axis]: v });
  };

  const revert = () => {
    setDraftDpi(null);
    setDraftActive(null);
  };

  const onApply = () => {
    const changes: SettingChange[] = [];
    if (activeChanged && stages) {
      changes.push({ kind: "dpiStages", stages: { ...stages, active: draftActive } });
    }
    if (dpiChanged) {
      const next = caps.separateXy && !locked ? draftDpi : { x: draftDpi.x, y: draftDpi.x };
      changes.push({ kind: "dpi", dpi: next });
    }
    void apply(changes, revert);
  };

  const sliderProps = {
    min: caps.min,
    max: caps.max,
    step: caps.step,
    unit: "DPI",
    normalizeSlider: (v: number) => snapDpi(v, caps),
    normalizeInput: (v: number) => clampDpi(v, caps),
    validate: (v: number | null) => validateDpi(v, caps),
  };
  const xyIndependent = caps.separateXy && !locked;

  return (
    <SettingCard
      title="Sensitivity (DPI)"
      editable={{ dirty, status, error, onApply, onRevert: revert }}
    >
      {!dpi && <p className="muted">Current DPI could not be read; choose a value to set it.</p>}
      {stagesSupported && (
        <fieldset className="stage-chips">
          <legend>
            Active DPI stage <span className="muted">(stored on the device)</span>
          </legend>
          <div className="chips">
            {stages.stages.map((s, i) => {
              const n = i + 1;
              return (
                <label key={n} className="chip">
                  <input
                    type="radio"
                    name={`${deviceId}-stage`}
                    checked={activeShown === n}
                    onChange={() => {
                      touch();
                      setDraftActive(n);
                      setDraftDpi({ ...s });
                    }}
                  />
                  <span>
                    <span className="chip-index">{n}</span> {s.x === s.y ? s.x : `${s.x}×${s.y}`}
                  </span>
                </label>
              );
            })}
          </div>
        </fieldset>
      )}
      <NumberSlider
        label={xyIndependent ? "X DPI" : "DPI"}
        value={shown.x}
        onChange={(v) => setAxis("x", v)}
        {...sliderProps}
      />
      {xyIndependent && (
        <NumberSlider
          label="Y DPI"
          value={shown.y}
          onChange={(v) => setAxis("y", v)}
          {...sliderProps}
        />
      )}
      {caps.separateXy && (
        <label className="checkbox">
          <input
            type="checkbox"
            className="switch"
            checked={locked}
            onChange={(e) => {
              setLocked(e.target.checked);
              if (e.target.checked && shown.x !== shown.y) edit({ x: shown.x, y: shown.x });
            }}
          />
          Lock X and Y
        </label>
      )}
    </SettingCard>
  );
}
