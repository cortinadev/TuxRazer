// SPDX-License-Identifier: GPL-3.0-or-later
//! Buttons diagram layout and photo calibrations (ui/src/lib/mouseLayout.ts),
//! the generated parts of the line-art, and the Lighting tab's photo tint.
//!
//! The tint recolours the photo in Rust: each calibrated light shape is
//! rasterised to a soft (blurred) mask and blended like the React SVG, a
//! "color" blend (zone hue and saturation, photo luminance) plus a 35 %
//! "screen" glow; a zone that is off is darkened instead.

use std::collections::HashMap;
use tuxrazer_core::LightingZone;
use tuxrazer_core::remap::{InputKind, RemapInput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// A point on the outline, in `MOUSE_VIEWBOX` units or image px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub x: f32,
    pub y: f32,
    pub side: Side,
}

const fn a(x: f32, y: f32, side: Side) -> Anchor {
    Anchor { x, y, side }
}

pub const MOUSE_VIEWBOX: (f32, f32) = (160.0, 260.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spot {
    Left,
    Right,
    Wheel,
    Dpi,
    Forward,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spots {
    pub left: Option<Anchor>,
    pub right: Option<Anchor>,
    pub wheel: Option<Anchor>,
    pub dpi: Option<Anchor>,
    pub forward: Option<Anchor>,
    pub back: Option<Anchor>,
}

impl Spots {
    pub fn get(&self, s: Spot) -> Option<Anchor> {
        match s {
            Spot::Left => self.left,
            Spot::Right => self.right,
            Spot::Wheel => self.wheel,
            Spot::Dpi => self.dpi,
            Spot::Forward => self.forward,
            Spot::Back => self.back,
        }
    }
}

/// Spots on the generic outline drawn by the line-art.
pub const MOUSE_SPOTS: Spots = Spots {
    left: Some(a(44.0, 40.0, Side::Left)),
    right: Some(a(116.0, 40.0, Side::Right)),
    wheel: Some(a(88.0, 50.0, Side::Right)),
    dpi: Some(a(80.0, 80.0, Side::Right)),
    forward: Some(a(16.0, 128.0, Side::Left)),
    back: Some(a(16.0, 158.0, Side::Left)),
};

/// Which spot an input belongs to.
pub fn spot_for(input: &RemapInput) -> Option<Spot> {
    let known = match input.code.as_str() {
        "BTN_LEFT" => Some(Spot::Left),
        "BTN_RIGHT" => Some(Spot::Right),
        "BTN_MIDDLE" => Some(Spot::Wheel),
        "BTN_EXTRA" | "BTN_FORWARD" => Some(Spot::Forward),
        "BTN_SIDE" | "BTN_BACK" => Some(Spot::Back),
        _ => None,
    };
    if known.is_some() {
        return known;
    }
    let dpi_word = input
        .label
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|w| w.eq_ignore_ascii_case("dpi"));
    if input.requires_driver_mode || input.code.to_ascii_lowercase().contains("dpi") || dpi_word {
        return Some(Spot::Dpi);
    }
    None
}

pub fn anchor_for(input: &RemapInput, spots: &Spots) -> Option<Anchor> {
    spot_for(input).and_then(|s| spots.get(s))
}

/// Inputs drawn around the mouse: mouse buttons and the DPI button.
pub fn is_mouse_diagram_input(input: &RemapInput) -> bool {
    input.kind == InputKind::MouseButton || spot_for(input) == Some(Spot::Dpi)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Where a light glows on a photo: an SVG path in image px, stroked with
/// `stroke` as width, or filled when `stroke` is `None`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhotoLight {
    pub d: &'static str,
    pub stroke: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhotoCalibration {
    pub width: f32,
    pub height: f32,
    pub view: Rect,
    pub spots: Spots,
    pub lights: &'static [(LightingZone, PhotoLight)],
}

impl PhotoCalibration {
    pub fn light(&self, zone: LightingZone) -> Option<PhotoLight> {
        self.lights
            .iter()
            .find(|(z, _)| *z == zone)
            .map(|(_, l)| *l)
    }
}

/// Calibrated product photos, keyed by the exact URL the backend reports.
pub fn photo_calibration_of(url: &str) -> Option<PhotoCalibration> {
    let r = |x, y, width, height| Rect {
        x,
        y,
        width,
        height,
    };
    match url {
        // Razer Cobra HyperSpeed: 600×600 top-down view.
        "https://dl.razerzone.com/src2/15141/15141-1-en-v1.png" => Some(PhotoCalibration {
            width: 600.0,
            height: 600.0,
            view: r(166.0, 85.0, 260.0, 480.0),
            spots: Spots {
                left: Some(a(232.0, 165.0, Side::Left)),
                right: Some(a(362.0, 165.0, Side::Right)),
                wheel: Some(a(296.0, 180.0, Side::Right)),
                dpi: Some(a(296.0, 254.0, Side::Right)),
                forward: Some(a(193.0, 256.0, Side::Left)),
                back: Some(a(197.0, 320.0, Side::Left)),
            },
            lights: &[
                (
                    LightingZone::Main,
                    PhotoLight {
                        d: "M 196 432 C 196 502 232 532 298 532 C 364 532 400 502 400 432",
                        stroke: Some(18.0),
                    },
                ),
                (
                    LightingZone::Logo,
                    PhotoLight {
                        d: "M 266 446 a 32 18 0 1 0 64 0 a 32 18 0 1 0 -64 0 Z",
                        stroke: None,
                    },
                ),
            ],
        }),
        // Razer Mouse Dock Pro: lighting only.
        "https://dl.razerzone.com/src2/6229/6229-1-en-v2.png" => Some(PhotoCalibration {
            width: 600.0,
            height: 600.0,
            view: r(30.0, 20.0, 540.0, 560.0),
            spots: Spots::default(),
            lights: &[(
                LightingZone::Main,
                PhotoLight {
                    d: "M 48 300 A 120 120 0 0 1 288 300 L 288 432 A 120 120 0 0 1 48 432 Z",
                    stroke: Some(16.0),
                },
            )],
        }),
        // Razer Huntsman V2 Tenkeyless: lighting only.
        "https://dl.razerzone.com/src/5638/5638-1-en-v1.png" => Some(PhotoCalibration {
            width: 600.0,
            height: 601.0,
            view: r(40.0, 80.0, 520.0, 395.0),
            spots: Spots::default(),
            lights: &[(
                LightingZone::Main,
                PhotoLight {
                    d: "M 52 152 H 546 V 336 H 52 Z",
                    stroke: None,
                },
            )],
        }),
        // TuxRazer's own placeholder (mock backend).
        "mock://tuxrazer/mouse-placeholder.png" => Some(PhotoCalibration {
            width: 600.0,
            height: 600.0,
            view: r(170.0, 90.0, 260.0, 450.0),
            spots: Spots {
                left: Some(a(245.0, 170.0, Side::Left)),
                right: Some(a(355.0, 170.0, Side::Right)),
                wheel: Some(a(300.0, 176.0, Side::Right)),
                dpi: Some(a(300.0, 251.0, Side::Right)),
                forward: Some(a(193.0, 268.0, Side::Left)),
                back: Some(a(193.0, 332.0, Side::Left)),
            },
            lights: &[(
                LightingZone::Logo,
                PhotoLight {
                    d: "M 282 425 a 18 18 0 1 0 36 0 a 18 18 0 1 0 -36 0 Z",
                    stroke: None,
                },
            )],
        }),
        _ => None,
    }
}

/// The calibration if it covers every input that has a spot.
pub fn photo_calibration_for(url: &str, inputs: &[RemapInput]) -> Option<PhotoCalibration> {
    let cal = photo_calibration_of(url)?;
    inputs
        .iter()
        .all(|i| spot_for(i).is_none_or(|s| cal.spots.get(s).is_some()))
        .then_some(cal)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Callout {
    /// Index into the inputs (their original order).
    pub index: usize,
    pub side: Side,
    pub anchor: Option<Anchor>,
    /// Position within its side's column, top to bottom.
    pub slot: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalloutLayout {
    pub callouts: Vec<Callout>,
    pub left: usize,
    pub right: usize,
    pub rows: usize,
}

/// Anchored inputs go on their side ordered by the anchor; the rest fill
/// the shorter column.
pub fn layout_callouts(inputs: &[RemapInput], min_rows: usize, spots: &Spots) -> CalloutLayout {
    let placed: Vec<Option<Anchor>> = inputs.iter().map(|i| anchor_for(i, spots)).collect();
    let mut left: Vec<usize> = Vec::new();
    let mut right: Vec<usize> = Vec::new();
    for (i, p) in placed.iter().enumerate() {
        match p.map(|a| a.side) {
            Some(Side::Left) => left.push(i),
            Some(Side::Right) => right.push(i),
            None => {}
        }
    }
    let y = |i: &usize| placed[*i].map_or(0.0, |a| a.y);
    left.sort_by(|a, b| y(a).total_cmp(&y(b)));
    right.sort_by(|a, b| y(a).total_cmp(&y(b)));
    for (i, p) in placed.iter().enumerate() {
        if p.is_none() {
            if left.len() < right.len() {
                left.push(i);
            } else {
                right.push(i);
            }
        }
    }
    let mut slot_of: HashMap<usize, (Side, usize)> = HashMap::new();
    for (slot, i) in left.iter().enumerate() {
        slot_of.insert(*i, (Side::Left, slot));
    }
    for (slot, i) in right.iter().enumerate() {
        slot_of.insert(*i, (Side::Right, slot));
    }
    let callouts = placed
        .iter()
        .enumerate()
        .map(|(index, anchor)| {
            let (side, slot) = slot_of.get(&index).copied().unwrap_or((Side::Right, 0));
            Callout {
                index,
                side,
                anchor: *anchor,
                slot,
            }
        })
        .collect();
    CalloutLayout {
        callouts,
        left: left.len(),
        right: right.len(),
        rows: min_rows.max(left.len()).max(right.len()),
    }
}

/// Height of one callout row and width of the diagram column, in px.
pub const ROW: f32 = 88.0;
pub const DIAGRAM_W: f32 = 240.0;

/// Where the art and the leader lines go inside the diagram column.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramGeometry {
    pub height: f32,
    /// The drawn region (view) placed in diagram px.
    pub art: Rect,
    /// Per callout (same order): leader polyline in diagram px, if anchored.
    pub leaders: Vec<Option<[(f32, f32); 3]>>,
    /// Per callout: vertical centre of its row.
    pub row_y: Vec<f32>,
}

pub fn diagram_geometry(layout: &CalloutLayout, view: Rect) -> DiagramGeometry {
    let height = layout.rows as f32 * ROW;
    let pad = 14.0;
    let scale = ((height - 2.0 * pad) / view.height).min((DIAGRAM_W - 2.0 * 34.0) / view.width);
    let w = view.width * scale;
    let ox = (DIAGRAM_W - w) / 2.0 - view.x * scale;
    let oy = (height - view.height * scale) / 2.0 - view.y * scale;
    let left = ox + view.x * scale;
    let right = left + w;
    let mut leaders = Vec::new();
    let mut row_y = Vec::new();
    for c in &layout.callouts {
        let count = if c.side == Side::Left {
            layout.left
        } else {
            layout.right
        };
        let ry = ((layout.rows as f32 - count as f32) / 2.0 + c.slot as f32 + 0.5) * ROW;
        row_y.push(ry);
        leaders.push(c.anchor.map(|an| {
            let ax = ox + an.x * scale;
            let ay = oy + an.y * scale;
            let (knee, edge) = match c.side {
                Side::Left => (left - 8.0, 0.0),
                Side::Right => (right + 8.0, DIAGRAM_W),
            };
            [(ax, ay), (knee, ry), (edge, ry)]
        }));
    }
    DiagramGeometry {
        height,
        art: Rect {
            x: left,
            y: oy + view.y * scale,
            width: w,
            height: view.height * scale,
        },
        leaders,
        row_y,
    }
}

// ----------------------------------------------------------- line-art keys

const KEY_ROWS: [&[f32]; 6] = [
    &[1.0; 13],
    &[1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 2.],
    &[1.5, 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1.5],
    &[1.75, 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 2.25],
    &[2.25, 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 2.75],
    &[1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25],
];
const NAV_ROWS: [&[Option<f32>]; 6] = [
    &[Some(1.), Some(1.), Some(1.)],
    &[Some(1.), Some(1.), Some(1.)],
    &[Some(1.), Some(1.), Some(1.)],
    &[None, None, None],
    &[None, Some(1.), None],
    &[Some(1.), Some(1.), Some(1.)],
];
const PAD_ROWS: [&[f32]; 4] = [&[1.0; 5], &[1.0; 5], &[1.0; 5], &[1.5, 1., 1., 1.]];

fn rounded_rect(out: &mut String, x: f32, y: f32, w: f32, h: f32, r: f32) {
    use std::fmt::Write;
    let _ = write!(
        out,
        "M {} {} H {} A {r} {r} 0 0 1 {} {} V {} A {r} {r} 0 0 1 {} {} H {} A {r} {r} 0 0 1 {} {} V {} A {r} {r} 0 0 1 {} {} Z ",
        x + r,
        y,
        x + w - r,
        x + w,
        y + r,
        y + h - r,
        x + w - r,
        y + h,
        x + r,
        x,
        y + h - r,
        y + r,
        x + r,
        y
    );
}

fn keys_path(out: &mut String, rows: &[&[Option<f32>]], x0: f32, y0: f32, unit: f32) {
    let gap = 3.0;
    for (r, row) in rows.iter().enumerate() {
        let mut x = x0;
        for w in row.iter() {
            let width = w.unwrap_or(1.0) * unit;
            if w.is_some() {
                let y = y0 + r as f32 * unit + if r > 0 { 6.0 } else { 0.0 } + gap / 2.0;
                rounded_rect(out, x + gap / 2.0, y, width - gap, unit - gap, 2.5);
            }
            x += width;
        }
    }
}

fn opt_rows(rows: &[&[f32]]) -> Vec<Vec<Option<f32>>> {
    rows.iter()
        .map(|r| r.iter().map(|w| Some(*w)).collect())
        .collect()
}

/// Key outlines of the tenkeyless line-art (viewBox 0 0 362 150).
pub fn keyboard_keys_path() -> String {
    let unit = 18.0;
    let mut s = String::new();
    let main = opt_rows(&KEY_ROWS);
    let main: Vec<&[Option<f32>]> = main.iter().map(Vec::as_slice).collect();
    keys_path(&mut s, &main, 14.0, 14.0, unit);
    keys_path(&mut s, &NAV_ROWS, 14.0 + 15.0 * unit + 10.0, 14.0, unit);
    s
}

/// Key outlines of the keypad line-art (viewBox 0 0 150 150).
pub fn keypad_keys_path() -> String {
    let mut s = String::new();
    let rows = opt_rows(&PAD_ROWS);
    let rows: Vec<&[Option<f32>]> = rows.iter().map(Vec::as_slice).collect();
    keys_path(&mut s, &rows, 14.0, 12.0, 20.0);
    s
}

// --------------------------------------------------------- path flattening

/// Flattens an SVG path (M L H V C A Z, absolute or relative) to polylines.
/// Returns `(points, closed)` per subpath.
pub fn flatten_path(d: &str) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut toks: Vec<Tok> = Vec::new();
    let mut num = String::new();
    let flush = |num: &mut String, toks: &mut Vec<Tok>| {
        if !num.is_empty() {
            if let Ok(v) = num.parse() {
                toks.push(Tok::Num(v));
            }
            num.clear();
        }
    };
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() && ch != 'e' && ch != 'E' {
            flush(&mut num, &mut toks);
            toks.push(Tok::Cmd(ch));
        } else if ch == ',' || ch.is_whitespace() {
            flush(&mut num, &mut toks);
        } else if ch == '-' && !num.is_empty() && !num.ends_with(['e', 'E']) {
            flush(&mut num, &mut toks);
            num.push(ch);
        } else {
            num.push(ch);
        }
    }
    flush(&mut num, &mut toks);

    let mut out: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let mut i = 0;
    let mut cmd = 'M';
    let n = |toks: &[Tok], i: &mut usize| -> Option<f32> {
        match toks.get(*i) {
            Some(Tok::Num(v)) => {
                *i += 1;
                Some(*v)
            }
            _ => None,
        }
    };
    while i < toks.len() {
        if let Tok::Cmd(c) = toks[i] {
            cmd = c;
            i += 1;
            if c == 'Z' || c == 'z' {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), true));
                }
                x = sx;
                y = sy;
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            'M' => {
                let (Some(px), Some(py)) = (n(&toks, &mut i), n(&toks, &mut i)) else {
                    break;
                };
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), false));
                }
                x = bx + px;
                y = by + py;
                sx = x;
                sy = y;
                cur.push((x, y));
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                let (Some(px), Some(py)) = (n(&toks, &mut i), n(&toks, &mut i)) else {
                    break;
                };
                x = bx + px;
                y = by + py;
                cur.push((x, y));
            }
            'H' => {
                let Some(px) = n(&toks, &mut i) else { break };
                x = bx + px;
                cur.push((x, y));
            }
            'V' => {
                let Some(py) = n(&toks, &mut i) else { break };
                y = by + py;
                cur.push((x, y));
            }
            'C' => {
                let v: Vec<f32> = (0..6).filter_map(|_| n(&toks, &mut i)).collect();
                if v.len() < 6 {
                    break;
                }
                let p0 = (x, y);
                let p1 = (bx + v[0], by + v[1]);
                let p2 = (bx + v[2], by + v[3]);
                let p3 = (bx + v[4], by + v[5]);
                for k in 1..=24 {
                    let t = k as f32 / 24.0;
                    let u = 1.0 - t;
                    let px = u * u * u * p0.0
                        + 3.0 * u * u * t * p1.0
                        + 3.0 * u * t * t * p2.0
                        + t * t * t * p3.0;
                    let py = u * u * u * p0.1
                        + 3.0 * u * u * t * p1.1
                        + 3.0 * u * t * t * p2.1
                        + t * t * t * p3.1;
                    cur.push((px, py));
                }
                x = p3.0;
                y = p3.1;
            }
            'A' => {
                let v: Vec<f32> = (0..7).filter_map(|_| n(&toks, &mut i)).collect();
                if v.len() < 7 {
                    break;
                }
                let end = (bx + v[5], by + v[6]);
                arc_points(
                    &mut cur,
                    (x, y),
                    end,
                    v[0],
                    v[1],
                    v[2],
                    v[3] != 0.0,
                    v[4] != 0.0,
                );
                x = end.0;
                y = end.1;
            }
            _ => {
                i += 1;
            }
        }
    }
    if !cur.is_empty() {
        out.push((cur, false));
    }
    out
}

enum Tok {
    Cmd(char),
    Num(f32),
}

/// SVG endpoint arc to points (spec F.6.5).
#[allow(clippy::too_many_arguments)]
fn arc_points(
    out: &mut Vec<(f32, f32)>,
    p0: (f32, f32),
    p1: (f32, f32),
    rx: f32,
    ry: f32,
    rot_deg: f32,
    large: bool,
    sweep: bool,
) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || p0 == p1 {
        out.push(p1);
        return;
    }
    let phi = rot_deg.to_radians();
    let (cp, sp) = (phi.cos(), phi.sin());
    let dx = (p0.0 - p1.0) / 2.0;
    let dy = (p0.1 - p1.1) / 2.0;
    let x1 = cp * dx + sp * dy;
    let y1 = -sp * dx + cp * dy;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = (num / den).max(0.0).sqrt();
    if large == sweep {
        co = -co;
    }
    let cx1 = co * rx * y1 / ry;
    let cy1 = -co * ry * x1 / rx;
    let cx = cp * cx1 - sp * cy1 + (p0.0 + p1.0) / 2.0;
    let cy = sp * cx1 + cp * cy1 + (p0.1 + p1.1) / 2.0;
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let t1 = ang(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dt = ang(
        (x1 - cx1) / rx,
        (y1 - cy1) / ry,
        (-x1 - cx1) / rx,
        (-y1 - cy1) / ry,
    );
    if !sweep && dt > 0.0 {
        dt -= std::f32::consts::TAU;
    } else if sweep && dt < 0.0 {
        dt += std::f32::consts::TAU;
    }
    let steps = ((dt.abs() / std::f32::consts::TAU) * 64.0).ceil().max(4.0) as usize;
    for k in 1..=steps {
        let t = t1 + dt * k as f32 / steps as f32;
        let (ct, st) = (t.cos(), t.sin());
        out.push((
            cx + rx * cp * ct - ry * sp * st,
            cy + rx * sp * ct + ry * cp * st,
        ));
    }
}

// ------------------------------------------------------------------- tint

/// How one calibrated zone is painted on the photo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZonePaint {
    Lit([u8; 3]),
    Off,
}

fn dist_to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let (wx, wy) = (p.0 - a.0, p.1 - a.1);
    let l2 = vx * vx + vy * vy;
    let t = if l2 == 0.0 {
        0.0
    } else {
        ((wx * vx + wy * vy) / l2).clamp(0.0, 1.0)
    };
    let (dx, dy) = (wx - t * vx, wy - t * vy);
    (dx * dx + dy * dy).sqrt()
}

fn inside(p: (f32, f32), poly: &[(f32, f32)]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            c = !c;
        }
    }
    c
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A soft mask for one light, in image px of size `w`×`h`: the shape
/// blurred by about `blur` px (the SVG's Gaussian blur of 5).
pub struct Mask {
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    pub alpha: Vec<f32>,
}

pub fn light_mask(light: &PhotoLight, scale: f32, img_w: usize, img_h: usize) -> Option<Mask> {
    let blur = 5.0 * scale;
    let paths: Vec<(Vec<(f32, f32)>, bool)> = flatten_path(light.d)
        .into_iter()
        .map(|(pts, closed)| {
            (
                pts.into_iter()
                    .map(|(x, y)| (x * scale, y * scale))
                    .collect(),
                closed,
            )
        })
        .collect();
    let half = light.stroke.map(|s| s * scale / 2.0);
    let reach = half.unwrap_or(0.0) + 2.5 * blur;
    let (mut minx, mut miny, mut maxx, mut maxy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (pts, _) in &paths {
        for &(x, y) in pts {
            minx = minx.min(x);
            miny = miny.min(y);
            maxx = maxx.max(x);
            maxy = maxy.max(y);
        }
    }
    if minx > maxx {
        return None;
    }
    let x0 = (minx - reach).floor().max(0.0) as usize;
    let y0 = (miny - reach).floor().max(0.0) as usize;
    let x1 = ((maxx + reach).ceil() as usize).min(img_w);
    let y1 = ((maxy + reach).ceil() as usize).min(img_h);
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let mut alpha = vec![0.0f32; w * h];
    for yy in 0..h {
        for xx in 0..w {
            let p = ((x0 + xx) as f32 + 0.5, (y0 + yy) as f32 + 0.5);
            let mut d = f32::MAX;
            let mut ins = false;
            for (pts, closed) in &paths {
                for s in pts.windows(2) {
                    d = d.min(dist_to_segment(p, s[0], s[1]));
                }
                if *closed && pts.len() > 1 {
                    d = d.min(dist_to_segment(p, pts[pts.len() - 1], pts[0]));
                }
                if half.is_none() && inside(p, pts) {
                    ins = true;
                }
            }
            // Signed distance to the painted area (negative inside).
            let sd = match half {
                Some(hw) => d - hw,
                None if ins => -d,
                None => d,
            };
            alpha[yy * w + xx] = 1.0 - smoothstep(-1.2 * blur, 1.6 * blur, sd);
        }
    }
    Some(Mask {
        x0,
        y0,
        w,
        h,
        alpha,
    })
}

fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// The CSS "color" blend: the source's hue and saturation with the
/// backdrop's luminance.
fn color_blend(backdrop: [f32; 3], source: [f32; 3]) -> [f32; 3] {
    let d = lum(backdrop) - lum(source);
    let c = [source[0] + d, source[1] + d, source[2] + d];
    let l = lum(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    let mut out = c;
    if n < 0.0 {
        for v in &mut out {
            *v = l + (*v - l) * l / (l - n);
        }
    }
    if x > 1.0 {
        for v in &mut out {
            *v = l + (*v - l) * (1.0 - l) / (x - l);
        }
    }
    out
}

/// Paints `src` (colour `cs`, coverage `alpha`) over pixel `px` with blend
/// function `b`, inside an isolated group (W3C compositing formula).
fn composite(
    px: &mut [u8; 4],
    cs: [f32; 3],
    alpha: f32,
    b: impl Fn([f32; 3], [f32; 3]) -> [f32; 3],
) {
    if alpha <= 0.0 {
        return;
    }
    let ab = f32::from(px[3]) / 255.0;
    let cb = [
        f32::from(px[0]) / 255.0,
        f32::from(px[1]) / 255.0,
        f32::from(px[2]) / 255.0,
    ];
    let mixed = b(cb, cs);
    let ao = alpha + ab * (1.0 - alpha);
    if ao <= 0.0 {
        return;
    }
    for k in 0..3 {
        let src = (1.0 - ab) * cs[k] + ab * mixed[k];
        let co = (alpha * src + (1.0 - alpha) * ab * cb[k]) / ao;
        px[k] = (co * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    px[3] = (ao * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// Tints an RGBA8 photo in place. `zones` are painted in order (main first,
/// so a zone drawn after it wins where they overlap).
pub fn tint_photo(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    cal: &PhotoCalibration,
    zones: &[(LightingZone, ZonePaint)],
) {
    if rgba.len() < width * height * 4 || cal.width <= 0.0 {
        return;
    }
    let scale = width as f32 / cal.width;
    for (zone, paint) in zones {
        let Some(light) = cal.light(*zone) else {
            continue;
        };
        let Some(mask) = light_mask(&light, scale, width, height) else {
            continue;
        };
        for yy in 0..mask.h {
            for xx in 0..mask.w {
                let a = mask.alpha[yy * mask.w + xx];
                if a <= 0.002 {
                    continue;
                }
                let i = ((mask.y0 + yy) * width + mask.x0 + xx) * 4;
                let mut px = [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]];
                match paint {
                    ZonePaint::Off => {
                        let dark = [12.0 / 255.0, 14.0 / 255.0, 15.0 / 255.0];
                        composite(&mut px, dark, 0.85 * a, |_, s| s);
                    }
                    ZonePaint::Lit(c) => {
                        let cs = [
                            f32::from(c[0]) / 255.0,
                            f32::from(c[1]) / 255.0,
                            f32::from(c[2]) / 255.0,
                        ];
                        composite(&mut px, cs, a, color_blend);
                        composite(&mut px, cs, 0.35 * a, |b, s| {
                            [
                                1.0 - (1.0 - b[0]) * (1.0 - s[0]),
                                1.0 - (1.0 - b[1]) * (1.0 - s[1]),
                                1.0 - (1.0 - b[2]) * (1.0 - s[2]),
                            ]
                        });
                    }
                }
                rgba[i..i + 4].copy_from_slice(&px);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COBRA_URL: &str = "https://dl.razerzone.com/src2/15141/15141-1-en-v1.png";

    fn input(code: &str) -> RemapInput {
        RemapInput {
            code: code.into(),
            kind: InputKind::MouseButton,
            label: code.into(),
            gesture_capable: true,
            requires_driver_mode: false,
        }
    }

    fn dpi(code: &str, label: &str) -> RemapInput {
        RemapInput {
            code: code.into(),
            kind: InputKind::Key,
            label: label.into(),
            gesture_capable: code == "KEY_F24",
            requires_driver_mode: true,
        }
    }

    fn cobra() -> Vec<RemapInput> {
        [
            "BTN_LEFT",
            "BTN_RIGHT",
            "BTN_MIDDLE",
            "BTN_SIDE",
            "BTN_EXTRA",
        ]
        .into_iter()
        .map(input)
        .collect()
    }

    fn column(inputs: &[RemapInput], side: Side) -> Vec<String> {
        let mut c: Vec<_> = layout_callouts(inputs, 3, &MOUSE_SPOTS)
            .callouts
            .into_iter()
            .filter(|c| c.side == side)
            .collect();
        c.sort_by_key(|c| c.slot);
        c.into_iter()
            .map(|c| inputs[c.index].code.clone())
            .collect()
    }

    #[test]
    fn places_the_cobra_buttons_top_to_bottom() {
        let i = cobra();
        assert_eq!(
            column(&i, Side::Left),
            ["BTN_LEFT", "BTN_EXTRA", "BTN_SIDE"]
        );
        assert_eq!(column(&i, Side::Right), ["BTN_RIGHT", "BTN_MIDDLE"]);
        let l = layout_callouts(&i, 3, &MOUSE_SPOTS);
        assert_eq!(l.rows, 3);
        assert!(l.callouts.iter().all(|c| c.anchor.is_some()));
        // Original order kept.
        assert_eq!(
            l.callouts.iter().map(|c| c.index).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4]
        );
    }

    #[test]
    fn dpi_inputs_get_the_dpi_spot() {
        assert!(anchor_for(&input("BTN_DPI"), &MOUSE_SPOTS).is_some());
        let mut i = cobra();
        i.push(input("DPI_CLICK"));
        i.push(input("DPI_HOLD"));
        let l = layout_callouts(&i, 3, &MOUSE_SPOTS);
        let d: Vec<_> = l.callouts.iter().filter(|c| c.index >= 5).collect();
        assert!(
            d.iter()
                .all(|c| c.side == Side::Right && c.anchor.is_some())
        );
        assert_eq!(l.rows, 4);

        let mut i = cobra();
        i.push(dpi("KEY_F23", "DPI button (click)"));
        i.push(dpi("KEY_F24", "DPI button (hold)"));
        assert_eq!(
            column(&i, Side::Right),
            ["BTN_RIGHT", "BTN_MIDDLE", "KEY_F23", "KEY_F24"]
        );
        assert!(i.iter().all(is_mouse_diagram_input));
        let plain = RemapInput {
            label: "F23".into(),
            requires_driver_mode: false,
            ..dpi("KEY_F23", "F23")
        };
        assert!(!is_mouse_diagram_input(&plain));
    }

    #[test]
    fn unknown_inputs_fill_the_shorter_column_without_leader() {
        let mut i = cobra();
        i.push(input("BTN_TASK"));
        let l = layout_callouts(&i, 3, &MOUSE_SPOTS);
        let t = &l.callouts[5];
        assert_eq!((t.side, t.anchor, t.slot), (Side::Right, None, 2));
        assert_eq!((l.left, l.right), (3, 3));
        let g = diagram_geometry(
            &l,
            Rect {
                x: 0.0,
                y: 0.0,
                width: MOUSE_VIEWBOX.0,
                height: MOUSE_VIEWBOX.1,
            },
        );
        assert!(g.leaders[5].is_none() && g.leaders[0].is_some());
        assert_eq!(g.height, 3.0 * ROW);
        // Leaders end on the diagram edges, at the row centre.
        let left = g.leaders[0].unwrap();
        assert_eq!(left[2], (0.0, g.row_y[0]));
        let right = g.leaders[1].unwrap();
        assert_eq!(right[2].0, DIAGRAM_W);
    }

    #[test]
    fn calibration_covers_the_cobra_docked_or_not() {
        let mut docked = cobra();
        docked.push(dpi("KEY_F23", "DPI button (click)"));
        docked.push(dpi("KEY_F24", "DPI button (hold)"));
        for inputs in [cobra(), docked.clone()] {
            let cal = photo_calibration_for(COBRA_URL, &inputs).unwrap();
            let l = layout_callouts(&inputs, 3, &cal.spots);
            assert!(l.callouts.iter().all(|c| c.anchor.is_some()));
            let art = layout_callouts(&inputs, 3, &MOUSE_SPOTS);
            let pos = |l: &CalloutLayout| {
                l.callouts
                    .iter()
                    .map(|c| (c.side, c.slot))
                    .collect::<Vec<_>>()
            };
            assert_eq!(pos(&l), pos(&art));
            for c in &l.callouts {
                let an = c.anchor.unwrap();
                assert!(an.x >= cal.view.x && an.x <= cal.view.x + cal.view.width);
                assert!(an.y >= cal.view.y && an.y <= cal.view.y + cal.view.height);
            }
        }
        let cal = photo_calibration_of(COBRA_URL).unwrap();
        let s = cal.spots;
        assert!(s.dpi.unwrap().y > s.wheel.unwrap().y);
        assert!(s.forward.unwrap().y < s.back.unwrap().y);
        assert!(s.forward.unwrap().x < s.left.unwrap().x);
        assert!(
            photo_calibration_for("https://dl.razerzone.com/src/1/other.png", &cobra()).is_none()
        );
        assert!(photo_calibration_for("toString", &cobra()).is_none());
        let mut task = cobra();
        task.push(input("BTN_TASK"));
        assert!(photo_calibration_for(COBRA_URL, &task).is_some());
        assert!(photo_calibration_for("mock://tuxrazer/mouse-placeholder.png", &docked).is_some());
        // A lighting-only calibration does not cover buttons.
        assert!(
            photo_calibration_for(
                "https://dl.razerzone.com/src2/6229/6229-1-en-v2.png",
                &cobra()
            )
            .is_none()
        );
    }

    #[test]
    fn flattens_paths() {
        let p = flatten_path("M 52 152 H 546 V 336 H 52 Z");
        assert_eq!(p.len(), 1);
        assert!(p[0].1);
        assert_eq!(
            p[0].0,
            vec![(52.0, 152.0), (546.0, 152.0), (546.0, 336.0), (52.0, 336.0)]
        );
        // Relative arcs: an ellipse around (298, 446).
        let e = flatten_path("M 266 446 a 32 18 0 1 0 64 0 a 32 18 0 1 0 -64 0 Z");
        let pts = &e[0].0;
        let maxy = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let miny = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        assert!(
            (maxy - 464.0).abs() < 0.5 && (miny - 428.0).abs() < 0.5,
            "{miny} {maxy}"
        );
        let c = flatten_path("M 196 432 C 196 502 232 532 298 532");
        assert!(!c[0].1);
        assert_eq!(*c[0].0.last().unwrap(), (298.0, 532.0));
        assert!(flatten_path("").is_empty());
        assert!(!keyboard_keys_path().is_empty() && !keypad_keys_path().is_empty());
    }

    #[test]
    fn tint_recolours_the_lit_area_and_dims_off_zones() {
        let cal = photo_calibration_of(COBRA_URL).unwrap();
        let (w, h) = (300usize, 300usize); // half-size photo
        let grey = |rgba: &mut Vec<u8>| {
            for p in rgba.chunks_mut(4) {
                p.copy_from_slice(&[128, 128, 128, 255]);
            }
        };
        let mut img = vec![0u8; w * h * 4];
        grey(&mut img);
        tint_photo(
            &mut img,
            w,
            h,
            &cal,
            &[(LightingZone::Logo, ZonePaint::Lit([255, 0, 0]))],
        );
        // Logo centre (298, 446) → (149, 223) at half size.
        let i = (223 * w + 149) * 4;
        assert!(img[i] > img[i + 1] + 40, "red-tinted: {:?}", &img[i..i + 4]);
        // Far away: untouched.
        assert_eq!(&img[0..4], &[128, 128, 128, 255]);

        let mut img = vec![0u8; w * h * 4];
        grey(&mut img);
        tint_photo(
            &mut img,
            w,
            h,
            &cal,
            &[(LightingZone::Logo, ZonePaint::Off)],
        );
        assert!(img[i] < 60, "dimmed: {:?}", &img[i..i + 4]);

        // Transparent surroundings get a coloured glow (isolated group).
        let mut clear = vec![0u8; w * h * 4];
        tint_photo(
            &mut clear,
            w,
            h,
            &cal,
            &[(LightingZone::Main, ZonePaint::Lit([0, 255, 0]))],
        );
        // On the strip: (298, 532) → (149, 266).
        let j = (266 * w + 149) * 4;
        assert!(
            clear[j + 3] > 100 && clear[j + 1] > 200,
            "{:?}",
            &clear[j..j + 4]
        );
    }
}
