// SPDX-License-Identifier: GPL-3.0-or-later
//! Lighting logic, ported from ui/src/lib/{effects,lighting,capabilities,color}.ts,
//! the lighting parts of ui/src/store/appStore.ts and DeviceDetail.tsx, and
//! the LightingCard draft. Pure: no I/O.

use crate::forms::CardStatus;
use std::collections::HashMap;
use tuxrazer_core::lighting::{DeviceLightingPrefs, MAX_ZONE_OVERRIDES, ZoneOverride};
use tuxrazer_core::validate::effect_kind;
use tuxrazer_core::*;

pub use tuxrazer_core::lighting::zones_covered_by_main;

/// Label of `main` when it also drives the device's other zones.
pub const ALL_LEDS_LABEL: &str = "All LEDs";

pub fn effect_label(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::None => "Off",
        EffectKind::Static => "Static",
        EffectKind::Spectrum => "Spectrum cycle",
        EffectKind::Wave => "Wave",
        EffectKind::BreathSingle => "Breathing (one color)",
        EffectKind::BreathDual => "Breathing (two colors)",
        EffectKind::BreathRandom => "Breathing (random)",
        EffectKind::Reactive => "Reactive",
        EffectKind::StarlightSingle => "Starlight (one color)",
        EffectKind::StarlightDual => "Starlight (two colors)",
        EffectKind::StarlightRandom => "Starlight (random)",
    }
}

pub fn zone_name(zone: LightingZone) -> &'static str {
    match zone {
        LightingZone::Main => "Main",
        LightingZone::Logo => "Logo",
        LightingZone::Scroll => "Scroll wheel",
        LightingZone::Backlight => "Backlight",
        LightingZone::Left => "Left side",
        LightingZone::Right => "Right side",
        LightingZone::Charging => "Charging",
        LightingZone::FastCharging => "Fast charging",
        LightingZone::FullyCharged => "Fully charged",
    }
}

/// Stable id used in the Slint models.
pub fn zone_id(zone: LightingZone) -> &'static str {
    match zone {
        LightingZone::Main => "main",
        LightingZone::Logo => "logo",
        LightingZone::Scroll => "scroll",
        LightingZone::Backlight => "backlight",
        LightingZone::Left => "left",
        LightingZone::Right => "right",
        LightingZone::Charging => "charging",
        LightingZone::FastCharging => "fastCharging",
        LightingZone::FullyCharged => "fullyCharged",
    }
}

pub fn zone_from_id(id: &str) -> Option<LightingZone> {
    use LightingZone::*;
    [
        Main,
        Logo,
        Scroll,
        Backlight,
        Left,
        Right,
        Charging,
        FastCharging,
        FullyCharged,
    ]
    .into_iter()
    .find(|z| zone_id(*z) == id)
}

/// `main` is shown as "All LEDs" when it covers other zones.
pub fn zone_label(zone: LightingZone, covered: &[LightingZone]) -> &'static str {
    if zone == LightingZone::Main && !covered.is_empty() {
        ALL_LEDS_LABEL
    } else {
        zone_name(zone)
    }
}

/// "A", "A and B", "A, B and C".
pub fn format_list(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

// ------------------------------------------------------------------ effects

/// Speed range per OpenRazer (1 = fast); `None` when the effect has none.
pub fn speed_range(kind: EffectKind) -> Option<(u8, u8)> {
    match kind {
        EffectKind::Reactive => Some((1, 4)),
        EffectKind::StarlightSingle | EffectKind::StarlightDual | EffectKind::StarlightRandom => {
            Some((1, 3))
        }
        _ => None,
    }
}

pub const DEFAULT_COLOR: Rgb = Rgb {
    r: 143,
    g: 155,
    b: 255,
};
const DEFAULT_COLOR_2: Rgb = Rgb {
    r: 255,
    g: 176,
    b: 32,
};

/// Colours carried by an effect, in order.
pub fn effect_colors(effect: Option<&Effect>) -> Vec<Rgb> {
    match effect {
        Some(
            Effect::Static { color }
            | Effect::BreathSingle { color }
            | Effect::Reactive { color, .. }
            | Effect::StarlightSingle { color, .. },
        ) => vec![*color],
        Some(
            Effect::BreathDual { color1, color2 } | Effect::StarlightDual { color1, color2, .. },
        ) => vec![*color1, *color2],
        _ => vec![],
    }
}

pub fn effect_speed(effect: &Effect) -> Option<u8> {
    match effect {
        Effect::Reactive { speed, .. }
        | Effect::StarlightSingle { speed, .. }
        | Effect::StarlightDual { speed, .. }
        | Effect::StarlightRandom { speed } => Some(*speed),
        _ => None,
    }
}

/// An effect of `kind`, carrying over colours, speed and direction from `prev`.
pub fn make_effect(kind: EffectKind, prev: Option<&Effect>) -> Effect {
    let colors = effect_colors(prev);
    let c1 = colors.first().copied().unwrap_or(DEFAULT_COLOR);
    let c2 = colors.get(1).copied().unwrap_or(DEFAULT_COLOR_2);
    let prev_speed = prev.and_then(effect_speed).unwrap_or(2);
    let speed = speed_range(kind).map_or(2, |(lo, hi)| prev_speed.clamp(lo, hi));
    let direction = match prev {
        Some(Effect::Wave { direction }) => *direction,
        _ => WaveDirection::Right,
    };
    match kind {
        EffectKind::None => Effect::None,
        EffectKind::Spectrum => Effect::Spectrum,
        EffectKind::BreathRandom => Effect::BreathRandom,
        EffectKind::Static => Effect::Static { color: c1 },
        EffectKind::BreathSingle => Effect::BreathSingle { color: c1 },
        EffectKind::Wave => Effect::Wave { direction },
        EffectKind::BreathDual => Effect::BreathDual {
            color1: c1,
            color2: c2,
        },
        EffectKind::Reactive => Effect::Reactive { color: c1, speed },
        EffectKind::StarlightSingle => Effect::StarlightSingle { color: c1, speed },
        EffectKind::StarlightDual => Effect::StarlightDual {
            color1: c1,
            color2: c2,
            speed,
        },
        EffectKind::StarlightRandom => Effect::StarlightRandom { speed },
    }
}

/// `effect` with colour `index` replaced (unchanged if it has no such colour).
pub fn with_color(effect: &Effect, index: usize, c: Rgb) -> Effect {
    let mut e = effect.clone();
    match &mut e {
        Effect::Static { color }
        | Effect::BreathSingle { color }
        | Effect::Reactive { color, .. }
        | Effect::StarlightSingle { color, .. } => {
            if index == 0 {
                *color = c;
            }
        }
        Effect::BreathDual { color1, color2 } | Effect::StarlightDual { color1, color2, .. } => {
            if index == 0 {
                *color1 = c;
            } else {
                *color2 = c;
            }
        }
        _ => {}
    }
    e
}

pub fn with_speed(effect: &Effect, s: u8) -> Effect {
    let mut e = effect.clone();
    match &mut e {
        Effect::Reactive { speed, .. }
        | Effect::StarlightSingle { speed, .. }
        | Effect::StarlightDual { speed, .. }
        | Effect::StarlightRandom { speed } => *speed = s,
        _ => {}
    }
    e
}

pub fn with_direction(effect: &Effect, d: WaveDirection) -> Effect {
    match effect {
        Effect::Wave { .. } => Effect::Wave { direction: d },
        e => e.clone(),
    }
}

// -------------------------------------------------------------------- colour

pub fn rgb_to_hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

pub fn hex_to_rgb(hex: &str) -> Option<Rgb> {
    let t = hex.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if t.len() != 6 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(t, 16).ok()?;
    Some(Rgb {
        r: (n >> 16) as u8,
        g: (n >> 8) as u8,
        b: n as u8,
    })
}

/// Hue in degrees [0, 360), saturation and value in [0, 1].
pub fn rgb_to_hsv(c: Rgb) -> (f32, f32, f32) {
    let (r, g, b) = (
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h.rem_euclid(360.0), s, max)
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let h = if h.is_finite() {
        h.rem_euclid(360.0)
    } else {
        0.0
    };
    let s = if s.is_finite() {
        s.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let v = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb {
        r: to(r),
        g: to(g),
        b: to(b),
    }
}

/// Swatches offered by the colour picker.
pub const SWATCHES: [Rgb; 10] = [
    Rgb {
        r: 0x44,
        g: 0xd6,
        b: 0x2c,
    },
    Rgb {
        r: 0xff,
        g: 0xff,
        b: 0xff,
    },
    Rgb {
        r: 0xff,
        g: 0x00,
        b: 0x00,
    },
    Rgb {
        r: 0xff,
        g: 0x80,
        b: 0x00,
    },
    Rgb {
        r: 0xff,
        g: 0xd0,
        b: 0x00,
    },
    Rgb {
        r: 0x00,
        g: 0xc8,
        b: 0x50,
    },
    Rgb {
        r: 0x00,
        g: 0xc0,
        b: 0xff,
    },
    Rgb {
        r: 0x30,
        g: 0x50,
        b: 0xff,
    },
    Rgb {
        r: 0x8f,
        g: 0x9b,
        b: 0xff,
    },
    Rgb {
        r: 0xff,
        g: 0x30,
        b: 0xc0,
    },
];

// -------------------------------------------------------------- capabilities

/// Zones that expose at least one control.
pub fn usable_zones(caps: &Capabilities) -> Vec<&LightingZoneCaps> {
    caps.lighting
        .iter()
        .filter(|z| !z.effects.is_empty() || z.brightness)
        .collect()
}

/// `main` first: it is the primary zone when it covers the others.
pub fn main_first(zones: Vec<&LightingZoneCaps>) -> Vec<&LightingZoneCaps> {
    let (mut main, rest): (Vec<_>, Vec<_>) = zones
        .into_iter()
        .partition(|z| z.zone == LightingZone::Main);
    main.extend(rest);
    main
}

// ----------------------------------------------------------- lighting prefs

/// A covered zone's own effect and brightness.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZoneConfig {
    pub effect: Option<Effect>,
    pub brightness: Option<f64>,
}

/// `prefs` with the override for `next.zone` replaced or added.
pub fn with_zone_override(prefs: &DeviceLightingPrefs, next: ZoneOverride) -> DeviceLightingPrefs {
    let mut zones = prefs.zones.clone();
    match zones.iter_mut().find(|z| z.zone == next.zone) {
        Some(z) => *z = next,
        None => zones.push(next),
    }
    DeviceLightingPrefs { zones }
}

/// What the user last applied to the zone in TuxRazer, else what the
/// daemon reports for it (which a `main` write leaves untouched).
pub fn own_zone_config(
    prefs: &DeviceLightingPrefs,
    zone: LightingZone,
    reported: Option<&ZoneState>,
) -> ZoneConfig {
    let o = prefs.zone(zone);
    ZoneConfig {
        effect: o
            .and_then(|o| o.effect.clone())
            .or_else(|| reported.and_then(|r| r.effect.clone())),
        brightness: o
            .and_then(|o| o.brightness)
            .or_else(|| reported.and_then(|r| r.brightness)),
    }
}

/// The lighting zone a change writes to.
pub fn lighting_zone_of(change: &SettingChange) -> Option<LightingZone> {
    match change {
        SettingChange::Effect { zone, .. } | SettingChange::Brightness { zone, .. } => Some(*zone),
        _ => None,
    }
}

/// Writes restoring a zone's configuration (effect, then brightness),
/// limited to what the zone supports.
pub fn zone_config_changes(
    caps: &Capabilities,
    zone: LightingZone,
    config: &ZoneConfig,
) -> Vec<SettingChange> {
    let Some(zc) = caps.lighting.iter().find(|z| z.zone == zone) else {
        return vec![];
    };
    let mut out = Vec::new();
    if let Some(e) = &config.effect
        && zc.effects.contains(&effect_kind(e))
    {
        out.push(SettingChange::Effect {
            zone,
            effect: e.clone(),
        });
    }
    if let Some(b) = config.brightness
        && zc.brightness
    {
        out.push(SettingChange::Brightness { zone, value: b });
    }
    out
}

/// Structural checks matching `check_device_prefs`.
pub fn lighting_prefs_problem(prefs: &DeviceLightingPrefs) -> Option<&'static str> {
    if prefs.zones.len() > MAX_ZONE_OVERRIDES {
        return Some("Too many lighting zone overrides");
    }
    let mut seen = Vec::new();
    for z in &prefs.zones {
        if z.zone == LightingZone::Main {
            return Some("All LEDs cannot override itself");
        }
        if seen.contains(&z.zone) {
            return Some("A lighting zone is listed twice");
        }
        seen.push(z.zone);
        if let Some(b) = z.brightness
            && !(0.0..=100.0).contains(&b)
        {
            return Some("Brightness must be between 0 and 100");
        }
    }
    None
}

/// Orders a profile's writes like the backend's `plan_apply`.
pub fn plan_apply(
    caps: &Capabilities,
    write: &[SettingChange],
    same: &[SettingChange],
) -> (Vec<SettingChange>, Vec<SettingChange>) {
    let covered = zones_covered_by_main(caps);
    let is_covered = |c: &SettingChange| lighting_zone_of(c).is_some_and(|z| covered.contains(&z));
    let mut w = write.to_vec();
    let mut s = same.to_vec();
    if w.iter()
        .any(|c| lighting_zone_of(c) == Some(LightingZone::Main))
    {
        w.extend(s.iter().filter(|c| is_covered(c)).cloned());
        s.retain(|c| !is_covered(c));
    }
    let (cov, rest): (Vec<_>, Vec<_>) = w.into_iter().partition(|c| is_covered(c));
    (rest.into_iter().chain(cov).collect(), s)
}

// ------------------------------------------------------------- stale zones

pub fn reported_zone(state: &DeviceState, zone: LightingZone) -> ZoneState {
    state
        .lighting
        .iter()
        .find(|z| z.zone == zone)
        .cloned()
        .unwrap_or(ZoneState {
            zone,
            brightness: None,
            effect: None,
        })
}

/// Keeps the marks whose zone still reports the value it had when marked.
pub fn prune_stale(stale: &[ZoneState], state: &DeviceState) -> Vec<ZoneState> {
    stale
        .iter()
        .filter(|m| reported_zone(state, m.zone) == **m)
        .cloned()
        .collect()
}

/// Stale marks after `change` succeeded and produced `state`.
pub fn stale_after_apply(
    stale: &[ZoneState],
    caps: &Capabilities,
    change: &SettingChange,
    state: &DeviceState,
) -> Vec<ZoneState> {
    let Some(zone) = lighting_zone_of(change) else {
        return prune_stale(stale, state);
    };
    // Applying a zone directly makes its report trustworthy again.
    let others: Vec<ZoneState> = stale.iter().filter(|m| m.zone != zone).cloned().collect();
    let kept = prune_stale(&others, state);
    if zone != LightingZone::Main {
        return kept;
    }
    // A write to All LEDs repaints the other zones without updating what
    // the daemon reports for them: flag them.
    let covered = zones_covered_by_main(caps);
    kept.into_iter()
        .filter(|m| !covered.contains(&m.zone))
        .chain(covered.iter().map(|z| reported_zone(state, *z)))
        .collect()
}

// --------------------------------------------------------- per-device state

/// Lighting state of one device next to its `DeviceEntry`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceLighting {
    /// Covered zones repainted by an All LEDs write whose report may be
    /// outdated; each mark is the reported state at that moment.
    pub stale_zones: Vec<ZoneState>,
    /// Stored overrides (config file only; loading never writes a device).
    pub prefs: DeviceLightingPrefs,
    /// Why applying or saving a covered zone's own config failed.
    pub zone_errors: HashMap<LightingZone, TuxError>,
    /// A direct write changed a zone's own config: save pending.
    pub prefs_dirty: bool,
    /// The product image URL the backend reports (photo calibration key).
    pub image_url: Option<String>,
}

impl DeviceLighting {
    pub fn prune(&mut self, state: &DeviceState) {
        if !self.stale_zones.is_empty() {
            self.stale_zones = prune_stale(&self.stale_zones, state);
        }
    }

    pub fn after_apply(
        &mut self,
        caps: &Capabilities,
        change: &SettingChange,
        state: &DeviceState,
    ) {
        self.stale_zones = stale_after_apply(&self.stale_zones, caps, change, state);
    }

    pub fn set_zone_error(&mut self, zone: LightingZone, e: Option<TuxError>) {
        match e {
            Some(e) => {
                self.zone_errors.insert(zone, e);
            }
            None => {
                self.zone_errors.remove(&zone);
            }
        }
    }

    /// Records what the user applied to a custom covered zone as its own
    /// config (appStore.rememberOwnConfig).
    pub fn remember_own_config(
        &mut self,
        caps: &Capabilities,
        zone: LightingZone,
        change: &SettingChange,
    ) {
        if !zones_covered_by_main(caps).contains(&zone) {
            return;
        }
        self.set_zone_error(zone, None);
        if self.prefs.follows_main(zone) {
            return;
        }
        let prev = self.prefs.zone(zone).cloned();
        let effect = match change {
            SettingChange::Effect { effect, .. } => Some(effect.clone()),
            _ => prev.as_ref().and_then(|p| p.effect.clone()),
        };
        let brightness = match change {
            SettingChange::Brightness { value, .. } => Some(*value),
            _ => prev.as_ref().and_then(|p| p.brightness),
        };
        self.prefs = with_zone_override(
            &self.prefs,
            ZoneOverride {
                zone,
                follow_main: false,
                effect,
                brightness,
            },
        );
        self.prefs_dirty = true;
    }

    /// What a zone shows: a zone that follows All LEDs and was repainted by
    /// an All LEDs write shows the `main` effect, whatever is reported.
    pub fn effective_zone(
        &self,
        state: Option<&DeviceState>,
        covered: &[LightingZone],
        zone: LightingZone,
    ) -> Option<ZoneState> {
        let lighting = state.map(|s| s.lighting.as_slice()).unwrap_or_default();
        let reported = lighting.iter().find(|z| z.zone == zone).cloned();
        let repainted = covered.contains(&zone)
            && self.prefs.follows_main(zone)
            && self.stale_zones.iter().any(|m| m.zone == zone);
        if !repainted {
            return reported;
        }
        let main = lighting.iter().find(|z| z.zone == LightingZone::Main);
        Some(ZoneState {
            zone,
            effect: main.and_then(|m| m.effect.clone()),
            brightness: main.and_then(|m| m.brightness),
        })
    }

    /// Every reported zone as it shows (DeviceDetail `lighting`).
    pub fn effective_lighting(
        &self,
        state: Option<&DeviceState>,
        caps: &Capabilities,
    ) -> Vec<ZoneState> {
        let covered = zones_covered_by_main(caps);
        state
            .map(|s| s.lighting.as_slice())
            .unwrap_or_default()
            .iter()
            .map(|z| {
                self.effective_zone(state, &covered, z.zone)
                    .unwrap_or_else(|| z.clone())
            })
            .collect()
    }
}

/// First colour of each zone's effect, for the art. A zone without its own
/// colour shows the main one, since main drives every LED.
pub fn zone_colors_of(lighting: &[ZoneState]) -> HashMap<LightingZone, Rgb> {
    let mut out = HashMap::new();
    for z in lighting {
        if let Some(c) = effect_colors(z.effect.as_ref()).first()
            && z.brightness.is_none_or(|b| b > 0.0)
        {
            out.insert(z.zone, *c);
        }
    }
    if let Some(main) = out.get(&LightingZone::Main).copied() {
        for z in lighting {
            if !out.contains_key(&z.zone) && z.brightness != Some(0.0) {
                out.insert(z.zone, main);
            }
        }
    }
    out
}

/// Whether a zone is shown as off (dimmed on the photo).
pub fn zone_off(z: &ZoneState) -> bool {
    z.brightness == Some(0.0) || matches!(z.effect, Some(Effect::None))
}

// ---------------------------------------------------------- card drafts

/// HSV the picker last set for a colour slot, kept so hue survives a grey.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HsvHint {
    pub slot: usize,
    pub hsv: (f32, f32, f32),
    pub rgb: Rgb,
}

/// One LightingCard's draft (LightingCard.tsx + useApply).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZoneForm {
    pub draft_effect: Option<Effect>,
    pub draft_brightness: Option<f64>,
    pub card: CardStatus,
    /// The "Same as All LEDs" switch is being applied.
    pub switching: bool,
    pub hsv: Vec<HsvHint>,
}

impl ZoneForm {
    pub fn effect<'a>(&'a self, applied: Option<&'a Effect>) -> Option<&'a Effect> {
        self.draft_effect.as_ref().or(applied)
    }

    pub fn effect_dirty(&self, applied: Option<&Effect>) -> bool {
        self.draft_effect
            .as_ref()
            .is_some_and(|d| Some(d) != applied)
    }

    pub fn brightness_dirty(&self, applied: Option<f64>) -> bool {
        self.draft_brightness.is_some_and(|d| Some(d) != applied)
    }

    pub fn dirty(&self, applied: Option<&ZoneState>) -> bool {
        self.effect_dirty(applied.and_then(|z| z.effect.as_ref()))
            || self.brightness_dirty(applied.and_then(|z| z.brightness))
    }

    pub fn edit_effect(&mut self, e: Effect) {
        self.card.touch();
        self.draft_effect = Some(e);
    }

    pub fn set_brightness(&mut self, v: f64) {
        self.card.touch();
        self.draft_brightness = Some(v.round().clamp(0.0, 100.0));
    }

    pub fn revert(&mut self) {
        self.draft_effect = None;
        self.draft_brightness = None;
        self.hsv.clear();
    }

    /// The writes Apply sends: effect, then brightness.
    pub fn changes(&self, zone: LightingZone, applied: Option<&ZoneState>) -> Vec<SettingChange> {
        let mut out = Vec::new();
        if self.effect_dirty(applied.and_then(|z| z.effect.as_ref()))
            && let Some(e) = &self.draft_effect
        {
            out.push(SettingChange::Effect {
                zone,
                effect: e.clone(),
            });
        }
        if self.brightness_dirty(applied.and_then(|z| z.brightness))
            && let Some(v) = self.draft_brightness
        {
            out.push(SettingChange::Brightness { zone, value: v });
        }
        out
    }

    /// The HSV to show for colour `slot` whose current value is `rgb`.
    pub fn hsv_for(&self, slot: usize, rgb: Rgb) -> (f32, f32, f32) {
        self.hsv
            .iter()
            .find(|h| h.slot == slot && h.rgb == rgb)
            .map(|h| h.hsv)
            .unwrap_or_else(|| rgb_to_hsv(rgb))
    }

    pub fn remember_hsv(&mut self, slot: usize, hsv: (f32, f32, f32), rgb: Rgb) {
        self.hsv.retain(|h| h.slot != slot);
        self.hsv.push(HsvHint { slot, hsv, rgb });
    }
}

/// Drafts of the Lighting tab of the device on screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LightingForms {
    pub device_id: Option<String>,
    pub zones: HashMap<LightingZone, ZoneForm>,
}

impl LightingForms {
    /// Drops the drafts when the device on screen changes.
    pub fn sync(&mut self, device_id: Option<&str>) {
        if self.device_id.as_deref() != device_id {
            *self = Self {
                device_id: device_id.map(str::to_owned),
                ..Default::default()
            };
        }
    }

    pub fn zone(&self, zone: LightingZone) -> Option<&ZoneForm> {
        self.zones.get(&zone)
    }

    pub fn zone_mut(&mut self, zone: LightingZone) -> &mut ZoneForm {
        self.zones.entry(zone).or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

    fn caps() -> Capabilities {
        Capabilities {
            poll_rates: vec![500, 1000],
            lighting: vec![
                LightingZoneCaps {
                    zone: LightingZone::Main,
                    effects: vec![EffectKind::Static, EffectKind::Spectrum, EffectKind::Wave],
                    brightness: true,
                },
                LightingZoneCaps {
                    zone: LightingZone::Logo,
                    effects: vec![EffectKind::Static, EffectKind::Spectrum],
                    brightness: true,
                },
            ],
            ..Default::default()
        }
    }

    fn zs(zone: LightingZone, effect: Option<Effect>, brightness: Option<f64>) -> ZoneState {
        ZoneState {
            zone,
            effect,
            brightness,
        }
    }

    fn state(zones: Vec<ZoneState>) -> DeviceState {
        DeviceState {
            lighting: zones,
            ..Default::default()
        }
    }

    // effects.test.ts
    #[test]
    fn carries_colors_over_when_switching_effect() {
        let e = make_effect(EffectKind::BreathDual, Some(&Effect::Static { color: RED }));
        assert_eq!(
            e,
            Effect::BreathDual {
                color1: RED,
                color2: DEFAULT_COLOR_2
            }
        );
        assert_eq!(
            make_effect(
                EffectKind::Wave,
                Some(&Effect::Wave {
                    direction: WaveDirection::Left
                })
            ),
            Effect::Wave {
                direction: WaveDirection::Left
            }
        );
        assert_eq!(
            make_effect(EffectKind::Static, None),
            Effect::Static {
                color: DEFAULT_COLOR
            }
        );
    }

    #[test]
    fn clamps_speed_into_the_new_range() {
        let e = make_effect(
            EffectKind::StarlightRandom,
            Some(&Effect::Reactive {
                color: Rgb { r: 0, g: 0, b: 0 },
                speed: 4,
            }),
        );
        assert_eq!(e, Effect::StarlightRandom { speed: 3 });
        assert_eq!(speed_range(EffectKind::Wave), None);
        assert_eq!(speed_range(EffectKind::Reactive), Some((1, 4)));
        assert_eq!(with_speed(&e, 1), Effect::StarlightRandom { speed: 1 });
        assert_eq!(with_speed(&Effect::Spectrum, 1), Effect::Spectrum);
    }

    #[test]
    fn replaces_the_right_color() {
        let c = Rgb { r: 1, g: 2, b: 3 };
        let e = with_color(&make_effect(EffectKind::BreathDual, None), 1, c);
        assert_eq!(effect_colors(Some(&e)), vec![DEFAULT_COLOR, c]);
        assert_eq!(with_color(&Effect::Spectrum, 0, c), Effect::Spectrum);
        assert_eq!(
            with_color(&Effect::Static { color: RED }, 1, c),
            Effect::Static { color: RED }
        );
    }

    #[test]
    fn hex_and_hsv_round_trip() {
        assert_eq!(
            rgb_to_hex(Rgb {
                r: 143,
                g: 155,
                b: 255
            }),
            "#8f9bff"
        );
        assert_eq!(
            hex_to_rgb("#8f9bff"),
            Some(Rgb {
                r: 143,
                g: 155,
                b: 255
            })
        );
        assert_eq!(hex_to_rgb(" 8F9BFF "), hex_to_rgb("#8f9bff"));
        assert_eq!(hex_to_rgb("nope"), None);
        assert_eq!(hex_to_rgb("#12345"), None);
        for c in SWATCHES.iter().copied().chain([DEFAULT_COLOR, RED]) {
            let (h, s, v) = rgb_to_hsv(c);
            assert_eq!(hsv_to_rgb(h, s, v), c);
        }
        assert_eq!(rgb_to_hsv(RED), (0.0, 1.0, 1.0));
        assert_eq!(hsv_to_rgb(120.0, 1.0, 1.0), Rgb { r: 0, g: 255, b: 0 });
        assert_eq!(hsv_to_rgb(f32::NAN, 2.0, -1.0), Rgb { r: 0, g: 0, b: 0 });
    }

    // lighting.test.ts
    #[test]
    fn follows_all_leds_unless_stored_otherwise() {
        let none = DeviceLightingPrefs::default();
        assert!(none.follows_main(LightingZone::Logo));
        let o = ZoneOverride {
            zone: LightingZone::Logo,
            follow_main: false,
            effect: None,
            brightness: None,
        };
        let custom = with_zone_override(&none, o.clone());
        assert!(!custom.follows_main(LightingZone::Logo));
        let back = with_zone_override(
            &custom,
            ZoneOverride {
                follow_main: true,
                ..o
            },
        );
        assert_eq!(back.zones.len(), 1);
        assert!(back.follows_main(LightingZone::Logo));
    }

    #[test]
    fn own_config_prefers_stored_then_reported() {
        let reported = zs(LightingZone::Logo, Some(Effect::Spectrum), Some(40.0));
        let none = DeviceLightingPrefs::default();
        assert_eq!(
            own_zone_config(&none, LightingZone::Logo, Some(&reported)),
            ZoneConfig {
                effect: Some(Effect::Spectrum),
                brightness: Some(40.0)
            }
        );
        let prefs = with_zone_override(
            &none,
            ZoneOverride {
                zone: LightingZone::Logo,
                follow_main: false,
                effect: Some(Effect::Static { color: RED }),
                brightness: None,
            },
        );
        assert_eq!(
            own_zone_config(&prefs, LightingZone::Logo, Some(&reported)),
            ZoneConfig {
                effect: Some(Effect::Static { color: RED }),
                brightness: Some(40.0)
            }
        );
        assert_eq!(
            own_zone_config(&none, LightingZone::Logo, None),
            ZoneConfig::default()
        );
    }

    #[test]
    fn reapplies_effect_then_brightness_only_if_supported() {
        let c = caps();
        let cfg = ZoneConfig {
            effect: Some(Effect::Spectrum),
            brightness: Some(10.0),
        };
        assert_eq!(
            zone_config_changes(&c, LightingZone::Logo, &cfg),
            vec![
                SettingChange::Effect {
                    zone: LightingZone::Logo,
                    effect: Effect::Spectrum
                },
                SettingChange::Brightness {
                    zone: LightingZone::Logo,
                    value: 10.0
                },
            ]
        );
        let wave = ZoneConfig {
            effect: Some(Effect::Wave {
                direction: WaveDirection::Left,
            }),
            brightness: None,
        };
        assert!(zone_config_changes(&c, LightingZone::Logo, &wave).is_empty());
        assert!(zone_config_changes(&c, LightingZone::Scroll, &cfg).is_empty());
    }

    #[test]
    fn validates_prefs_like_the_backend() {
        let z = ZoneOverride {
            zone: LightingZone::Logo,
            follow_main: true,
            effect: None,
            brightness: None,
        };
        let p = |zones| DeviceLightingPrefs { zones };
        assert_eq!(lighting_prefs_problem(&p(vec![])), None);
        assert!(
            lighting_prefs_problem(&p(vec![ZoneOverride {
                zone: LightingZone::Main,
                ..z.clone()
            }]))
            .unwrap()
            .contains("itself")
        );
        assert!(
            lighting_prefs_problem(&p(vec![z.clone(), z.clone()]))
                .unwrap()
                .contains("twice")
        );
        assert!(
            lighting_prefs_problem(&p(vec![ZoneOverride {
                brightness: Some(f64::NAN),
                ..z
            }]))
            .unwrap()
            .contains("Brightness")
        );
    }

    #[test]
    fn plans_all_leds_before_covered_zones() {
        let c = caps();
        let logo = SettingChange::Effect {
            zone: LightingZone::Logo,
            effect: Effect::Spectrum,
        };
        let main = SettingChange::Effect {
            zone: LightingZone::Main,
            effect: Effect::Spectrum,
        };
        let poll = SettingChange::PollRate { hz: 500 };
        assert_eq!(
            plan_apply(&c, &[logo.clone(), main.clone(), poll.clone()], &[]),
            (vec![main.clone(), poll.clone(), logo.clone()], vec![])
        );
        assert_eq!(
            plan_apply(
                &c,
                std::slice::from_ref(&main),
                &[logo.clone(), poll.clone()]
            ),
            (vec![main, logo.clone()], vec![poll.clone()])
        );
        assert_eq!(
            plan_apply(&c, std::slice::from_ref(&poll), std::slice::from_ref(&logo)),
            (vec![poll], vec![logo])
        );
    }

    // appStore staleZones
    #[test]
    fn main_write_marks_covered_zones_stale_until_they_change() {
        let c = caps();
        let st = state(vec![
            zs(
                LightingZone::Main,
                Some(Effect::Static { color: RED }),
                Some(100.0),
            ),
            zs(LightingZone::Logo, Some(Effect::Spectrum), Some(50.0)),
        ]);
        let main = SettingChange::Effect {
            zone: LightingZone::Main,
            effect: Effect::Static { color: RED },
        };
        let stale = stale_after_apply(&[], &c, &main, &st);
        assert_eq!(stale, vec![reported_zone(&st, LightingZone::Logo)]);
        // Unchanged report: kept. Changed report: pruned.
        assert_eq!(prune_stale(&stale, &st), stale);
        let changed = state(vec![zs(LightingZone::Logo, Some(Effect::None), Some(50.0))]);
        assert!(prune_stale(&stale, &changed).is_empty());
        // Writing the zone itself clears its mark.
        let logo = SettingChange::Brightness {
            zone: LightingZone::Logo,
            value: 10.0,
        };
        assert!(stale_after_apply(&stale, &c, &logo, &st).is_empty());
        // Non-lighting writes only prune.
        let poll = SettingChange::PollRate { hz: 500 };
        assert_eq!(stale_after_apply(&stale, &c, &poll, &st), stale);
        // A zone the daemon doesn't report is marked as unreported.
        let bare = state(vec![]);
        assert_eq!(
            stale_after_apply(&[], &c, &main, &bare),
            vec![zs(LightingZone::Logo, None, None)]
        );
    }

    #[test]
    fn effective_zone_shows_main_for_repainted_followers() {
        let c = caps();
        let covered = zones_covered_by_main(&c);
        let st = state(vec![
            zs(
                LightingZone::Main,
                Some(Effect::Static { color: RED }),
                Some(80.0),
            ),
            zs(LightingZone::Logo, Some(Effect::Spectrum), Some(50.0)),
        ]);
        let mut dl = DeviceLighting::default();
        let logo = |dl: &DeviceLighting| {
            dl.effective_zone(Some(&st), &covered, LightingZone::Logo)
                .unwrap()
        };
        assert_eq!(logo(&dl).effect, Some(Effect::Spectrum));
        dl.stale_zones = vec![reported_zone(&st, LightingZone::Logo)];
        assert_eq!(
            logo(&dl),
            zs(
                LightingZone::Logo,
                Some(Effect::Static { color: RED }),
                Some(80.0)
            )
        );
        // A custom zone keeps its report.
        dl.prefs = with_zone_override(
            &dl.prefs,
            ZoneOverride {
                zone: LightingZone::Logo,
                follow_main: false,
                effect: None,
                brightness: None,
            },
        );
        assert_eq!(logo(&dl).effect, Some(Effect::Spectrum));
        assert_eq!(dl.effective_lighting(Some(&st), &c).len(), 2);
    }

    #[test]
    fn remembers_own_config_only_for_custom_covered_zones() {
        let c = caps();
        let mut dl = DeviceLighting::default();
        let logo = SettingChange::Effect {
            zone: LightingZone::Logo,
            effect: Effect::Spectrum,
        };
        dl.zone_errors
            .insert(LightingZone::Logo, TuxError::new(ErrorKind::Io, "x"));
        dl.remember_own_config(&c, LightingZone::Logo, &logo);
        assert!(dl.zone_errors.is_empty(), "a direct write clears the error");
        assert!(!dl.prefs_dirty, "followers keep no own config");
        dl.prefs = with_zone_override(
            &dl.prefs,
            ZoneOverride {
                zone: LightingZone::Logo,
                follow_main: false,
                effect: None,
                brightness: Some(30.0),
            },
        );
        dl.remember_own_config(&c, LightingZone::Logo, &logo);
        let o = dl.prefs.zone(LightingZone::Logo).unwrap();
        assert_eq!(o.effect, Some(Effect::Spectrum));
        assert_eq!(o.brightness, Some(30.0));
        assert!(dl.prefs_dirty);
        // `main` is not a covered zone.
        let mut fresh = DeviceLighting::default();
        fresh.remember_own_config(&c, LightingZone::Main, &logo);
        assert!(fresh.prefs.zones.is_empty());
    }

    #[test]
    fn zone_colors_fall_back_to_main() {
        let colors = zone_colors_of(&[
            zs(
                LightingZone::Main,
                Some(Effect::Static { color: RED }),
                Some(100.0),
            ),
            zs(LightingZone::Logo, Some(Effect::Spectrum), Some(50.0)),
            zs(LightingZone::Scroll, Some(Effect::Spectrum), Some(0.0)),
        ]);
        assert_eq!(colors.get(&LightingZone::Main), Some(&RED));
        assert_eq!(colors.get(&LightingZone::Logo), Some(&RED));
        assert_eq!(colors.get(&LightingZone::Scroll), None);
        let off = zone_colors_of(&[zs(
            LightingZone::Main,
            Some(Effect::Static { color: RED }),
            Some(0.0),
        )]);
        assert!(off.is_empty());
        assert!(zone_off(&zs(LightingZone::Main, Some(Effect::None), None)));
        assert!(!zone_off(&zs(
            LightingZone::Main,
            Some(Effect::Spectrum),
            None
        )));
    }

    #[test]
    fn labels_and_order() {
        let c = caps();
        let covered = zones_covered_by_main(&c);
        assert_eq!(zone_label(LightingZone::Main, &covered), "All LEDs");
        assert_eq!(zone_label(LightingZone::Main, &[]), "Main");
        assert_eq!(format_list(&["Logo"]), "Logo");
        assert_eq!(format_list(&["A", "B", "C"]), "A, B and C");
        let mut z = c.lighting.clone();
        z.reverse();
        let caps2 = Capabilities {
            lighting: z,
            ..Default::default()
        };
        let order: Vec<_> = main_first(usable_zones(&caps2))
            .iter()
            .map(|z| z.zone)
            .collect();
        assert_eq!(order, vec![LightingZone::Main, LightingZone::Logo]);
        for z in order {
            assert_eq!(zone_from_id(zone_id(z)), Some(z));
        }
    }

    #[test]
    fn zone_form_drafts() {
        let applied = zs(LightingZone::Logo, Some(Effect::Spectrum), Some(50.0));
        let mut f = ZoneForm::default();
        assert!(!f.dirty(Some(&applied)));
        f.edit_effect(Effect::Spectrum);
        assert!(!f.dirty(Some(&applied)), "same as applied is not dirty");
        f.edit_effect(Effect::Static { color: RED });
        f.set_brightness(120.0);
        assert_eq!(f.draft_brightness, Some(100.0));
        assert_eq!(
            f.changes(LightingZone::Logo, Some(&applied)),
            vec![
                SettingChange::Effect {
                    zone: LightingZone::Logo,
                    effect: Effect::Static { color: RED }
                },
                SettingChange::Brightness {
                    zone: LightingZone::Logo,
                    value: 100.0
                },
            ]
        );
        f.remember_hsv(
            0,
            (10.0, 0.0, 1.0),
            Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
        );
        assert_eq!(
            f.hsv_for(
                0,
                Rgb {
                    r: 255,
                    g: 255,
                    b: 255
                }
            )
            .0,
            10.0
        );
        assert_eq!(f.hsv_for(0, RED), (0.0, 1.0, 1.0));
        f.revert();
        assert!(f.changes(LightingZone::Logo, Some(&applied)).is_empty());
        let mut forms = LightingForms::default();
        forms.sync(Some("a"));
        forms.zone_mut(LightingZone::Logo).set_brightness(1.0);
        forms.sync(Some("a"));
        assert!(forms.zone(LightingZone::Logo).is_some());
        forms.sync(Some("b"));
        assert!(forms.zone(LightingZone::Logo).is_none());
    }
}
