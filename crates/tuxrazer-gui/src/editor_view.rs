// SPDX-License-Identifier: GPL-3.0-or-later
//! View model of the binding editor and the Hyprland helper. Pure.

use crate::evdev::short_key_label;
use crate::remap::limits::{
    COMBO_MAX, MACRO_MAX_STEPS, MACRO_MAX_TASKS, TEXT_MAX_CHARS, THRESHOLD_SLIDER_MAX, WAIT_MAX_MS,
};
use crate::remap::{
    DPI_TIMING_NOTE, DRIVER_MODE_NOTE, HYPR_PRESETS, HyprFormat, combo_error, hyprland_line,
    hyprland_suggestions, hyprland_warnings, macro_length_warning, macro_task_estimate, step_error,
};
use crate::remap_edit::*;
use crate::remap_state::ButtonsState;
use crate::ui::{
    ComboView, EditorView, GSlotView, HyprLine, HyprView, HyprWarn, KeyCap, KindOption, PickOption,
    StepView,
};
use slint::SharedString;
use tuxrazer_core::remap::MacroStep;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EditorViewData {
    pub view: EditorView,
    pub kinds: Vec<KindOption>,
    pub keycaps: Vec<KeyCap>,
    pub steps: Vec<StepView>,
    pub gslots: Vec<GSlotView>,
    pub picker: Vec<PickOption>,
    pub hypr: HyprView,
    pub hypr_lines: Vec<HyprLine>,
    pub hypr_warnings: Vec<HyprWarn>,
}

fn combo_view(e: &EditorState, slot: Slot, label: String, out: &mut Vec<KeyCap>) -> ComboView {
    let shown = e.shown(slot);
    let combo = e.combo(slot).cloned().unwrap_or_default();
    let id = slot.id();
    for code in &shown {
        out.push(KeyCap {
            slot: id.clone().into(),
            code: code.clone().into(),
            short: short_key_label(code).into(),
            remove_label: remove_label(code).into(),
        });
    }
    let recording = e.recording_slot() == Some(slot);
    ComboView {
        slot: id.into(),
        label: label.into(),
        recording,
        note: e
            .note
            .as_ref()
            .filter(|(s, _)| *s == slot)
            .map(|(_, n)| n.clone())
            .unwrap_or_default()
            .into(),
        // The Keys combination shows its error in the footer.
        error: if slot != Slot::Keys && !combo.is_empty() {
            combo_error(&combo).unwrap_or_default().into()
        } else {
            SharedString::new()
        },
        has_keys: !shown.is_empty(),
        can_add: combo.len() < COMBO_MAX && !recording,
        picker_open: e.picker.as_ref().is_some_and(|(s, _)| *s == slot),
    }
}

pub fn build(b: &ButtonsState) -> EditorViewData {
    let mut out = EditorViewData::default();
    hypr(b, &mut out);
    let Some(e) = &b.editor else {
        return out;
    };
    let bindings = b
        .draft
        .as_ref()
        .map(|d| d.bindings.as_slice())
        .unwrap_or_default();
    let status = b.status.as_ref();
    let error = e.error(bindings, status);
    let mut keycaps = Vec::new();
    let v = &mut out.view;
    v.open = true;
    v.title = e.title().into();
    v.code = e.input.code.clone().into();
    v.dpi_notes = e.input.requires_driver_mode;
    v.dpi_timing = DPI_TIMING_NOTE.into();
    v.driver_note = DRIVER_MODE_NOTE.into();
    v.kind = e.kind.id().into();
    v.can_done = error.is_none();
    v.error = error.unwrap_or_default().into();
    v.button_label = e.input.label.clone().into();
    out.kinds = KINDS
        .iter()
        .map(|k| {
            let why = e.why(*k, bindings, status);
            KindOption {
                id: k.id().into(),
                label: k.label().into(),
                hint: e.hint(*k).into(),
                enabled: why.is_none() || e.kind == *k,
                why: why.unwrap_or_default().into(),
                checked: e.kind == *k,
            }
        })
        .collect();
    match e.kind {
        Kind::Keys => v.keys = combo_view(e, Slot::Keys, "Keys to send".into(), &mut keycaps),
        Kind::Macro => {
            v.macro_hint = format!(
                "Steps run in order when the button is pressed. Up to {MACRO_MAX_STEPS} steps; waits up to {WAIT_MAX_MS} ms; text up to {TEXT_MAX_CHARS} characters, typed with your keyboard layout."
            )
            .into();
            v.macro_warning = macro_length_warning(&e.steps).unwrap_or_default().into();
            let tasks = macro_task_estimate(&e.steps);
            if tasks * 4 > MACRO_MAX_TASKS * 3 {
                v.macro_tasks =
                    format!("About {tasks} of {MACRO_MAX_TASKS} key presses and waits used.")
                        .into();
            }
            v.macro_full = e.steps.len() >= MACRO_MAX_STEPS;
            let n = e.steps.len();
            for (i, s) in e.steps.iter().enumerate() {
                let combo = match s {
                    MacroStep::Keys { .. } => combo_view(
                        e,
                        Slot::Step(i),
                        format!("Step {} keys", i + 1),
                        &mut keycaps,
                    ),
                    _ => ComboView::default(),
                };
                out.steps.push(StepView {
                    index: i as i32,
                    kind: match s {
                        MacroStep::Keys { .. } => "keys",
                        MacroStep::WaitMs { .. } => "wait",
                        MacroStep::Text { .. } => "text",
                    }
                    .into(),
                    kind_label: step_kind_label(s).into(),
                    desc: step_describe(s).into(),
                    ms: match s {
                        MacroStep::WaitMs { ms } => ms.to_string().into(),
                        _ => SharedString::new(),
                    },
                    text: match s {
                        MacroStep::Text { text } => text.clone().into(),
                        _ => SharedString::new(),
                    },
                    error: step_error(s).unwrap_or_default().into(),
                    first: i == 0,
                    last: i + 1 == n,
                    combo,
                });
            }
        }
        Kind::Gesture => {
            let g = &e.gesture;
            v.threshold = g.threshold as f32;
            v.threshold_max = THRESHOLD_SLIDER_MAX.max(g.threshold) as f32;
            v.threshold_text = format!("{} counts", g.threshold).into();
            v.up = gesture_short(e.gslot(GSLOTS[0])).into();
            v.down = gesture_short(e.gslot(GSLOTS[1])).into();
            v.left = gesture_short(e.gslot(GSLOTS[2])).into();
            v.right = gesture_short(e.gslot(GSLOTS[3])).into();
            for s in GSLOTS {
                let a = e.gslot(s);
                let combo = if gesture_kind_id(a) == "keys" {
                    combo_view(
                        e,
                        Slot::Gesture(s),
                        format!("{} keys", s.title()),
                        &mut keycaps,
                    )
                } else {
                    ComboView::default()
                };
                out.gslots.push(GSlotView {
                    id: s.id().into(),
                    title: s.title().into(),
                    kind: gesture_kind_id(a).into(),
                    click: s == GSlot::Click,
                    combo,
                });
            }
        }
        Kind::Default | Kind::Disable => {}
    }
    out.keycaps = keycaps;
    if let Some((_, p)) = &e.picker {
        v.picker_query = p.query.clone().into();
        let selected = e.picker_selected();
        v.picker_can_add = selected.is_some();
        let mut group = "";
        for (code, label, g) in e.picker_options() {
            if g != group {
                group = g;
                out.picker.push(PickOption {
                    code: SharedString::new(),
                    label: g.into(),
                    header: true,
                    selected: false,
                });
            }
            out.picker.push(PickOption {
                selected: selected.as_deref() == Some(code.as_str()),
                code: code.into(),
                label: label.into(),
                header: false,
            });
        }
    }
    out
}

fn hypr(b: &ButtonsState, out: &mut EditorViewData) {
    let Some(d) = &b.draft else { return };
    let inputs = b.inputs();
    let format = if b.hypr_conf {
        HyprFormat::Conf
    } else {
        HyprFormat::Lua
    };
    let suggestions = hyprland_suggestions(&d.bindings, inputs, format);
    let warnings = hyprland_warnings(&d.bindings, inputs);
    if suggestions.is_empty() && warnings.is_empty() {
        return;
    }
    out.hypr_lines = suggestions
        .iter()
        .map(|s| HyprLine {
            key: s.key.clone().into(),
            source: s.source.clone().into(),
            line: b.hypr_edits.get(&s.key).unwrap_or(&s.line).clone().into(),
        })
        .collect();
    out.hypr_warnings = warnings
        .into_iter()
        .map(|w| HyprWarn {
            source: w.source.into(),
            message: w.message.into(),
        })
        .collect();
    out.hypr = HyprView {
        shown: true,
        file: format.file().into(),
        conf: b.hypr_conf,
        all: out
            .hypr_lines
            .iter()
            .map(|l| l.line.as_str())
            .collect::<Vec<_>>()
            .join("\n")
            .into(),
        copied: b.hypr_copied.clone().unwrap_or_default().into(),
    };
}

/// The line a preset makes for suggestion `key`.
pub fn hypr_preset_line(b: &ButtonsState, key: &str, index: usize) -> Option<String> {
    let d = b.draft.as_ref()?;
    let format = if b.hypr_conf {
        HyprFormat::Conf
    } else {
        HyprFormat::Lua
    };
    let s = hyprland_suggestions(&d.bindings, b.inputs(), format)
        .into_iter()
        .find(|s| s.key == key)?;
    let (action, _) = HYPR_PRESETS.get(index)?;
    Some(hyprland_line(format, &s.keys, *action))
}

pub fn hypr_preset_labels() -> Vec<SharedString> {
    HYPR_PRESETS
        .iter()
        .map(|(_, l)| SharedString::from(*l))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remap_state::tests::loaded;
    use tuxrazer_core::remap::RemapAction;

    #[test]
    fn editor_view_lists_kinds_and_keys() {
        let mut b = loaded();
        b.edit("BTN_SIDE");
        let v = build(&b);
        assert!(v.view.open);
        assert_eq!(v.view.title, "Remap Back");
        assert_eq!(v.view.kind, "keys");
        assert_eq!(v.kinds.len(), 5);
        assert!(v.kinds.iter().any(|k| k.checked && k.id == "keys"));
        assert_eq!(
            v.keycaps
                .iter()
                .map(|k| k.short.as_str())
                .collect::<Vec<_>>(),
            ["Ctrl", "C"]
        );
        assert!(v.view.can_done);
    }

    #[test]
    fn hyprland_lines_follow_format_and_edits() {
        let mut b = loaded();
        let v = build(&b);
        assert!(v.hypr.shown);
        assert_eq!(v.hypr_lines.len(), 1);
        assert!(
            v.hypr_lines[0].line.starts_with("hl.bind(\"CTRL + C\""),
            "{}",
            v.hypr_lines[0].line
        );
        b.hypr_conf = true;
        let key = build(&b).hypr_lines[0].key.to_string();
        let line = hypr_preset_line(&b, &key, 0).unwrap();
        assert_eq!(line, "bind = CTRL, C, workspace, e+1");
        b.hypr_edits.insert(key, line.clone());
        assert_eq!(build(&b).hypr_lines[0].line, line.as_str());
        b.set_action("BTN_SIDE", Some(RemapAction::Disable));
        assert!(!build(&b).hypr.shown);
    }
}
