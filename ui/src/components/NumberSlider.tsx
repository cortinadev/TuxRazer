// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, useState, type CSSProperties, type KeyboardEvent } from "react";

interface Props {
  label: string;
  value: number;
  min: number;
  max: number;
  /** Largest value the numeric field accepts, when it goes past the slider's `max`. */
  inputMax?: number;
  step?: number;
  unit?: string;
  /** Formats the value for screen readers (aria-valuetext) and the readout. */
  format?: (v: number) => string;
  /** Normalizes a slider position (e.g. snap to grid). Defaults to identity. */
  normalizeSlider?: (v: number) => number;
  /** Normalizes a typed value (e.g. clamp). Defaults to clamp + round. */
  normalizeInput?: (v: number) => number;
  /** Returns a message when typed text is not acceptable as-is. */
  validate?: (v: number | null) => string | null;
  /** Hide the numeric field (slider + readout only). */
  hideInput?: boolean;
  disabled?: boolean;
  onChange: (v: number) => void;
}

function parse(text: string): number | null {
  const t = text.trim();
  if (!/^-?\d+(\.\d+)?$/.test(t)) return null;
  return Number(t);
}

/**
 * Range slider + numeric field. Purely local: it reports values through
 * `onChange` and never writes to the device itself.
 */
export function NumberSlider({
  label,
  value,
  min,
  max,
  inputMax,
  step = 1,
  unit,
  format,
  normalizeSlider = (v) => v,
  normalizeInput,
  validate,
  hideInput,
  disabled,
  onChange,
}: Props) {
  const id = useId();
  const [text, setText] = useState<string | null>(null);
  const fieldMax = Math.max(max, inputMax ?? max);
  const clamp = normalizeInput ?? ((v: number) => Math.min(fieldMax, Math.max(min, Math.round(v))));
  const message =
    text === null
      ? null
      : validate
        ? validate(parse(text))
        : parse(text) === null
          ? "Enter a number."
          : null;
  const fill = max > min ? ((Math.min(max, Math.max(min, value)) - min) / (max - min)) * 100 : 0;
  const readout = format ? format(value) : `${value}${unit ? ` ${unit}` : ""}`;

  const commitText = () => {
    if (text === null) return;
    const n = parse(text);
    if (n !== null) onChange(clamp(n));
    setText(null);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") commitText();
    if (e.key === "Escape") setText(null);
  };

  return (
    <div className="slider-field">
      <div className="slider-label-row">
        <label htmlFor={`${id}-range`}>{label}</label>
        {hideInput && <output htmlFor={`${id}-range`}>{readout}</output>}
      </div>
      <div className="slider-row">
        <input
          id={`${id}-range`}
          type="range"
          min={min}
          max={max}
          step={step}
          value={value}
          disabled={disabled}
          aria-valuetext={readout}
          style={{ "--fill": `${fill}%` } as CSSProperties}
          onChange={(e) => onChange(normalizeSlider(Number(e.target.value)))}
        />
        {!hideInput && (
          <span className="number-wrap">
            <input
              type="text"
              inputMode="numeric"
              className="number-input"
              aria-label={`${label} value${unit ? ` in ${unit}` : ""}`}
              aria-invalid={message ? true : undefined}
              aria-describedby={message ? `${id}-msg` : undefined}
              value={text ?? String(value)}
              disabled={disabled}
              onFocus={() => setText(String(value))}
              onChange={(e) => {
                setText(e.target.value);
                const n = parse(e.target.value);
                if (n !== null && n >= min && n <= fieldMax) onChange(clamp(n));
              }}
              onBlur={commitText}
              onKeyDown={onKeyDown}
            />
            {unit && <span className="unit">{unit}</span>}
          </span>
        )}
      </div>
      {message && (
        <p id={`${id}-msg`} className="field-error">
          {message} Leaving the field clamps it to {min}–{fieldMax}.
        </p>
      )}
    </div>
  );
}
