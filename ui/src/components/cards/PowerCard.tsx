// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from "react";
import type { RangeU32 } from "../../bindings/RangeU32";
import type { SettingChange } from "../../bindings/SettingChange";
import { formatDuration } from "../../lib/format";
import { NumberSlider } from "../NumberSlider";
import { SettingCard } from "./SettingCard";
import { useApply } from "./useApply";

interface Props {
  deviceId: string;
  idleRange: RangeU32 | null;
  thresholdRange: RangeU32 | null;
  idleTime: number | null;
  threshold: number | null;
}

function idleStep(r: RangeU32): number {
  return r.max - r.min >= 300 && r.min % 30 === 0 && r.max % 30 === 0 ? 30 : 1;
}

export function PowerCard({ deviceId, idleRange, thresholdRange, idleTime, threshold }: Props) {
  const { status, error, apply, touch } = useApply(deviceId);
  const [draftIdle, setDraftIdle] = useState<number | null>(null);
  const [draftThreshold, setDraftThreshold] = useState<number | null>(null);

  const idleDirty = draftIdle !== null && draftIdle !== idleTime;
  const thresholdDirty = draftThreshold !== null && draftThreshold !== threshold;
  const revert = () => {
    setDraftIdle(null);
    setDraftThreshold(null);
  };

  const onApply = () => {
    const changes: SettingChange[] = [];
    if (idleDirty) changes.push({ kind: "idleTime", seconds: draftIdle });
    if (thresholdDirty) changes.push({ kind: "lowBatteryThreshold", percent: draftThreshold });
    void apply(changes, revert);
  };

  return (
    <SettingCard
      title="Power"
      editable={{ dirty: idleDirty || thresholdDirty, status, error, onApply, onRevert: revert }}
    >
      {idleRange && (
        <NumberSlider
          label="Sleep after idle"
          min={idleRange.min}
          max={idleRange.max}
          step={idleStep(idleRange)}
          unit="s"
          format={formatDuration}
          hideInput
          value={draftIdle ?? idleTime ?? idleRange.max}
          onChange={(v) => {
            touch();
            setDraftIdle(v);
          }}
        />
      )}
      {idleRange && idleTime === null && (
        <p className="muted">Current idle time could not be read.</p>
      )}
      {thresholdRange && (
        <NumberSlider
          label="Low-battery warning"
          min={thresholdRange.min}
          max={thresholdRange.max}
          unit="%"
          format={(v) => `${v}%`}
          hideInput
          value={draftThreshold ?? threshold ?? thresholdRange.min}
          onChange={(v) => {
            touch();
            setDraftThreshold(v);
          }}
        />
      )}
      {thresholdRange && threshold === null && (
        <p className="muted">Current threshold could not be read.</p>
      )}
    </SettingCard>
  );
}
