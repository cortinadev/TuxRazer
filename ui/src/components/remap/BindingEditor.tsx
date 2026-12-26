// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, useState } from "react";
import type { Binding } from "../../bindings/Binding";
import type { Gesture } from "../../bindings/Gesture";
import type { MacroStep } from "../../bindings/MacroStep";
import type { RemapAction } from "../../bindings/RemapAction";
import type { RemapInput } from "../../bindings/RemapInput";
import type { RemapStatus } from "../../bindings/RemapStatus";
import {
  DPI_TIMING_NOTE,
  DRIVER_MODE_NOTE,
  actionError,
  defaultGesture,
  gestureUnavailableReason,
  wouldDisableBothClicks,
} from "../../lib/remap";
import { Dialog } from "../Dialog";
import { ComboEditor } from "./ComboEditor";
import { GestureEditor } from "./GestureEditor";
import { MacroEditor } from "./MacroEditor";

type Kind = "default" | RemapAction["kind"];

interface Props {
  input: RemapInput;
  /** Current binding of this input in the draft, if any. */
  action: RemapAction | null;
  /** All draft bindings (for the left/right protection). */
  bindings: readonly Binding[];
  status: RemapStatus | null;
  onSave: (action: RemapAction | null) => void;
  onClose: () => void;
}

/** Dialog that edits what one button or key does. Changes stay in the draft. */
export function BindingEditor({ input, action, bindings, status, onSave, onClose }: Props) {
  const id = useId();
  const [kind, setKind] = useState<Kind>(action?.kind ?? "default");
  const [combo, setCombo] = useState<string[]>(action?.kind === "keys" ? action.combo : []);
  const [steps, setSteps] = useState<MacroStep[]>(
    action?.kind === "macro" ? action.steps : [{ kind: "keys", combo: [] }],
  );
  const [gesture, setGesture] = useState<Gesture>(
    action?.kind === "gesture" ? action.gesture : defaultGesture(),
  );

  const gestureWhy = gestureUnavailableReason(input, status);
  const disableWhy = wouldDisableBothClicks(bindings, input.code)
    ? "The other main button is already disabled. At least one of left and right must keep working."
    : null;

  const built: RemapAction | null =
    kind === "default"
      ? null
      : kind === "keys"
        ? { kind: "keys", combo }
        : kind === "macro"
          ? { kind: "macro", steps }
          : kind === "disable"
            ? { kind: "disable" }
            : { kind: "gesture", gesture };
  const error =
    (built && actionError(built)) ??
    (kind === "disable" ? disableWhy : null) ??
    (kind === "gesture" && gestureWhy && !input.gestureCapable ? gestureWhy : null);

  const options: { value: Kind; label: string; hint: string; why: string | null }[] = [
    {
      value: "default",
      label: "Default",
      hint: `${input.label} does what it normally does.`,
      why: null,
    },
    {
      value: "keys",
      label: "Key or combination",
      hint: "Send another key, mouse button or shortcut.",
      why: null,
    },
    { value: "macro", label: "Macro", hint: "Send keys, waits and text in order.", why: null },
    { value: "disable", label: "Disabled", hint: "The input does nothing.", why: disableWhy },
    {
      value: "gesture",
      label: "Gesture",
      hint: "Hold and swipe in four directions, like an MX Master.",
      why: gestureWhy,
    },
  ];

  return (
    <Dialog
      title={`Remap ${input.label}`}
      className="modal-wide"
      onClose={onClose}
      footer={
        <>
          {error && (
            <p className="field-error modal-error" role="status">
              {error}
            </p>
          )}
          <button type="button" className="btn btn-ghost" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={error !== null}
            onClick={() => onSave(built)}
          >
            Done
          </button>
        </>
      }
    >
      <p className="muted small">
        <code>{input.code}</code> · Changes are kept as pending until you save and apply the
        profile.
      </p>
      {input.requiresDriverMode && (
        <div className="driver-mode-notes" role="note" aria-label="About the DPI button">
          <p className="small">{DPI_TIMING_NOTE}</p>
          <p className="small">{DRIVER_MODE_NOTE}</p>
        </div>
      )}
      <fieldset className="action-kinds">
        <legend>Action</legend>
        {options.map((o) => {
          // An existing gesture stays selectable so it can be inspected or changed.
          const unavailable = o.why !== null && kind !== o.value;
          return (
            <div key={o.value} className={`action-kind${unavailable ? " is-disabled" : ""}`}>
              <label>
                <input
                  type="radio"
                  name={`${id}-kind`}
                  value={o.value}
                  checked={kind === o.value}
                  disabled={unavailable}
                  aria-describedby={`${id}-${o.value}-hint`}
                  onChange={() => setKind(o.value)}
                />
                <strong>{o.label}</strong>
              </label>
              <span id={`${id}-${o.value}-hint`} className="muted small action-kind-hint">
                {o.hint}
                {o.why && <span className="action-kind-why"> {o.why}</span>}
              </span>
            </div>
          );
        })}
      </fieldset>
      {kind === "keys" && <ComboEditor label="Keys to send" combo={combo} onChange={setCombo} />}
      {kind === "macro" && <MacroEditor steps={steps} onChange={setSteps} />}
      {kind === "gesture" && (
        <GestureEditor gesture={gesture} buttonLabel={input.label} onChange={setGesture} />
      )}
    </Dialog>
  );
}
