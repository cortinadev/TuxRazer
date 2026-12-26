// SPDX-License-Identifier: GPL-3.0-or-later
//! The binding editor's draft (BindingEditor.tsx, ComboEditor.tsx,
//! MacroEditor.tsx, GestureEditor.tsx). Pure.
//!
//! Key recording uses the text of Slint key events, so letters follow the
//! keyboard layout (React records physical keys); keys that cannot be
//! mapped are reported and can be chosen from the list.

use crate::evdev::{evdev_from_slint, key_label, search_keys};
use crate::remap::limits::{COMBO_MAX, MACRO_MAX_STEPS, THRESHOLD_MAX, THRESHOLD_MIN};
use crate::remap::{
    DIRECTIONS, Direction, action_error, default_gesture, gesture_slot, gesture_slot_mut,
    gesture_unavailable_reason, would_disable_both_clicks,
};
use std::collections::HashSet;
use tuxrazer_core::remap::{
    Binding, Gesture, GestureAction, MacroStep, RemapAction, RemapInput, RemapStatus,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Default,
    Keys,
    Macro,
    Disable,
    Gesture,
}

pub const KINDS: [Kind; 5] = [
    Kind::Default,
    Kind::Keys,
    Kind::Macro,
    Kind::Disable,
    Kind::Gesture,
];

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Default => "default",
            Kind::Keys => "keys",
            Kind::Macro => "macro",
            Kind::Disable => "disable",
            Kind::Gesture => "gesture",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        KINDS.into_iter().find(|k| k.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Default => "Default",
            Kind::Keys => "Key or combination",
            Kind::Macro => "Macro",
            Kind::Disable => "Disabled",
            Kind::Gesture => "Gesture",
        }
    }
}

/// A gesture slot: a direction or the click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GSlot {
    Dir(Direction),
    Click,
}

impl GSlot {
    pub fn id(self) -> &'static str {
        match self {
            GSlot::Dir(d) => d.id(),
            GSlot::Click => "click",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            GSlot::Dir(d) => d.label(),
            GSlot::Click => "Click (no swipe)",
        }
    }
}

pub const GSLOTS: [GSlot; 5] = [
    GSlot::Dir(Direction::Up),
    GSlot::Dir(Direction::Down),
    GSlot::Dir(Direction::Left),
    GSlot::Dir(Direction::Right),
    GSlot::Click,
];

/// Which combination an edit is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Keys,
    Step(usize),
    Gesture(GSlot),
}

impl Slot {
    /// Stable id for the Slint models ("keys", "step:2", "gesture:up").
    pub fn id(self) -> String {
        match self {
            Slot::Keys => "keys".into(),
            Slot::Step(i) => format!("step:{i}"),
            Slot::Gesture(g) => format!("gesture:{}", g.id()),
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        if id == "keys" {
            return Some(Slot::Keys);
        }
        if let Some(i) = id.strip_prefix("step:") {
            return i.parse().ok().map(Slot::Step);
        }
        let g = id.strip_prefix("gesture:")?;
        GSLOTS.into_iter().find(|s| s.id() == g).map(Slot::Gesture)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Recording {
    pub pressed: Vec<String>,
    pub held: HashSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picker {
    pub query: String,
    pub choice: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditorState {
    pub input: RemapInput,
    pub kind: Kind,
    pub combo: Vec<String>,
    pub steps: Vec<MacroStep>,
    pub gesture: Gesture,
    /// The combination being recorded and what is held so far.
    pub recording: Option<(Slot, Recording)>,
    pub note: Option<(Slot, String)>,
    /// The one open "Choose from list" picker.
    pub picker: Option<(Slot, Picker)>,
}

impl EditorState {
    pub fn new(input: &RemapInput, action: Option<&RemapAction>) -> Self {
        Self {
            input: input.clone(),
            kind: match action {
                None => Kind::Default,
                Some(RemapAction::Keys { .. }) => Kind::Keys,
                Some(RemapAction::Macro { .. }) => Kind::Macro,
                Some(RemapAction::Disable) => Kind::Disable,
                Some(RemapAction::Gesture { .. }) => Kind::Gesture,
            },
            combo: match action {
                Some(RemapAction::Keys { combo }) => combo.clone(),
                _ => vec![],
            },
            steps: match action {
                Some(RemapAction::Macro { steps }) => steps.clone(),
                _ => vec![MacroStep::Keys { combo: vec![] }],
            },
            gesture: match action {
                Some(RemapAction::Gesture { gesture }) => gesture.clone(),
                _ => default_gesture(),
            },
            recording: None,
            note: None,
            picker: None,
        }
    }

    pub fn title(&self) -> String {
        format!("Remap {}", self.input.label)
    }

    pub fn hint(&self, k: Kind) -> String {
        match k {
            Kind::Default => format!("{} does what it normally does.", self.input.label),
            Kind::Keys => "Send another key, mouse button or shortcut.".into(),
            Kind::Macro => "Send keys, waits and text in order.".into(),
            Kind::Disable => "The input does nothing.".into(),
            Kind::Gesture => "Hold and swipe in four directions, like an MX Master.".into(),
        }
    }

    pub fn disable_why(&self, bindings: &[Binding]) -> Option<&'static str> {
        would_disable_both_clicks(bindings, &self.input.code).then_some(
            "The other main button is already disabled. At least one of left and right must keep working.",
        )
    }

    /// Why a kind cannot be chosen, if it cannot.
    pub fn why(
        &self,
        k: Kind,
        bindings: &[Binding],
        status: Option<&RemapStatus>,
    ) -> Option<String> {
        match k {
            Kind::Disable => self.disable_why(bindings).map(Into::into),
            Kind::Gesture => gesture_unavailable_reason(&self.input, status).map(Into::into),
            _ => None,
        }
    }

    /// An existing choice stays selectable so it can be inspected.
    pub fn set_kind(&mut self, k: Kind, bindings: &[Binding], status: Option<&RemapStatus>) {
        if k != self.kind && self.why(k, bindings, status).is_some() {
            return;
        }
        self.stop_recording();
        self.kind = k;
    }

    pub fn built(&self) -> Option<RemapAction> {
        match self.kind {
            Kind::Default => None,
            Kind::Keys => Some(RemapAction::Keys {
                combo: self.combo.clone(),
            }),
            Kind::Macro => Some(RemapAction::Macro {
                steps: self.steps.clone(),
            }),
            Kind::Disable => Some(RemapAction::Disable),
            Kind::Gesture => Some(RemapAction::Gesture {
                gesture: self.gesture.clone(),
            }),
        }
    }

    /// What blocks Done, if anything.
    pub fn error(&self, bindings: &[Binding], status: Option<&RemapStatus>) -> Option<String> {
        if let Some(e) = self.built().as_ref().and_then(action_error) {
            return Some(e);
        }
        if self.kind == Kind::Disable
            && let Some(w) = self.disable_why(bindings)
        {
            return Some(w.into());
        }
        if self.kind == Kind::Gesture && !self.input.gesture_capable {
            return gesture_unavailable_reason(&self.input, status).map(Into::into);
        }
        None
    }

    // ------------------------------------------------------------ combos

    pub fn combo(&self, slot: Slot) -> Option<&Vec<String>> {
        match slot {
            Slot::Keys => Some(&self.combo),
            Slot::Step(i) => match self.steps.get(i)? {
                MacroStep::Keys { combo } => Some(combo),
                _ => None,
            },
            Slot::Gesture(g) => match self.gslot(g) {
                GestureAction::Keys { combo } => Some(combo),
                _ => None,
            },
        }
    }

    fn combo_mut(&mut self, slot: Slot) -> Option<&mut Vec<String>> {
        match slot {
            Slot::Keys => Some(&mut self.combo),
            Slot::Step(i) => match self.steps.get_mut(i)? {
                MacroStep::Keys { combo } => Some(combo),
                _ => None,
            },
            Slot::Gesture(g) => match self.gslot_mut(g) {
                GestureAction::Keys { combo } => Some(combo),
                _ => None,
            },
        }
    }

    /// The keys shown for a slot (the live ones while recording).
    pub fn shown(&self, slot: Slot) -> Vec<String> {
        match &self.recording {
            Some((s, r)) if *s == slot => r.pressed.clone(),
            _ => self.combo(slot).cloned().unwrap_or_default(),
        }
    }

    pub fn set_combo(&mut self, slot: Slot, combo: Vec<String>) {
        if let Some(c) = self.combo_mut(slot) {
            *c = combo;
        }
    }

    pub fn remove_key(&mut self, slot: Slot, code: &str) {
        if let Some(c) = self.combo_mut(slot) {
            c.retain(|x| x != code);
        }
    }

    pub fn recording_slot(&self) -> Option<Slot> {
        self.recording.as_ref().map(|(s, _)| *s)
    }

    pub fn toggle_recording(&mut self, slot: Slot) {
        if self.recording_slot() == Some(slot) {
            self.stop_recording();
        } else if self.combo(slot).is_some() {
            self.note = None;
            self.recording = Some((slot, Recording::default()));
        }
    }

    pub fn stop_recording(&mut self) {
        self.recording = None;
    }

    /// A key went down while recording (`text` of the Slint event).
    pub fn key_down(&mut self, text: &str, repeat: bool) {
        let Some((slot, rec)) = &mut self.recording else {
            return;
        };
        let slot = *slot;
        if repeat {
            return;
        }
        let Some(code) = evdev_from_slint(text) else {
            self.note = Some((
                slot,
                "That key cannot be recorded. Choose it from the list instead.".into(),
            ));
            return;
        };
        rec.held.insert(code.clone());
        if rec.pressed.contains(&code) {
            return;
        }
        if rec.pressed.len() >= COMBO_MAX {
            self.note = Some((slot, format!("Only the first {COMBO_MAX} keys are kept.")));
            return;
        }
        rec.pressed.push(code);
    }

    /// A key went up; releasing the last one ends the recording.
    pub fn key_up(&mut self, text: &str) {
        let Some((slot, rec)) = &mut self.recording else {
            return;
        };
        let slot = *slot;
        if let Some(code) = evdev_from_slint(text) {
            rec.held.remove(&code);
        }
        if rec.held.is_empty() && !rec.pressed.is_empty() {
            let recorded = std::mem::take(&mut rec.pressed);
            self.recording = None;
            self.note = None;
            self.set_combo(slot, recorded);
        }
    }

    // ------------------------------------------------------------ picker

    pub fn toggle_picker(&mut self, slot: Slot) {
        if self.picker.as_ref().is_some_and(|(s, _)| *s == slot) {
            self.picker = None;
        } else {
            self.picker = Some((slot, Picker::default()));
        }
    }

    /// Picker options for the open picker: (code, label, group).
    pub fn picker_options(&self) -> Vec<(String, String, &'static str)> {
        let Some((slot, p)) = &self.picker else {
            return vec![];
        };
        let exclude = self.combo(*slot).cloned().unwrap_or_default();
        let mut opts: Vec<_> = search_keys(&p.query)
            .into_iter()
            .filter(|o| !exclude.contains(&o.code))
            .collect();
        let order = |g: &str| crate::evdev::GROUP_ORDER.iter().position(|x| *x == g);
        opts.sort_by_key(|o| order(o.group));
        opts.into_iter()
            .map(|o| (o.code.clone(), o.label.clone(), o.group))
            .collect()
    }

    pub fn picker_selected(&self) -> Option<String> {
        let opts = self.picker_options();
        let (_, p) = self.picker.as_ref()?;
        p.choice
            .as_ref()
            .filter(|c| opts.iter().any(|o| &o.0 == *c))
            .cloned()
            .or_else(|| opts.first().map(|o| o.0.clone()))
    }

    pub fn picker_query(&mut self, q: &str) {
        if let Some((_, p)) = &mut self.picker {
            p.query = q.to_owned();
        }
    }

    pub fn picker_choose(&mut self, code: &str) {
        if let Some((_, p)) = &mut self.picker {
            p.choice = Some(code.to_owned());
        }
    }

    pub fn picker_add(&mut self) {
        let Some(slot) = self.picker.as_ref().map(|(s, _)| *s) else {
            return;
        };
        let Some(code) = self.picker_selected() else {
            return;
        };
        if self.recording.is_some() {
            return;
        }
        if let Some(c) = self.combo_mut(slot)
            && c.len() < COMBO_MAX
        {
            c.push(code);
            if let Some((_, p)) = &mut self.picker {
                p.choice = None;
            }
        }
    }

    // ------------------------------------------------------------- macro

    fn steps_changed(&mut self) {
        // Slots are positional: drop recording and the picker.
        self.recording = None;
        self.picker = self
            .picker
            .take()
            .filter(|(s, _)| !matches!(s, Slot::Step(_)));
        self.note = self
            .note
            .take()
            .filter(|(s, _)| !matches!(s, Slot::Step(_)));
    }

    pub fn add_step(&mut self, kind: &str) {
        if self.steps.len() >= MACRO_MAX_STEPS {
            return;
        }
        self.steps.push(match kind {
            "wait" => MacroStep::WaitMs { ms: 100 },
            "text" => MacroStep::Text {
                text: String::new(),
            },
            _ => MacroStep::Keys { combo: vec![] },
        });
    }

    pub fn remove_step(&mut self, i: usize) {
        if i < self.steps.len() {
            self.steps.remove(i);
            self.steps_changed();
        }
    }

    pub fn move_step(&mut self, i: usize, up: bool) {
        let j = if up { i.checked_sub(1) } else { Some(i + 1) };
        if let Some(j) = j
            && j < self.steps.len()
            && i < self.steps.len()
        {
            self.steps.swap(i, j);
            self.steps_changed();
        }
    }

    pub fn set_wait(&mut self, i: usize, text: &str) {
        if let Some(MacroStep::WaitMs { ms }) = self.steps.get_mut(i) {
            // Out-of-range values stay visible as errors; garbage reads as 0.
            *ms = text
                .trim()
                .parse::<f64>()
                .map_or(0, |v| v.round().clamp(0.0, 1e9) as u32);
        }
    }

    pub fn set_text(&mut self, i: usize, text: &str) {
        if let Some(MacroStep::Text { text: t }) = self.steps.get_mut(i) {
            *t = text
                .chars()
                .take(crate::remap::limits::TEXT_MAX_CHARS)
                .collect();
        }
    }

    // ----------------------------------------------------------- gesture

    pub fn gslot(&self, g: GSlot) -> &GestureAction {
        match g {
            GSlot::Dir(d) => gesture_slot(&self.gesture, d),
            GSlot::Click => &self.gesture.click,
        }
    }

    fn gslot_mut(&mut self, g: GSlot) -> &mut GestureAction {
        match g {
            GSlot::Dir(d) => gesture_slot_mut(&mut self.gesture, d),
            GSlot::Click => &mut self.gesture.click,
        }
    }

    /// "keys", "nothing" or (click only) "original".
    pub fn set_gesture_kind(&mut self, g: GSlot, kind: &str) {
        let next = match kind {
            "keys" => GestureAction::Keys { combo: vec![] },
            "nothing" => GestureAction::Nothing,
            "original" if g == GSlot::Click => GestureAction::Original,
            _ => return,
        };
        if std::mem::discriminant(self.gslot(g)) == std::mem::discriminant(&next) {
            return;
        }
        if self.recording_slot() == Some(Slot::Gesture(g)) {
            self.recording = None;
        }
        *self.gslot_mut(g) = next;
    }

    pub fn set_threshold(&mut self, v: f64) {
        self.gesture.threshold =
            (v.round() as i64).clamp(i64::from(THRESHOLD_MIN), i64::from(THRESHOLD_MAX)) as u32;
    }
}

pub fn gesture_kind_id(a: &GestureAction) -> &'static str {
    match a {
        GestureAction::Original => "original",
        GestureAction::Keys { .. } => "keys",
        GestureAction::Nothing => "nothing",
    }
}

/// Short text for the gesture cross.
pub fn gesture_short(a: &GestureAction) -> String {
    match a {
        GestureAction::Keys { combo } if combo.is_empty() => "—".into(),
        GestureAction::Keys { combo } => crate::evdev::combo_label(combo),
        GestureAction::Nothing => "nothing".into(),
        GestureAction::Original => "click".into(),
    }
}

pub fn step_kind_label(s: &MacroStep) -> &'static str {
    match s {
        MacroStep::Keys { .. } => "Keys",
        MacroStep::WaitMs { .. } => "Wait",
        MacroStep::Text { .. } => "Type text",
    }
}

pub fn step_describe(s: &MacroStep) -> String {
    match s {
        MacroStep::Keys { combo } => crate::evdev::combo_label(combo),
        MacroStep::WaitMs { ms } => format!("{ms} ms"),
        MacroStep::Text { text } if text.is_empty() => "(empty)".into(),
        MacroStep::Text { text } => format!("“{text}”"),
    }
}

/// Accessible name of a key's remove button.
pub fn remove_label(code: &str) -> String {
    format!("Remove {}", key_label(code))
}

/// DIRECTIONS re-exported for the view.
pub fn directions() -> [Direction; 4] {
    DIRECTIONS
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxrazer_core::remap::InputKind;

    fn side() -> RemapInput {
        RemapInput {
            code: "BTN_SIDE".into(),
            kind: InputKind::MouseButton,
            label: "Back".into(),
            gesture_capable: true,
            requires_driver_mode: false,
        }
    }

    fn running() -> RemapStatus {
        RemapStatus {
            installed: true,
            daemon_running: true,
            version: None,
            gestures_supported: true,
            detail: None,
        }
    }

    #[test]
    fn starts_from_the_binding_and_builds_actions() {
        let e = EditorState::new(&side(), None);
        assert_eq!(e.kind, Kind::Default);
        assert_eq!(e.built(), None);
        assert_eq!(e.error(&[], None), None);
        let a = RemapAction::Keys {
            combo: vec!["KEY_A".into()],
        };
        let mut e = EditorState::new(&side(), Some(&a));
        assert_eq!(e.kind, Kind::Keys);
        assert_eq!(e.built(), Some(a));
        e.set_kind(Kind::Macro, &[], None);
        assert_eq!(
            e.error(&[], None).as_deref(),
            Some("Step 1: Choose at least one key.")
        );
        e.set_kind(Kind::Disable, &[], None);
        assert_eq!(e.built(), Some(RemapAction::Disable));
    }

    #[test]
    fn records_a_combination_on_release() {
        let mut e = EditorState::new(&side(), None);
        e.set_kind(Kind::Keys, &[], None);
        e.toggle_recording(Slot::Keys);
        e.key_down("\u{11}", false); // Control
        e.key_down("c", false);
        e.key_down("c", true);
        assert_eq!(e.shown(Slot::Keys), ["KEY_LEFTCTRL", "KEY_C"]);
        assert!(e.combo.is_empty(), "kept only when released");
        e.key_up("c");
        assert!(e.recording.is_some());
        e.key_up("\u{11}");
        assert!(e.recording.is_none());
        assert_eq!(e.combo, ["KEY_LEFTCTRL", "KEY_C"]);
        assert_eq!(e.error(&[], None), None);
        // Unknown keys leave a note.
        e.toggle_recording(Slot::Keys);
        e.key_down("\u{1F600}", false);
        assert!(e.note.is_some());
        e.toggle_recording(Slot::Keys);
        assert!(e.recording.is_none());
    }

    #[test]
    fn picker_adds_and_excludes_chosen_keys() {
        let mut e = EditorState::new(&side(), None);
        e.toggle_picker(Slot::Keys);
        e.picker_query("f13");
        assert_eq!(e.picker_selected().as_deref(), Some("KEY_F13"));
        e.picker_add();
        assert_eq!(e.combo, ["KEY_F13"]);
        assert!(e.picker_options().iter().all(|o| o.0 != "KEY_F13"));
        e.remove_key(Slot::Keys, "KEY_F13");
        assert!(e.combo.is_empty());
    }

    #[test]
    fn macro_steps_edit_and_reorder() {
        let mut e = EditorState::new(&side(), None);
        e.set_kind(Kind::Macro, &[], None);
        e.set_combo(Slot::Step(0), vec!["KEY_A".into()]);
        e.add_step("wait");
        e.add_step("text");
        e.set_wait(1, "250");
        e.set_text(2, "hola");
        assert_eq!(e.steps[1], MacroStep::WaitMs { ms: 250 });
        e.move_step(2, true);
        assert!(matches!(e.steps[1], MacroStep::Text { .. }));
        e.set_wait(2, "99999");
        assert!(e.error(&[], None).unwrap().starts_with("Step 3"));
        e.remove_step(2);
        assert_eq!(e.error(&[], None), None);
        assert_eq!(step_describe(&e.steps[1]), "“hola”");
    }

    #[test]
    fn gestures_need_a_capable_button() {
        let mut e = EditorState::new(&side(), None);
        e.set_kind(Kind::Gesture, &[], Some(&running()));
        assert_eq!(e.kind, Kind::Gesture);
        assert_eq!(e.error(&[], Some(&running())), None);
        e.set_gesture_kind(GSlot::Dir(Direction::Up), "nothing");
        e.set_gesture_kind(GSlot::Click, "keys");
        assert!(e.error(&[], None).unwrap().starts_with("Click:"));
        e.set_threshold(5000.0);
        assert_eq!(e.gesture.threshold, THRESHOLD_MAX);
        let left = RemapInput {
            code: "BTN_LEFT".into(),
            gesture_capable: false,
            ..side()
        };
        let mut e = EditorState::new(&left, None);
        e.set_kind(Kind::Gesture, &[], Some(&running()));
        assert_eq!(e.kind, Kind::Default, "unavailable kinds cannot be picked");
        let right_off = [Binding {
            input: "BTN_RIGHT".into(),
            action: RemapAction::Disable,
        }];
        assert!(e.why(Kind::Disable, &right_off, None).is_some());
    }

    #[test]
    fn slot_ids_round_trip() {
        for s in [
            Slot::Keys,
            Slot::Step(3),
            Slot::Gesture(GSlot::Click),
            Slot::Gesture(GSlot::Dir(Direction::Left)),
        ] {
            assert_eq!(Slot::from_id(&s.id()), Some(s));
        }
        assert_eq!(Slot::from_id("nope"), None);
    }
}
