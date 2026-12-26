// SPDX-License-Identifier: GPL-3.0-or-later
//! Draft state of the Performance cards, ported from DpiCard.tsx,
//! PollRateCard.tsx, PowerCard.tsx, useApply.ts and lib/dpi.ts. Nothing here
//! talks to a device: `changes()` lists the writes the Apply button sends.

use tuxrazer_core::validate::validate_change;
use tuxrazer_core::{Capabilities, Dpi, DpiCaps, DpiStages, RangeU32, SettingChange, TuxError};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ApplyStatus {
    #[default]
    Idle,
    Applying,
    Applied,
    Error,
}

/// Explicit-apply status shared by every editable card.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardStatus {
    pub status: ApplyStatus,
    pub error: Option<TuxError>,
}

impl CardStatus {
    /// The user edited again: a stale "Applied" or error clears.
    pub fn touch(&mut self) {
        if self.status != ApplyStatus::Applying {
            self.status = ApplyStatus::Idle;
        }
    }

    pub fn begin(&mut self) {
        self.status = ApplyStatus::Applying;
        self.error = None;
    }

    pub fn settle(&mut self, result: Result<(), TuxError>) {
        match result {
            Ok(()) => {
                self.status = ApplyStatus::Applied;
                self.error = None;
            }
            Err(e) => {
                self.status = ApplyStatus::Error;
                self.error = Some(e);
            }
        }
    }

    pub fn applying(&self) -> bool {
        self.status == ApplyStatus::Applying
    }

    /// Badge key for the card ("applying", "pending", "applied", "error").
    pub fn badge(&self, dirty: bool) -> &'static str {
        match self.status {
            ApplyStatus::Applying => "applying",
            _ if dirty => "pending",
            ApplyStatus::Applied => "applied",
            ApplyStatus::Error => "error",
            ApplyStatus::Idle => "",
        }
    }
}

// ------------------------------------------------------------------- DPI

/// Clamps to [min, max]. Non-finite input becomes `min`.
pub fn clamp_dpi(value: f64, caps: &DpiCaps) -> u32 {
    if !value.is_finite() {
        return caps.min;
    }
    value
        .round()
        .clamp(f64::from(caps.min), f64::from(caps.max)) as u32
}

/// Snaps to `min + k * step` and clamps; `max` stays reachable off-grid.
pub fn snap_dpi(value: f64, caps: &DpiCaps) -> u32 {
    let clamped = clamp_dpi(value, caps);
    if caps.step <= 1 || clamped == caps.max {
        return clamped;
    }
    let k = (f64::from(clamped - caps.min) / f64::from(caps.step)).round();
    clamp_dpi(f64::from(caps.min) + k * f64::from(caps.step), caps)
}

/// Whole number from free text; `None` for empty or non-numeric input.
pub fn parse_dpi_input(text: &str) -> Option<u32> {
    let t = text.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse().ok()
}

/// User-facing message, or `None` when the text is acceptable as-is.
pub fn validate_dpi_text(text: &str, caps: &DpiCaps) -> Option<String> {
    let t = text.trim();
    if t.parse::<f64>()
        .is_ok_and(|v| v.is_finite() && v.fract() != 0.0)
    {
        return Some("DPI must be a whole number.".into());
    }
    let Some(v) = parse_dpi_input(t) else {
        return Some("Enter a whole number.".into());
    };
    if v < caps.min {
        return Some(format!("Minimum is {} DPI.", caps.min));
    }
    if v > caps.max {
        return Some(format!("Maximum is {} DPI.", caps.max));
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    pub fn from_index(i: i32) -> Self {
        if i == 1 { Axis::Y } else { Axis::X }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DpiForm {
    pub draft_dpi: Option<Dpi>,
    pub draft_active: Option<u8>,
    /// `None` until the user toggles it: then locked iff X == Y at first sight.
    pub locked: Option<bool>,
    /// Text being typed in the X / Y fields, if any.
    pub text_x: Option<String>,
    pub text_y: Option<String>,
    pub card: CardStatus,
}

impl DpiForm {
    pub fn locked(&self, dpi: Option<Dpi>) -> bool {
        self.locked.unwrap_or(dpi.is_none_or(|d| d.x == d.y))
    }

    pub fn xy_independent(&self, caps: &DpiCaps, dpi: Option<Dpi>) -> bool {
        caps.separate_xy && !self.locked(dpi)
    }

    fn applied(caps: &DpiCaps, dpi: Option<Dpi>) -> Dpi {
        dpi.unwrap_or(Dpi {
            x: caps.min,
            y: caps.min,
        })
    }

    pub fn shown(&self, caps: &DpiCaps, dpi: Option<Dpi>) -> Dpi {
        self.draft_dpi.unwrap_or(Self::applied(caps, dpi))
    }

    pub fn stages_supported(caps: &DpiCaps, stages: Option<&DpiStages>) -> bool {
        caps.max_stages.is_some() && stages.is_some_and(|s| !s.stages.is_empty())
    }

    pub fn active_shown(&self, stages: Option<&DpiStages>) -> Option<u8> {
        self.draft_active.or(stages.map(|s| s.active))
    }

    fn active_changed(&self, stages: Option<&DpiStages>) -> bool {
        self.draft_active
            .is_some_and(|a| Some(a) != stages.map(|s| s.active))
    }

    fn dpi_changed(&self, caps: &DpiCaps, dpi: Option<Dpi>, stages: Option<&DpiStages>) -> bool {
        let Some(draft) = self.draft_dpi else {
            return false;
        };
        let applied = Self::applied(caps, dpi);
        let baseline = if self.active_changed(stages) {
            self.draft_active
                .and_then(|a| stages?.stages.get(usize::from(a).checked_sub(1)?).copied())
                .unwrap_or(applied)
        } else {
            applied
        };
        // With an unreadable DPI any draft is a change.
        dpi.is_none() || draft != baseline
    }

    pub fn dirty(&self, caps: &DpiCaps, dpi: Option<Dpi>, stages: Option<&DpiStages>) -> bool {
        self.active_changed(stages) || self.dpi_changed(caps, dpi, stages)
    }

    pub fn select_stage(&mut self, n: u8, stages: Option<&DpiStages>) {
        let Some(s) = stages.and_then(|s| s.stages.get(usize::from(n).checked_sub(1)?)) else {
            return;
        };
        self.card.touch();
        self.draft_active = Some(n);
        self.draft_dpi = Some(*s);
    }

    /// A slider position: snapped to the grid.
    pub fn slide(&mut self, axis: Axis, value: f64, caps: &DpiCaps, dpi: Option<Dpi>) {
        self.set_axis(axis, snap_dpi(value, caps), caps, dpi);
    }

    pub fn set_axis(&mut self, axis: Axis, v: u32, caps: &DpiCaps, dpi: Option<Dpi>) {
        self.card.touch();
        let shown = self.shown(caps, dpi);
        self.draft_dpi = Some(if !self.xy_independent(caps, dpi) {
            Dpi { x: v, y: v }
        } else {
            match axis {
                Axis::X => Dpi { x: v, ..shown },
                Axis::Y => Dpi { y: v, ..shown },
            }
        });
    }

    fn text_mut(&mut self, axis: Axis) -> &mut Option<String> {
        match axis {
            Axis::X => &mut self.text_x,
            Axis::Y => &mut self.text_y,
        }
    }

    /// Typing: an in-range whole number takes effect at once.
    pub fn text_edited(&mut self, axis: Axis, text: &str, caps: &DpiCaps, dpi: Option<Dpi>) {
        *self.text_mut(axis) = Some(text.to_owned());
        if let Some(n) = parse_dpi_input(text)
            && (caps.min..=caps.max).contains(&n)
        {
            self.set_axis(axis, n, caps, dpi);
        }
    }

    /// Enter or leaving the field: a number is clamped, anything else dropped.
    pub fn text_committed(&mut self, axis: Axis, text: &str, caps: &DpiCaps, dpi: Option<Dpi>) {
        *self.text_mut(axis) = None;
        let t = text.trim();
        if let Some(n) = parse_dpi_input(t) {
            self.set_axis(axis, clamp_dpi(f64::from(n), caps), caps, dpi);
        } else if let Ok(v) = t.parse::<f64>() {
            self.set_axis(axis, clamp_dpi(v, caps), caps, dpi);
        }
    }

    pub fn text_message(&self, axis: Axis, caps: &DpiCaps) -> Option<String> {
        let text = match axis {
            Axis::X => &self.text_x,
            Axis::Y => &self.text_y,
        };
        text.as_deref().and_then(|t| validate_dpi_text(t, caps))
    }

    pub fn set_locked(&mut self, on: bool, caps: &DpiCaps, dpi: Option<Dpi>) {
        self.locked = Some(on);
        let shown = self.shown(caps, dpi);
        if on && shown.x != shown.y {
            self.card.touch();
            self.draft_dpi = Some(Dpi {
                x: shown.x,
                y: shown.x,
            });
        }
    }

    pub fn revert(&mut self) {
        self.draft_dpi = None;
        self.draft_active = None;
        self.text_x = None;
        self.text_y = None;
    }

    /// Writes for Apply: the active stage first, then the DPI.
    pub fn changes(
        &self,
        caps: &DpiCaps,
        dpi: Option<Dpi>,
        stages: Option<&DpiStages>,
    ) -> Vec<SettingChange> {
        let mut out = Vec::new();
        if self.active_changed(stages)
            && let (Some(s), Some(active)) = (stages, self.draft_active)
        {
            out.push(SettingChange::DpiStages {
                stages: DpiStages {
                    active,
                    stages: s.stages.clone(),
                },
            });
        }
        if self.dpi_changed(caps, dpi, stages)
            && let Some(d) = self.draft_dpi
        {
            let next = if self.xy_independent(caps, dpi) {
                d
            } else {
                Dpi { x: d.x, y: d.x }
            };
            out.push(SettingChange::Dpi { dpi: next });
        }
        out
    }
}

// ------------------------------------------------------------ poll rate

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PollForm {
    pub draft: Option<u32>,
    pub card: CardStatus,
}

impl PollForm {
    pub fn shown(&self, current: Option<u32>) -> Option<u32> {
        self.draft.or(current)
    }
    pub fn dirty(&self, current: Option<u32>) -> bool {
        self.draft.is_some_and(|d| Some(d) != current)
    }
    pub fn select(&mut self, hz: u32) {
        self.card.touch();
        self.draft = Some(hz);
    }
    pub fn revert(&mut self) {
        self.draft = None;
    }
    pub fn changes(&self, current: Option<u32>) -> Vec<SettingChange> {
        match self.draft {
            Some(hz) if self.dirty(current) => vec![SettingChange::PollRate { hz }],
            _ => vec![],
        }
    }
}

// ---------------------------------------------------------------- power

/// 30 s steps on long ranges aligned to 30, else 1 s.
pub fn idle_step(r: &RangeU32) -> u32 {
    if r.max - r.min >= 300 && r.min % 30 == 0 && r.max % 30 == 0 {
        30
    } else {
        1
    }
}

/// Snaps a slider position to `step` within the range.
pub fn snap_range(value: f64, r: &RangeU32, step: u32) -> u32 {
    let v = if value.is_finite() { value } else { 0.0 };
    let v = v.round().clamp(f64::from(r.min), f64::from(r.max));
    if step <= 1 {
        return v as u32;
    }
    let k = ((v - f64::from(r.min)) / f64::from(step)).round();
    (f64::from(r.min) + k * f64::from(step)).clamp(f64::from(r.min), f64::from(r.max)) as u32
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PowerForm {
    pub draft_idle: Option<u32>,
    pub draft_threshold: Option<u32>,
    pub card: CardStatus,
}

impl PowerForm {
    pub fn idle_dirty(&self, current: Option<u32>) -> bool {
        self.draft_idle.is_some_and(|d| Some(d) != current)
    }
    pub fn threshold_dirty(&self, current: Option<u32>) -> bool {
        self.draft_threshold.is_some_and(|d| Some(d) != current)
    }
    pub fn dirty(&self, idle: Option<u32>, threshold: Option<u32>) -> bool {
        self.idle_dirty(idle) || self.threshold_dirty(threshold)
    }
    pub fn set_idle(&mut self, v: u32) {
        self.card.touch();
        self.draft_idle = Some(v);
    }
    pub fn set_threshold(&mut self, v: u32) {
        self.card.touch();
        self.draft_threshold = Some(v);
    }
    pub fn revert(&mut self) {
        self.draft_idle = None;
        self.draft_threshold = None;
    }
    pub fn changes(&self, idle: Option<u32>, threshold: Option<u32>) -> Vec<SettingChange> {
        let mut out = Vec::new();
        if let Some(seconds) = self.draft_idle.filter(|_| self.idle_dirty(idle)) {
            out.push(SettingChange::IdleTime { seconds });
        }
        if let Some(percent) = self
            .draft_threshold
            .filter(|_| self.threshold_dirty(threshold))
        {
            out.push(SettingChange::LowBatteryThreshold { percent });
        }
        out
    }
}

/// Checks every change with `tuxrazer_core`'s validation before anything
/// is sent (the app layer checks again).
pub fn validate_all(caps: &Capabilities, changes: &[SettingChange]) -> Result<(), TuxError> {
    changes.iter().try_for_each(|c| validate_change(caps, c))
}

/// Drafts of the Performance cards for the device on screen. Reset when
/// another device is selected.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Forms {
    pub device_id: Option<String>,
    pub dpi: DpiForm,
    pub poll: PollForm,
    pub power: PowerForm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    Dpi,
    Poll,
    Power,
}

impl Forms {
    pub fn card_mut(&mut self, kind: CardKind) -> &mut CardStatus {
        match kind {
            CardKind::Dpi => &mut self.dpi.card,
            CardKind::Poll => &mut self.poll.card,
            CardKind::Power => &mut self.power.card,
        }
    }

    pub fn revert(&mut self, kind: CardKind) {
        match kind {
            CardKind::Dpi => self.dpi.revert(),
            CardKind::Poll => self.poll.revert(),
            CardKind::Power => self.power.revert(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxrazer_core::ErrorKind;

    const CAPS: DpiCaps = DpiCaps {
        min: 100,
        max: 26000,
        step: 50,
        separate_xy: true,
        max_stages: Some(5),
    };

    fn d(x: u32, y: u32) -> Dpi {
        Dpi { x, y }
    }

    fn stages() -> DpiStages {
        DpiStages {
            active: 2,
            stages: vec![d(400, 400), d(800, 800), d(1600, 1600)],
        }
    }

    #[test]
    fn snapping_and_clamping() {
        assert_eq!(clamp_dpi(f64::NAN, &CAPS), 100);
        assert_eq!(clamp_dpi(99999.0, &CAPS), 26000);
        assert_eq!(snap_dpi(824.0, &CAPS), 800);
        assert_eq!(snap_dpi(826.0, &CAPS), 850);
        assert_eq!(snap_dpi(25990.0, &CAPS), 26000);
        let odd = DpiCaps { max: 25999, ..CAPS };
        assert_eq!(snap_dpi(25999.0, &odd), 25999);
    }

    #[test]
    fn text_validation() {
        assert_eq!(parse_dpi_input(" 800 "), Some(800));
        assert_eq!(parse_dpi_input("8e2"), None);
        assert_eq!(parse_dpi_input(""), None);
        assert_eq!(validate_dpi_text("800", &CAPS), None);
        assert_eq!(
            validate_dpi_text("abc", &CAPS).as_deref(),
            Some("Enter a whole number.")
        );
        assert_eq!(
            validate_dpi_text("80.5", &CAPS).as_deref(),
            Some("DPI must be a whole number.")
        );
        assert_eq!(
            validate_dpi_text("50", &CAPS).as_deref(),
            Some("Minimum is 100 DPI.")
        );
        assert_eq!(
            validate_dpi_text("30000", &CAPS).as_deref(),
            Some("Maximum is 26000 DPI.")
        );
    }

    #[test]
    fn locked_slider_moves_both_axes() {
        let mut f = DpiForm::default();
        let cur = Some(d(800, 800));
        assert!(f.locked(cur));
        f.slide(Axis::X, 1210.0, &CAPS, cur);
        assert_eq!(f.draft_dpi, Some(d(1200, 1200)));
        assert!(f.dirty(&CAPS, cur, None));
        assert_eq!(
            f.changes(&CAPS, cur, None),
            vec![SettingChange::Dpi { dpi: d(1200, 1200) }]
        );
        f.revert();
        assert!(!f.dirty(&CAPS, cur, None));
        assert!(f.changes(&CAPS, cur, None).is_empty());
    }

    #[test]
    fn unlocked_axes_are_independent() {
        let cur = Some(d(800, 1600));
        let mut f = DpiForm::default();
        assert!(!f.locked(cur), "X != Y starts unlocked");
        f.set_axis(Axis::Y, 2000, &CAPS, cur);
        assert_eq!(f.draft_dpi, Some(d(800, 2000)));
        assert_eq!(
            f.changes(&CAPS, cur, None),
            vec![SettingChange::Dpi { dpi: d(800, 2000) }]
        );
        // Locking copies X to Y.
        f.set_locked(true, &CAPS, cur);
        assert_eq!(f.draft_dpi, Some(d(800, 800)));
        // Without separate X/Y the lock does not matter.
        let caps = DpiCaps {
            separate_xy: false,
            ..CAPS
        };
        let mut g = DpiForm::default();
        g.set_axis(Axis::X, 900, &caps, cur);
        assert_eq!(
            g.changes(&caps, cur, None),
            vec![SettingChange::Dpi { dpi: d(900, 900) }]
        );
    }

    #[test]
    fn stage_selection_writes_stage_only_when_dpi_matches() {
        let st = stages();
        let cur = Some(d(800, 800));
        let mut f = DpiForm::default();
        assert!(DpiForm::stages_supported(&CAPS, Some(&st)));
        f.select_stage(3, Some(&st));
        assert_eq!(f.active_shown(Some(&st)), Some(3));
        assert!(f.dirty(&CAPS, cur, Some(&st)));
        // The draft DPI equals the stage's own DPI: only the stage is written.
        assert_eq!(
            f.changes(&CAPS, cur, Some(&st)),
            vec![SettingChange::DpiStages {
                stages: DpiStages {
                    active: 3,
                    ..st.clone()
                }
            }]
        );
        // Moving the slider after choosing a stage writes both, stage first.
        f.slide(Axis::X, 1700.0, &CAPS, cur);
        let ch = f.changes(&CAPS, cur, Some(&st));
        assert_eq!(ch.len(), 2);
        assert!(matches!(ch[0], SettingChange::DpiStages { .. }));
        assert_eq!(ch[1], SettingChange::Dpi { dpi: d(1700, 1700) });
        // Choosing the active stage again is not a change.
        let mut g = DpiForm::default();
        g.select_stage(2, Some(&st));
        assert!(!g.dirty(&CAPS, cur, Some(&st)));
        // Out-of-range stage numbers are ignored.
        g.select_stage(9, Some(&st));
        assert_eq!(g.draft_active, Some(2));
    }

    #[test]
    fn unreadable_dpi_makes_any_draft_dirty() {
        let mut f = DpiForm::default();
        assert_eq!(f.shown(&CAPS, None), d(100, 100));
        f.set_axis(Axis::X, 100, &CAPS, None);
        assert!(f.dirty(&CAPS, None, None));
    }

    #[test]
    fn typed_text() {
        let cur = Some(d(800, 800));
        let mut f = DpiForm::default();
        f.text_edited(Axis::X, "5", &CAPS, cur);
        assert_eq!(f.draft_dpi, None, "out of range: not applied while typing");
        assert_eq!(
            f.text_message(Axis::X, &CAPS).as_deref(),
            Some("Minimum is 100 DPI.")
        );
        f.text_committed(Axis::X, "5", &CAPS, cur);
        assert_eq!(f.draft_dpi, Some(d(100, 100)), "clamped on commit");
        assert_eq!(f.text_message(Axis::X, &CAPS), None);
        f.text_edited(Axis::X, "1234", &CAPS, cur);
        assert_eq!(
            f.draft_dpi,
            Some(d(1234, 1234)),
            "typed values are not snapped"
        );
        f.text_committed(Axis::X, "junk", &CAPS, cur);
        assert_eq!(f.draft_dpi, Some(d(1234, 1234)));
    }

    #[test]
    fn card_status_flow() {
        let mut c = CardStatus::default();
        assert_eq!(c.badge(false), "");
        assert_eq!(c.badge(true), "pending");
        c.begin();
        assert_eq!(c.badge(true), "applying");
        c.touch();
        assert!(c.applying(), "touch does not cancel an apply in flight");
        c.settle(Err(TuxError::new(ErrorKind::Timeout, "x")));
        assert_eq!(c.badge(false), "error");
        c.touch();
        assert_eq!(c.badge(false), "");
        c.begin();
        c.settle(Ok(()));
        assert_eq!(c.badge(false), "applied");
    }

    #[test]
    fn poll_and_power() {
        let mut p = PollForm::default();
        p.select(1000);
        assert!(!p.dirty(Some(1000)));
        assert!(p.changes(Some(1000)).is_empty());
        p.select(500);
        assert_eq!(
            p.changes(Some(1000)),
            vec![SettingChange::PollRate { hz: 500 }]
        );

        let r = RangeU32 { min: 60, max: 900 };
        assert_eq!(idle_step(&r), 30);
        assert_eq!(idle_step(&RangeU32 { min: 5, max: 25 }), 1);
        assert_eq!(snap_range(100.0, &r, 30), 90);
        assert_eq!(snap_range(1e9, &r, 30), 900);
        let mut w = PowerForm::default();
        w.set_idle(300);
        w.set_threshold(10);
        assert_eq!(
            w.changes(Some(300), Some(15)),
            vec![SettingChange::LowBatteryThreshold { percent: 10 }]
        );
    }

    #[test]
    fn validation_reuses_core() {
        let caps = Capabilities {
            dpi: Some(CAPS),
            poll_rates: vec![125, 500, 1000],
            ..Default::default()
        };
        assert!(validate_all(&caps, &[SettingChange::PollRate { hz: 1000 }]).is_ok());
        let e = validate_all(&caps, &[SettingChange::PollRate { hz: 333 }]).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid);
    }
}
