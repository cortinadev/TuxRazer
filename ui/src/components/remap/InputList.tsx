// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, useState, type CSSProperties } from "react";
import type { Binding } from "../../bindings/Binding";
import type { RemapInput } from "../../bindings/RemapInput";
import {
  MOUSE_VIEWBOX,
  layoutCallouts,
  photoCalibrationFor,
  type CalloutLayout,
  type PhotoCalibration,
} from "../../lib/mouseLayout";
import { actionSummary } from "../../lib/remap";
import { useDeviceImage } from "../../store/deviceImages";
import { MouseShapes } from "../art/DeviceArt";

interface Props {
  deviceId: string;
  inputs: readonly RemapInput[];
  bindings: readonly Binding[];
  /** Inputs whose binding differs from the saved profile. */
  changed: ReadonlySet<string>;
  disabled?: boolean;
  onEdit: (input: RemapInput) => void;
  onReset: (input: RemapInput) => void;
}

/** Height of one callout row, in px (matches `--callout-row` in styles.css). */
const ROW = 88;
/** Width of the diagram's center column, in px (matches `--diagram-w`). */
const DIAGRAM_W = 240;

/** A product photo with its calibrated button positions. */
interface Photo {
  src: string;
  calibration: PhotoCalibration;
}

/**
 * Mouse buttons: callouts around the mouse, one per input the backend
 * reports. Inputs with a known spot get a leader line to it. The mouse is the
 * product photo when the user enabled images and that photo is calibrated
 * (`PHOTO_CALIBRATIONS`), otherwise the generic outline.
 */
export function MouseInputList(props: Props) {
  const { image } = useDeviceImage(props.deviceId);
  const calibration = image?.src ? photoCalibrationFor(image.url, props.inputs) : null;
  const photo = image?.src && calibration ? { src: image.src, calibration } : null;
  const layout = layoutCallouts(props.inputs, 3, photo?.calibration.spots);
  const [hovered, setHovered] = useState<string | null>(null);
  const bound = new Set(props.bindings.map((b) => b.input));
  const style = {
    "--half-rows": layout.rows * 2,
    "--callout-row": `${ROW}px`,
    "--diagram-w": `${DIAGRAM_W}px`,
  } as CSSProperties;
  return (
    <div className="mouse-diagram" style={style}>
      <MouseDiagramArt layout={layout} bound={bound} hovered={hovered} photo={photo} />
      <ul className="input-list callout-list" aria-label="Buttons">
        {layout.callouts.map((c) => {
          const count = c.side === "left" ? layout.left : layout.right;
          // Columns shorter than the tallest one are centered (in half rows).
          const start = 1 + (layout.rows - count) + 2 * c.slot;
          const cell = {
            "--col": c.side === "left" ? 1 : 3,
            "--row": `${start} / span 2`,
          } as CSSProperties;
          return (
            <InputRow
              key={c.input.code}
              input={c.input}
              {...props}
              className={`callout callout-${c.side}`}
              style={cell}
              onHover={(on) => setHovered(on ? c.input.code : null)}
            />
          );
        })}
      </ul>
    </div>
  );
}

/** The mouse plus leader lines from each anchored input to its callout. */
function MouseDiagramArt({
  layout,
  bound,
  hovered,
  photo,
}: {
  layout: CalloutLayout;
  bound: ReadonlySet<string>;
  hovered: string | null;
  photo: Photo | null;
}) {
  // The region drawn, in the art's own units (outline units or image px).
  const view = photo?.calibration.view ?? {
    x: 0,
    y: 0,
    width: MOUSE_VIEWBOX.width,
    height: MOUSE_VIEWBOX.height,
  };
  const height = layout.rows * ROW;
  const pad = 14;
  const scale = Math.min((height - 2 * pad) / view.height, (DIAGRAM_W - 2 * 34) / view.width);
  const w = view.width * scale;
  const ox = (DIAGRAM_W - w) / 2 - view.x * scale;
  const oy = (height - view.height * scale) / 2 - view.y * scale;
  // Leader knees sit just outside the drawn region.
  const left = ox + view.x * scale;
  const right = left + w;
  return (
    <svg
      className={`mouse-diagram-art device-art${photo ? " has-photo" : ""}`}
      viewBox={`0 0 ${DIAGRAM_W} ${height}`}
      width={DIAGRAM_W}
      height={height}
      fill="none"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <g transform={`translate(${ox} ${oy}) scale(${scale})`}>
        {photo ? (
          <image
            className="mouse-diagram-photo"
            href={photo.src}
            width={photo.calibration.width}
            height={photo.calibration.height}
          />
        ) : (
          <MouseShapes />
        )}
      </g>
      {layout.callouts.map((c) => {
        if (!c.anchor) return null;
        const count = c.side === "left" ? layout.left : layout.right;
        const rowY = ((layout.rows - count) / 2 + c.slot + 0.5) * ROW;
        const ax = ox + c.anchor.x * scale;
        const ay = oy + c.anchor.y * scale;
        const knee = c.side === "left" ? left - 8 : right + 8;
        const edge = c.side === "left" ? 0 : DIAGRAM_W;
        const cls = [
          "leader",
          bound.has(c.input.code) ? "is-bound" : "",
          hovered === c.input.code ? "is-hovered" : "",
        ].join(" ");
        return (
          <g key={c.input.code} className={cls}>
            <polyline points={`${ax},${ay} ${knee},${rowY} ${edge},${rowY}`} />
            <circle cx={ax} cy={ay} r="3" />
          </g>
        );
      })}
    </svg>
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
            className="switch"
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
  className,
  style,
  onHover,
}: Props & {
  input: RemapInput;
  className?: string;
  style?: CSSProperties;
  onHover?: (on: boolean) => void;
}) {
  const binding = bindings.find((b) => b.input === input.code);
  const summary = binding ? actionSummary(binding.action) : "Default";
  return (
    <li
      className={`input-row${binding ? " is-bound" : ""}${className ? ` ${className}` : ""}`}
      style={style}
      onMouseEnter={onHover && (() => onHover(true))}
      onMouseLeave={onHover && (() => onHover(false))}
      onFocus={onHover && (() => onHover(true))}
      onBlur={onHover && (() => onHover(false))}
    >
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
