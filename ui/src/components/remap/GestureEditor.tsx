// SPDX-License-Identifier: GPL-3.0-or-later
import type { Gesture } from "../../bindings/Gesture";
import type { GestureAction } from "../../bindings/GestureAction";
import { comboLabel } from "../../lib/evdev";
import { DIRECTIONS, DIRECTION_LABELS, LIMITS, type Direction } from "../../lib/remap";
import { NumberSlider } from "../NumberSlider";
import { Segmented } from "../Segmented";
import { ComboEditor } from "./ComboEditor";

type Slot = Direction | "click";
type Kind = GestureAction["kind"];

const DIRECTION_KINDS: { value: Kind; label: string }[] = [
  { value: "keys", label: "Keys" },
  { value: "nothing", label: "Nothing" },
];
const CLICK_KINDS: { value: Kind; label: string }[] = [
  { value: "original", label: "Original click" },
  { value: "keys", label: "Keys" },
  { value: "nothing", label: "Nothing" },
];

function short(a: GestureAction): string {
  if (a.kind === "keys") return a.combo.length ? comboLabel(a.combo) : "—";
  return a.kind === "nothing" ? "nothing" : "click";
}

/** MX-Master-style gesture: hold the button, swipe in one of four directions. */
export function GestureEditor({
  gesture,
  buttonLabel,
  onChange,
}: {
  gesture: Gesture;
  buttonLabel: string;
  onChange: (g: Gesture) => void;
}) {
  const setSlot = (slot: Slot, action: GestureAction) => onChange({ ...gesture, [slot]: action });
  const setKind = (slot: Slot, kind: Kind) => {
    const current = gesture[slot];
    if (current.kind === kind) return;
    setSlot(slot, kind === "keys" ? { kind: "keys", combo: [] } : { kind });
  };

  return (
    <div className="gesture-editor">
      <div className="gesture-intro">
        <GestureDiagram gesture={gesture} />
        <div>
          <p className="small">
            Hold <strong>{buttonLabel}</strong> and move the mouse. The first direction to travel
            the threshold distance fires once; the pointer keeps moving as usual. Releasing without
            a swipe runs the click action, and pressing another button cancels the gesture.
          </p>
          <NumberSlider
            label="Threshold"
            value={gesture.threshold}
            min={LIMITS.thresholdMin}
            max={LIMITS.thresholdSliderMax}
            inputMax={LIMITS.thresholdMax}
            step={5}
            unit="counts"
            onChange={(threshold) => onChange({ ...gesture, threshold })}
          />
          <p className="muted small">
            Distance in mouse counts before a swipe fires (default 50). Lower is more sensitive;
            raise it if gestures fire by accident. Type a value up to {LIMITS.thresholdMax} for
            high-DPI mice.
          </p>
        </div>
      </div>
      {[...DIRECTIONS, "click" as const].map((slot) => {
        const action = gesture[slot];
        const title = slot === "click" ? "Click (no swipe)" : DIRECTION_LABELS[slot];
        return (
          <div key={slot} className="gesture-slot">
            <Segmented
              legend={title}
              options={slot === "click" ? CLICK_KINDS : DIRECTION_KINDS}
              value={action.kind}
              onChange={(k) => setKind(slot, k)}
            />
            {action.kind === "keys" && (
              <ComboEditor
                label={`${title} keys`}
                combo={action.combo}
                onChange={(combo) => setSlot(slot, { kind: "keys", combo })}
              />
            )}
          </div>
        );
      })}
    </div>
  );
}

/** Small cross showing what each direction sends. Decorative: the slots carry the info. */
function GestureDiagram({ gesture }: { gesture: Gesture }) {
  const t = (d: Direction) => short(gesture[d]);
  return (
    <svg
      className="gesture-diagram"
      viewBox="0 0 160 160"
      width="160"
      height="160"
      aria-hidden="true"
    >
      <circle cx="80" cy="80" r="10" fill="none" stroke="currentColor" strokeWidth="2" />
      <g stroke="currentColor" strokeWidth="2" fill="none" strokeLinecap="round">
        <path d="M80 66 V36 M72 44 L80 36 L88 44" />
        <path d="M80 94 V124 M72 116 L80 124 L88 116" />
        <path d="M66 80 H36 M44 72 L36 80 L44 88" />
        <path d="M94 80 H124 M116 72 L124 80 L116 88" />
      </g>
      <g fontSize="9" fill="currentColor" textAnchor="middle">
        <text x="80" y="26">
          {t("up")}
        </text>
        <text x="80" y="142">
          {t("down")}
        </text>
        <text x="30" y="100">
          {t("left")}
        </text>
        <text x="130" y="100">
          {t("right")}
        </text>
      </g>
    </svg>
  );
}
