// SPDX-License-Identifier: GPL-3.0-or-later
// Original line-art device illustrations, drawn for TuxRazer. They are generic
// device classes, deliberately not modeled on any vendor's product, artwork or
// logo (docs/research.md section 5.2). Decorative: always aria-hidden.
import type { ReactNode } from "react";
import type { DeviceKind } from "../../bindings/DeviceKind";
import type { LightingZone } from "../../bindings/LightingZone";
import { MOUSE_VIEWBOX } from "../../lib/mouseLayout";

/** Color per lighting zone, as reported by the device (CSS color strings). */
export type ZoneColors = Partial<Record<LightingZone, string>>;

interface ArtProps {
  zoneColors?: ZoneColors;
  className?: string;
  /** Extra SVG content drawn on top, in the art's own coordinates. */
  children?: ReactNode;
}

function Frame({
  viewBox,
  className,
  children,
}: {
  viewBox: string;
  className?: string;
  children: ReactNode;
}) {
  return (
    <svg
      className={`device-art ${className ?? ""}`}
      viewBox={viewBox}
      fill="none"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      {children}
    </svg>
  );
}

/**
 * A part is lit only when the device reports that zone. Callers fill in the
 * "All LEDs" (main) color for zones the device has (`zoneColorsOf`), so a part
 * the device lacks, such as a wheel LED, is never drawn lit.
 */
function lit(colors: ZoneColors | undefined, zone: LightingZone): string | undefined {
  return colors?.[zone];
}

/** The mouse outline's shapes, reused by the Buttons diagram. */
export function MouseShapes({ zoneColors }: { zoneColors?: ZoneColors }) {
  const wheel = lit(zoneColors, "scroll");
  const logo = lit(zoneColors, "logo");
  const under = zoneColors?.main;
  return (
    <g>
      <path
        className="art-body"
        d="M80 8 C42 8 22 44 20 98 L18 168 C17 220 44 252 80 252 C116 252 143 220 142 168 L140 98 C138 44 118 8 80 8 Z"
      />
      {under && (
        <path
          className="art-lit"
          style={{ stroke: under }}
          d="M25 200 C32 232 54 246 80 246 C106 246 128 232 135 200"
        />
      )}
      <path className="art-detail" d="M80 8 V27 M80 65 V100 M21 98 C46 107 114 107 139 98" />
      <rect
        className={wheel ? "art-lit" : "art-part"}
        style={wheel ? { stroke: wheel } : undefined}
        x="72"
        y="27"
        width="16"
        height="38"
        rx="8"
      />
      <path className="art-detail" d="M76 38 H84 M76 46 H84 M76 54 H84" />
      <rect className="art-part" x="75" y="74" width="10" height="13" rx="3.5" />
      <rect className="art-part" x="11" y="114" width="10" height="28" rx="5" />
      <rect className="art-part" x="11" y="145" width="10" height="28" rx="5" />
      <circle
        className={logo ? "art-lit" : "art-part"}
        style={logo ? { stroke: logo } : undefined}
        cx="80"
        cy="192"
        r="11"
      />
      <path className="art-detail" d="M46 222 C58 238 102 238 114 222" />
    </g>
  );
}

export function MouseArt({ zoneColors, className, children }: ArtProps) {
  return (
    <Frame
      viewBox={`0 0 ${MOUSE_VIEWBOX.width} ${MOUSE_VIEWBOX.height}`}
      className={`device-art-mouse ${className ?? ""}`}
    >
      <MouseShapes zoneColors={zoneColors} />
      {children}
    </Frame>
  );
}

/** Rows of key widths (in key units) for a compact tenkeyless layout. */
const KEY_ROWS: readonly (readonly number[])[] = [
  [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
  [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2],
  [1.5, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1.5],
  [1.75, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2.25],
  [2.25, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2.75],
  [1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25],
];
const NAV_ROWS: readonly (readonly (number | null)[])[] = [
  [1, 1, 1],
  [1, 1, 1],
  [1, 1, 1],
  [null, null, null],
  [null, 1, null],
  [1, 1, 1],
];

function Keys({
  rows,
  x0,
  y0,
  unit,
  color,
}: {
  rows: readonly (readonly (number | null)[])[];
  x0: number;
  y0: number;
  unit: number;
  color: string | undefined;
}) {
  const gap = 3;
  const keys: ReactNode[] = [];
  rows.forEach((row, r) => {
    let x = x0;
    row.forEach((w, k) => {
      const width = (w ?? 1) * unit;
      if (w !== null) {
        keys.push(
          <rect
            key={`${r}-${k}`}
            className={color ? "art-lit art-key" : "art-key"}
            style={color ? { stroke: color } : undefined}
            x={x + gap / 2}
            y={y0 + r * unit + (r > 0 ? 6 : 0) + gap / 2}
            width={width - gap}
            height={unit - gap}
            rx="2.5"
          />,
        );
      }
      x += width;
    });
  });
  return <>{keys}</>;
}

export function KeyboardArt({ zoneColors, className }: ArtProps) {
  const color = zoneColors?.backlight ?? zoneColors?.main;
  const unit = 18;
  return (
    <Frame viewBox="0 0 362 150" className={`device-art-keyboard ${className ?? ""}`}>
      <rect className="art-body" x="4" y="4" width="354" height="142" rx="10" />
      <Keys rows={KEY_ROWS} x0={14} y0={14} unit={unit} color={color} />
      <Keys rows={NAV_ROWS} x0={14 + 15 * unit + 10} y0={14} unit={unit} color={color} />
    </Frame>
  );
}

export function DockArt({ zoneColors, className }: ArtProps) {
  const ring = zoneColors?.main;
  return (
    <Frame viewBox="0 0 220 150" className={`device-art-dock ${className ?? ""}`}>
      <path className="art-detail" d="M110 112 V132 C110 140 116 144 126 144 H200" />
      <ellipse className="art-body" cx="110" cy="84" rx="86" ry="30" />
      <path className="art-body" d="M24 84 V70 M196 84 V70" />
      <ellipse
        className={ring ? "art-lit" : "art-part"}
        style={ring ? { stroke: ring } : undefined}
        cx="110"
        cy="70"
        rx="86"
        ry="30"
      />
      <ellipse className="art-detail" cx="110" cy="66" rx="58" ry="18" />
      <circle className="art-part" cx="98" cy="66" r="3" />
      <circle className="art-part" cx="122" cy="66" r="3" />
    </Frame>
  );
}

export function HeadsetArt({ zoneColors, className }: ArtProps) {
  const cups = zoneColors?.main ?? zoneColors?.logo;
  return (
    <Frame viewBox="0 0 200 200" className={`device-art-headset ${className ?? ""}`}>
      <path className="art-body" d="M34 118 V96 C34 52 64 22 100 22 C136 22 166 52 166 96 V118" />
      <path className="art-detail" d="M46 104 V96 C46 62 70 36 100 36 C130 36 154 62 154 96 V104" />
      {[40, 160].map((cx) => (
        <g key={cx}>
          <rect className="art-body" x={cx - 18} y="104" width="36" height="66" rx="16" />
          <rect
            className={cups ? "art-lit" : "art-part"}
            style={cups ? { stroke: cups } : undefined}
            x={cx - 9}
            y="118"
            width="18"
            height="38"
            rx="9"
          />
        </g>
      ))}
    </Frame>
  );
}

export function MatArt({ zoneColors, className }: ArtProps) {
  const edge = zoneColors?.main;
  return (
    <Frame viewBox="0 0 260 170" className={`device-art-mat ${className ?? ""}`}>
      <rect
        className={edge ? "art-lit" : "art-body"}
        style={edge ? { stroke: edge } : undefined}
        x="6"
        y="18"
        width="248"
        height="146"
        rx="12"
      />
      <rect className="art-detail" x="16" y="28" width="228" height="126" rx="8" />
      <path className="art-detail" d="M200 18 V8 C200 4 204 2 210 2 H250" />
    </Frame>
  );
}

export function KeypadArt({ zoneColors, className }: ArtProps) {
  const color = zoneColors?.backlight ?? zoneColors?.main;
  const unit = 20;
  return (
    <Frame viewBox="0 0 150 150" className={`device-art-keypad ${className ?? ""}`}>
      <path
        className="art-body"
        d="M6 14 C6 8 10 4 16 4 H118 C124 4 128 8 128 14 V96 L144 120 V140 C144 144 142 146 138 146 H16 C10 146 6 142 6 136 Z"
      />
      <Keys
        rows={[
          [1, 1, 1, 1, 1],
          [1, 1, 1, 1, 1],
          [1, 1, 1, 1, 1],
          [1.5, 1, 1, 1],
        ]}
        x0={14}
        y0={12}
        unit={unit}
        color={color}
      />
    </Frame>
  );
}

const BY_KIND: Partial<Record<DeviceKind, (p: ArtProps) => ReactNode>> = {
  mouse: MouseArt,
  keyboard: KeyboardArt,
  accessory: DockArt,
  headset: HeadsetArt,
  mousemat: MatArt,
  keypad: KeypadArt,
};

/** True when there is an illustration for the device class. */
export function hasDeviceArt(kind: DeviceKind): boolean {
  return kind in BY_KIND;
}

export function DeviceArt({ kind, ...p }: ArtProps & { kind: DeviceKind }) {
  const Art = BY_KIND[kind];
  return Art ? <Art {...p} /> : null;
}
