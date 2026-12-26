// SPDX-License-Identifier: GPL-3.0-or-later
//! Binding editor and Hyprland helper callbacks and models. Edits stay in
//! the draft profile until Save or Save and apply.

use crate::controller::{Controller, render_now, sync_rows};
use crate::editor_view::{self, EditorViewData};
use crate::remap_edit::{EditorState, GSLOTS, Kind, Slot};
use crate::remap_state::ButtonsState;
use crate::ui::*;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

impl Controller {
    /// Runs `f` on the open editor with the draft's bindings and status.
    fn with_editor(&self, f: impl FnOnce(&mut EditorState, &ButtonsState)) {
        let mut s = self.state();
        let b = &mut s.buttons;
        if let Some(mut e) = b.editor.take() {
            f(&mut e, b);
            b.editor = Some(e);
        }
    }

    pub fn editor_kind(&self, id: &str) {
        if let Some(k) = Kind::from_id(id) {
            self.with_editor(|e, b| {
                let bindings = b
                    .draft
                    .as_ref()
                    .map(|d| d.bindings.clone())
                    .unwrap_or_default();
                e.set_kind(k, &bindings, b.status.as_ref());
            });
        }
    }

    pub fn editor_done(&self) {
        let mut s = self.state();
        let b = &mut s.buttons;
        let Some(e) = &b.editor else { return };
        let bindings = b
            .draft
            .as_ref()
            .map(|d| d.bindings.clone())
            .unwrap_or_default();
        if e.error(&bindings, b.status.as_ref()).is_some() {
            return;
        }
        let (code, action) = (e.input.code.clone(), e.built());
        b.set_action(&code, action);
        b.close_editor();
    }

    pub fn editor_cancel(&self) {
        self.state().buttons.close_editor();
    }

    fn with_slot(&self, slot: &str, f: impl FnOnce(&mut EditorState, Slot)) {
        if let Some(slot) = Slot::from_id(slot) {
            self.with_editor(|e, _| f(e, slot));
        }
    }
}

// ------------------------------------------------------------------ models

pub struct EditorModels {
    kinds: Rc<VecModel<KindOption>>,
    keycaps: Rc<VecModel<KeyCap>>,
    steps: Rc<VecModel<StepView>>,
    gslots: Rc<VecModel<GSlotView>>,
    picker: Rc<VecModel<PickOption>>,
    hypr_lines: Rc<VecModel<HyprLine>>,
    hypr_warnings: Rc<VecModel<HyprWarn>>,
    last: RefCell<Option<EditorViewData>>,
}

impl EditorModels {
    pub fn new(ui: &AppWindow) -> Self {
        let m = Self {
            kinds: Rc::default(),
            keycaps: Rc::default(),
            steps: Rc::default(),
            gslots: Rc::default(),
            picker: Rc::default(),
            hypr_lines: Rc::default(),
            hypr_warnings: Rc::default(),
            last: RefCell::default(),
        };
        let g = ui.global::<RemapEditor>();
        g.set_kinds(ModelRc::from(m.kinds.clone()));
        g.set_keycaps(ModelRc::from(m.keycaps.clone()));
        g.set_steps(ModelRc::from(m.steps.clone()));
        g.set_gslots(ModelRc::from(m.gslots.clone()));
        g.set_picker(ModelRc::from(m.picker.clone()));
        g.set_hypr_lines(ModelRc::from(m.hypr_lines.clone()));
        g.set_hypr_warnings(ModelRc::from(m.hypr_warnings.clone()));
        g.set_hypr_presets(ModelRc::new(VecModel::from(
            editor_view::hypr_preset_labels(),
        )));
        m
    }

    pub fn render(&self, ui: &AppWindow, ctrl: &Arc<Controller>) {
        let v = editor_view::build(&ctrl.state().buttons);
        let mut last = self.last.borrow_mut();
        if last.as_ref() == Some(&v) {
            return;
        }
        let g = ui.global::<RemapEditor>();
        let old = last.take().unwrap_or_default();
        if old.view != v.view {
            g.set_view(v.view.clone());
        }
        if old.hypr != v.hypr {
            g.set_hypr(v.hypr.clone());
        }
        sync_rows(&self.kinds, &v.kinds);
        sync_rows(&self.keycaps, &v.keycaps);
        sync_rows(&self.steps, &v.steps);
        sync_rows(&self.gslots, &v.gslots);
        sync_rows(&self.picker, &v.picker);
        sync_rows(&self.hypr_lines, &v.hypr_lines);
        sync_rows(&self.hypr_warnings, &v.hypr_warnings);
        *last = Some(v);
    }
}

/// Wires the editor and Hyprland helper callbacks.
pub fn wire(ui: &AppWindow, ctrl: &Arc<Controller>) {
    let g = ui.global::<RemapEditor>();
    macro_rules! on {
        ($setter:ident, |$c:ident $(, $arg:ident : $t:ty)*| $body:expr) => {{
            let $c = ctrl.clone();
            g.$setter(move |$($arg: $t),*| {
                $body;
                render_now();
            });
        }};
    }
    type S = SharedString;
    on!(on_kind, |c, id: S| c.editor_kind(&id));
    on!(on_done, |c| c.editor_done());
    on!(on_cancel, |c| c.editor_cancel());
    on!(on_rec_toggle, |c, slot: S| c
        .with_slot(&slot, |e, s| e.toggle_recording(s)));
    on!(on_rec_key, |c, text: S, down: bool, repeat: bool| c
        .with_editor(|e, _| {
            if down {
                e.key_down(&text, repeat);
            } else {
                e.key_up(&text);
            }
        }));
    on!(on_rec_blur, |c| c.with_editor(|e, _| e.stop_recording()));
    on!(on_key_remove, |c, slot: S, code: S| c
        .with_slot(&slot, |e, s| e.remove_key(s, &code)));
    on!(on_combo_clear, |c, slot: S| c
        .with_slot(&slot, |e, s| e.set_combo(s, vec![])));
    on!(on_picker_toggle, |c, slot: S| c
        .with_slot(&slot, |e, s| e.toggle_picker(s)));
    on!(on_picker_query, |c, q: S| c
        .with_editor(|e, _| e.picker_query(&q)));
    on!(on_picker_choose, |c, code: S| c
        .with_editor(|e, _| e.picker_choose(&code)));
    on!(on_picker_add, |c| c.with_editor(|e, _| e.picker_add()));
    on!(on_step_add, |c, k: S| c.with_editor(|e, _| e.add_step(&k)));
    on!(on_step_remove, |c, i: i32| c.with_editor(|e, _| {
        if let Ok(i) = usize::try_from(i) {
            e.remove_step(i);
        }
    }));
    on!(on_step_move, |c, i: i32, up: bool| c.with_editor(|e, _| {
        if let Ok(i) = usize::try_from(i) {
            e.move_step(i, up);
        }
    }));
    on!(on_step_wait, |c, i: i32, t: S| c.with_editor(|e, _| {
        if let Ok(i) = usize::try_from(i) {
            e.set_wait(i, &t);
        }
    }));
    on!(on_step_text, |c, i: i32, t: S| c.with_editor(|e, _| {
        if let Ok(i) = usize::try_from(i) {
            e.set_text(i, &t);
        }
    }));
    on!(on_gkind, |c, slot: S, k: S| c.with_editor(|e, _| {
        if let Some(s) = GSLOTS.into_iter().find(|s| s.id() == slot.as_str()) {
            e.set_gesture_kind(s, &k);
        }
    }));
    on!(on_threshold, |c, v: f32| c
        .with_editor(|e, _| e.set_threshold(f64::from(v))));
    on!(on_hypr_format, |c, conf: bool| {
        let mut s = c.state();
        if s.buttons.hypr_conf != conf {
            s.buttons.hypr_conf = conf;
            // Edited lines are in the other syntax: start again.
            s.buttons.hypr_edits.clear();
            s.buttons.hypr_copied = None;
        }
    });
    on!(on_hypr_edit, |c, key: S, t: S| {
        let mut s = c.state();
        s.buttons.hypr_edits.insert(key.to_string(), t.to_string());
        s.buttons.hypr_copied = None;
    });
    on!(on_hypr_preset, |c, key: S, i: i32| {
        let mut s = c.state();
        let line = usize::try_from(i)
            .ok()
            .and_then(|i| editor_view::hypr_preset_line(&s.buttons, &key, i));
        if let Some(line) = line {
            s.buttons.hypr_edits.insert(key.to_string(), line);
        }
    });
    on!(on_hypr_copied, |c, key: S| c.state().buttons.hypr_copied =
        Some(key.to_string()));
}
