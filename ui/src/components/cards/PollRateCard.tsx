// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from "react";
import { formatHz } from "../../lib/format";
import { Segmented } from "../Segmented";
import { SettingCard } from "./SettingCard";
import { useApply } from "./useApply";

interface Props {
  deviceId: string;
  rates: number[];
  current: number | null;
}

export function PollRateCard({ deviceId, rates, current }: Props) {
  const { status, error, apply, touch } = useApply(deviceId);
  const [draft, setDraft] = useState<number | null>(null);
  const shown = draft ?? current;
  const dirty = draft !== null && draft !== current;
  const revert = () => setDraft(null);

  return (
    <SettingCard
      title="Polling rate"
      editable={{
        dirty,
        status,
        error,
        onRevert: revert,
        onApply: () => {
          if (draft !== null) void apply([{ kind: "pollRate", hz: draft }], revert);
        },
      }}
    >
      {current === null && <p className="muted">Current polling rate could not be read.</p>}
      <Segmented
        legend="Reports per second"
        options={rates.map((r) => ({ value: r, label: formatHz(r) }))}
        value={shown}
        onChange={(v) => {
          touch();
          setDraft(v);
        }}
      />
    </SettingCard>
  );
}
