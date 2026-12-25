// SPDX-License-Identifier: GPL-3.0-or-later
import { useId } from "react";

interface Props<T extends string | number> {
  legend: string;
  options: readonly { value: T; label: string }[];
  value: T | null;
  onChange: (v: T) => void;
  disabled?: boolean;
}

/** Native radio group styled as a segmented control (arrow keys work for free). */
export function Segmented<T extends string | number>({
  legend,
  options,
  value,
  onChange,
  disabled,
}: Props<T>) {
  const name = useId();
  return (
    <fieldset className="segmented" disabled={disabled}>
      <legend>{legend}</legend>
      <div className="segmented-options">
        {options.map((o) => (
          <label key={String(o.value)} className="segment">
            <input
              type="radio"
              name={name}
              value={String(o.value)}
              checked={value === o.value}
              onChange={() => onChange(o.value)}
            />
            <span>{o.label}</span>
          </label>
        ))}
      </div>
    </fieldset>
  );
}
