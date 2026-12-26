// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { GROUP_ORDER, evdevFromCode, keyLabel, searchKeys, shortKeyLabel } from "../../lib/evdev";
import { LIMITS, comboError } from "../../lib/remap";

interface Props {
  /** Visible group label, e.g. "Keys to send". */
  label: string;
  combo: string[];
  onChange: (combo: string[]) => void;
  /** Hide the validation message (the parent shows its own). */
  quiet?: boolean;
}

/**
 * Edits a key combination: record it by pressing the keys, or add keys and
 * mouse buttons from a searchable list. Codes are evdev names, so what is
 * recorded is the physical key, whatever the keyboard layout.
 */
export function ComboEditor({ label, combo, onChange, quiet }: Props) {
  const id = useId();
  const [recording, setRecording] = useState(false);
  const [live, setLive] = useState<string[]>([]);
  const [note, setNote] = useState<string | null>(null);
  const pressed = useRef<string[]>([]);
  const held = useRef(new Set<string>());
  const error = comboError(combo);

  const reset = () => {
    pressed.current = [];
    held.current.clear();
    setLive([]);
  };

  const start = () => {
    reset();
    setNote(null);
    setRecording(true);
  };

  const stop = () => {
    reset();
    setRecording(false);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLButtonElement>) => {
    if (!recording) return;
    // Everything is captured while recording, including Tab and Escape.
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat) return;
    const code = evdevFromCode(e.code);
    if (!code) {
      setNote(
        `That key (${e.code || e.key || "unknown"}) cannot be recorded. Choose it from the list instead.`,
      );
      return;
    }
    held.current.add(code);
    if (pressed.current.includes(code)) return;
    if (pressed.current.length >= LIMITS.comboMax) {
      setNote(`Only the first ${LIMITS.comboMax} keys are kept.`);
      return;
    }
    pressed.current = [...pressed.current, code];
    setLive(pressed.current);
  };

  const onKeyUp = (e: KeyboardEvent<HTMLButtonElement>) => {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    const code = evdevFromCode(e.code);
    if (code) held.current.delete(code);
    if (held.current.size === 0 && pressed.current.length > 0) {
      const recorded = pressed.current;
      stop();
      setNote(null);
      onChange(recorded);
    }
  };

  const remove = (code: string) => onChange(combo.filter((c) => c !== code));

  const shown = recording ? live : combo;

  return (
    <fieldset className="combo-editor">
      <legend>{label}</legend>
      <div className="combo-row">
        <ul className="combo-keys" aria-label={`${label}: current keys`}>
          {shown.length === 0 && <li className="muted small">No keys yet</li>}
          {shown.map((code) => (
            <li key={code} className="keycap">
              <span title={code}>{shortKeyLabel(code)}</span>
              {!recording && (
                <button
                  type="button"
                  className="keycap-remove"
                  aria-label={`Remove ${keyLabel(code)}`}
                  onClick={() => remove(code)}
                >
                  ×
                </button>
              )}
            </li>
          ))}
        </ul>
        <button
          type="button"
          className={`btn btn-secondary btn-small record-btn${recording ? " recording" : ""}`}
          aria-pressed={recording}
          aria-describedby={`${id}-rec-hint`}
          onClick={() => (recording ? stop() : start())}
          onKeyDown={onKeyDown}
          onKeyUp={onKeyUp}
          onBlur={() => recording && stop()}
        >
          {recording ? "Recording… press keys" : "Press keys to record"}
        </button>
        {combo.length > 0 && !recording && (
          <button type="button" className="btn btn-ghost btn-small" onClick={() => onChange([])}>
            Clear
          </button>
        )}
      </div>
      <p id={`${id}-rec-hint`} className="sr-only">
        Activate, then hold the keys together and release them. Up to {LIMITS.comboMax} keys.
      </p>
      {note && (
        <p className="field-error" role="status">
          {note}
        </p>
      )}
      {!quiet && error && combo.length > 0 && <p className="field-error">{error}</p>}
      <KeyPicker
        label={label}
        disabled={combo.length >= LIMITS.comboMax || recording}
        exclude={combo}
        onPick={(code) => onChange([...combo, code])}
      />
    </fieldset>
  );
}

function KeyPicker({
  label,
  disabled,
  exclude,
  onPick,
}: {
  label: string;
  disabled: boolean;
  exclude: string[];
  onPick: (code: string) => void;
}) {
  const id = useId();
  const [query, setQuery] = useState("");
  const [choice, setChoice] = useState("");
  const options = useMemo(
    () => searchKeys(query).filter((o) => !exclude.includes(o.code)),
    [query, exclude],
  );
  const selected = options.some((o) => o.code === choice) ? choice : (options[0]?.code ?? "");

  return (
    <details className="key-picker">
      <summary>Choose from list</summary>
      <div className="key-picker-body">
        <div className="field">
          <label htmlFor={`${id}-q`}>Search keys and buttons</label>
          <input
            id={`${id}-q`}
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="e.g. F13, middle, volume"
          />
        </div>
        <div className="field">
          <label htmlFor={`${id}-sel`}>Key or button for {label.toLowerCase()}</label>
          <select
            id={`${id}-sel`}
            size={6}
            value={selected}
            onChange={(e) => setChoice(e.target.value)}
          >
            {GROUP_ORDER.map((g) => {
              const inGroup = options.filter((o) => o.group === g);
              if (inGroup.length === 0) return null;
              return (
                <optgroup key={g} label={g}>
                  {inGroup.map((o) => (
                    <option key={o.code} value={o.code}>
                      {o.label}
                    </option>
                  ))}
                </optgroup>
              );
            })}
          </select>
        </div>
        <button
          type="button"
          className="btn btn-secondary btn-small"
          disabled={disabled || !selected}
          onClick={() => {
            onPick(selected);
            setChoice("");
          }}
        >
          Add key
        </button>
        {options.length === 0 && <p className="muted small">No key matches.</p>}
      </div>
    </details>
  );
}
