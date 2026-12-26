// SPDX-License-Identifier: GPL-3.0-or-later
import { useId } from "react";
import type { MacroStep } from "../../bindings/MacroStep";
import { comboLabel } from "../../lib/evdev";
import { LIMITS, macroLengthWarning, macroTaskEstimate, stepError } from "../../lib/remap";
import { ComboEditor } from "./ComboEditor";

const KIND_LABELS: Record<MacroStep["kind"], string> = {
  keys: "Keys",
  waitMs: "Wait",
  text: "Type text",
};

function describe(step: MacroStep): string {
  switch (step.kind) {
    case "keys":
      return comboLabel(step.combo);
    case "waitMs":
      return `${step.ms} ms`;
    case "text":
      return step.text ? `“${step.text}”` : "(empty)";
  }
}

/** Ordered list of macro steps: keys, waits and typed text. */
export function MacroEditor({
  steps,
  onChange,
}: {
  steps: MacroStep[];
  onChange: (steps: MacroStep[]) => void;
}) {
  const id = useId();
  const full = steps.length >= LIMITS.macroMaxSteps;
  const tasks = macroTaskEstimate(steps);
  const lengthWarning = macroLengthWarning(steps);

  const update = (i: number, step: MacroStep) =>
    onChange(steps.map((s, j) => (j === i ? step : s)));
  const remove = (i: number) => onChange(steps.filter((_, j) => j !== i));
  const move = (i: number, by: -1 | 1) => {
    const j = i + by;
    const a = steps[i];
    const b = steps[j];
    if (!a || !b) return;
    const next = [...steps];
    next[i] = b;
    next[j] = a;
    onChange(next);
  };
  const add = (step: MacroStep) => onChange([...steps, step]);

  return (
    <div className="macro-editor">
      <p className="muted small" id={`${id}-hint`}>
        Steps run in order when the button is pressed. Up to {LIMITS.macroMaxSteps} steps; waits up
        to {LIMITS.waitMaxMs} ms; text up to {LIMITS.textMaxChars} characters, typed with your
        keyboard layout.
      </p>
      {steps.length === 0 ? (
        <p className="muted">No steps yet. Add one below.</p>
      ) : (
        <ol className="macro-steps" aria-label="Macro steps">
          {steps.map((step, i) => {
            const n = i + 1;
            const err = stepError(step);
            return (
              <li
                // Steps have no identity of their own; index + kind is enough for
                // a list reordered with buttons.
                key={`${i}-${step.kind}`}
                className="macro-step"
                aria-label={`Step ${n}: ${KIND_LABELS[step.kind]} ${describe(step)}`}
              >
                <div className="macro-step-head">
                  <span className="chip-index" aria-hidden="true">
                    {n}
                  </span>
                  <strong>{KIND_LABELS[step.kind]}</strong>
                  <span className="macro-step-actions">
                    <button
                      type="button"
                      className="btn btn-ghost btn-small"
                      aria-label={`Move step ${n} up`}
                      disabled={i === 0}
                      onClick={() => move(i, -1)}
                    >
                      ↑
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost btn-small"
                      aria-label={`Move step ${n} down`}
                      disabled={i === steps.length - 1}
                      onClick={() => move(i, 1)}
                    >
                      ↓
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost btn-small btn-danger-text"
                      aria-label={`Remove step ${n}`}
                      onClick={() => remove(i)}
                    >
                      Remove
                    </button>
                  </span>
                </div>
                {step.kind === "keys" && (
                  <ComboEditor
                    label={`Step ${n} keys`}
                    combo={step.combo}
                    onChange={(combo) => update(i, { kind: "keys", combo })}
                  />
                )}
                {step.kind === "waitMs" && (
                  <div className="field field-inline">
                    <label htmlFor={`${id}-${i}-ms`}>Step {n} wait (ms)</label>
                    <input
                      id={`${id}-${i}-ms`}
                      type="number"
                      min={1}
                      max={LIMITS.waitMaxMs}
                      step={1}
                      value={Number.isFinite(step.ms) ? step.ms : ""}
                      aria-invalid={err ? true : undefined}
                      onChange={(e) =>
                        update(i, { kind: "waitMs", ms: Math.round(e.target.valueAsNumber) })
                      }
                    />
                  </div>
                )}
                {step.kind === "text" && (
                  <div className="field">
                    <label htmlFor={`${id}-${i}-text`}>Step {n} text</label>
                    <input
                      id={`${id}-${i}-text`}
                      type="text"
                      value={step.text}
                      maxLength={LIMITS.textMaxChars}
                      aria-invalid={err ? true : undefined}
                      onChange={(e) => update(i, { kind: "text", text: e.target.value })}
                    />
                  </div>
                )}
                {err && step.kind !== "keys" && <p className="field-error">{err}</p>}
              </li>
            );
          })}
        </ol>
      )}
      {lengthWarning ? (
        <p className="macro-length-warning" role="alert">
          {lengthWarning}
        </p>
      ) : (
        tasks > LIMITS.macroMaxTasks * 0.75 && (
          <p className="muted small" role="status">
            About {tasks} of {LIMITS.macroMaxTasks} key presses and waits used.
          </p>
        )
      )}
      <div className="macro-add" role="group" aria-label="Add a step">
        <button
          type="button"
          className="btn btn-secondary btn-small"
          disabled={full}
          onClick={() => add({ kind: "keys", combo: [] })}
        >
          Add keys
        </button>
        <button
          type="button"
          className="btn btn-secondary btn-small"
          disabled={full}
          onClick={() => add({ kind: "waitMs", ms: 100 })}
        >
          Add wait
        </button>
        <button
          type="button"
          className="btn btn-secondary btn-small"
          disabled={full}
          onClick={() => add({ kind: "text", text: "" })}
        >
          Add text
        </button>
        {full && (
          <span className="muted small" role="status">
            Maximum of {LIMITS.macroMaxSteps} steps reached.
          </span>
        )}
      </div>
    </div>
  );
}
