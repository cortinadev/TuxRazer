// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, useState } from "react";
import type { Binding } from "../../bindings/Binding";
import type { RemapInput } from "../../bindings/RemapInput";
import { actionSummary } from "../../lib/remap";

interface Props {
  inputs: readonly RemapInput[];
  bindings: readonly Binding[];
  /** Inputs whose binding differs from the saved profile. */
  changed: ReadonlySet<string>;
  disabled?: boolean;
  onEdit: (input: RemapInput) => void;
  onReset: (input: RemapInput) => void;
}

/** Mouse buttons: a short list beside a generic mouse outline. */
export function MouseInputList(props: Props) {
  return (
    <div className="mouse-layout">
      <MouseOutline />
      <ul className="input-list" aria-label="Buttons">
        {props.inputs.map((i) => (
          <InputRow key={i.code} input={i} {...props} />
        ))}
      </ul>
    </div>
  );
}

/** Keyboard keys: compact list with search and a "remapped only" filter. */
export function KeyInputList(props: Props) {
  const id = useId();
  const [query, setQuery] = useState("");
  const [onlyRemapped, setOnlyRemapped] = useState(false);
  const q = query.trim().toLowerCase();
  const bound = new Set(props.bindings.map((b) => b.input));
  const shown = props.inputs.filter(
    (i) =>
      (!onlyRemapped || bound.has(i.code)) &&
      (!q || i.label.toLowerCase().includes(q) || i.code.toLowerCase().includes(q)),
  );
  return (
    <div className="key-list">
      <div className="key-list-tools">
        <div className="field">
          <label htmlFor={`${id}-q`}>Search keys</label>
          <input
            id={`${id}-q`}
            type="search"
            value={query}
            placeholder="e.g. Caps, F5, KEY_ESC"
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={onlyRemapped}
            onChange={(e) => setOnlyRemapped(e.target.checked)}
          />
          Remapped only
        </label>
        <span className="muted small" role="status">
          {shown.length} of {props.inputs.length} keys
        </span>
      </div>
      <ul className="input-list input-list-compact" aria-label="Keys">
        {shown.map((i) => (
          <InputRow key={i.code} input={i} {...props} />
        ))}
      </ul>
    </div>
  );
}

function InputRow({
  input,
  bindings,
  changed,
  disabled,
  onEdit,
  onReset,
}: Props & { input: RemapInput }) {
  const binding = bindings.find((b) => b.input === input.code);
  const summary = binding ? actionSummary(binding.action) : "Default";
  return (
    <li className={`input-row${binding ? " is-bound" : ""}`}>
      <span className="input-name">
        <span>{input.label}</span>
        <code className="muted small">{input.code}</code>
      </span>
      <span className="input-binding" title={summary}>
        {summary}
        {changed.has(input.code) && <span className="badge badge-pending">Unsaved</span>}
      </span>
      <span className="input-actions">
        <button
          type="button"
          className="btn btn-secondary btn-small"
          disabled={disabled}
          aria-label={`Edit ${input.label}`}
          onClick={() => onEdit(input)}
        >
          Edit
        </button>
        {binding && (
          <button
            type="button"
            className="btn btn-ghost btn-small"
            disabled={disabled}
            aria-label={`Reset ${input.label} to default`}
            onClick={() => onReset(input)}
          >
            Reset
          </button>
        )}
      </span>
    </li>
  );
}

/** Generic mouse silhouette (no vendor artwork). Decorative. */
function MouseOutline() {
  return (
    <svg
      className="mouse-outline"
      viewBox="0 0 120 190"
      width="96"
      height="152"
      aria-hidden="true"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.5"
      strokeLinejoin="round"
    >
      <path d="M60 6 C28 6 10 34 10 74 V128 C10 162 32 184 60 184 C88 184 110 162 110 128 V74 C110 34 92 6 60 6 Z" />
      <path d="M60 6 V70" />
      <path d="M10 74 H110" />
      <rect x="53" y="24" width="14" height="28" rx="7" />
      <path d="M10 92 L4 94 V122 L10 124" />
      <path d="M4 100 H10 M4 112 H10" strokeWidth="1.5" />
    </svg>
  );
}
