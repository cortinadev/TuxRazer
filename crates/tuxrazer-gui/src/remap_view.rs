// SPDX-License-Identifier: GPL-3.0-or-later
//! The Buttons tab's view model (ButtonsSection.tsx, InputList.tsx,
//! RemapStatusBanner.tsx, ProfileBar.tsx). Pure.

use crate::art::{
    CalloutLayout, DIAGRAM_W, MOUSE_SPOTS, MOUSE_VIEWBOX, Rect, Side, diagram_geometry,
    is_mouse_diagram_input, layout_callouts, photo_calibration_for,
};
use crate::format::{error_message, error_title};
use crate::remap::{Tone, action_summary, injection_label};
use crate::state::AppState;
use crate::ui::{ButtonsView, CalloutRow, DockedLink, InputRowView, Leader};
use slint::SharedString;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ButtonsViewData {
    pub view: ButtonsView,
    pub profiles: Vec<SharedString>,
    pub callouts: Vec<CalloutRow>,
    pub leaders: Vec<Leader>,
    pub keys: Vec<InputRowView>,
    pub issues: Vec<SharedString>,
    pub docked: Vec<DockedLink>,
}

fn tone(t: Tone) -> &'static str {
    match t {
        Tone::Ok => "ok",
        Tone::Fail => "fail",
        Tone::Pending => "pending",
        Tone::Idle => "idle",
    }
}

fn version_suffix(v: Option<&str>) -> String {
    v.map(|v| format!(" {v}")).unwrap_or_default()
}

/// RemapStatusBanner: (tone, title, body, detail); tone "ok" is one line.
pub fn status_banner(
    status: &tuxrazer_core::remap::RemapStatus,
    group: Option<&str>,
) -> (&'static str, String, String, String) {
    let detail = status.detail.clone().unwrap_or_default();
    let v = version_suffix(status.version.as_deref());
    if !status.installed {
        return (
            "fail",
            "input-remapper is not installed".into(),
            "TuxRazer remaps buttons and keys through input-remapper, a system service that captures the device and sends your remapped input. You can still create and save profiles here; applying them needs input-remapper installed and running. Diagnostics shows how to install it for your distribution.".into(),
            detail,
        );
    }
    if !status.daemon_running {
        return (
            "warn",
            "input-remapper is not running".into(),
            "input-remapper is installed, but its service is not running, so remaps cannot be applied. Diagnostics shows the command to start it; then press Check again.".into(),
            detail,
        );
    }
    if group.is_none() {
        return (
            "warn",
            "input-remapper does not see this device".into(),
            "The service is running but did not list this device. Reconnect it or restart input-remapper, then check again.".into(),
            String::new(),
        );
    }
    if !status.gestures_supported {
        return (
            "info",
            "Gestures are unavailable".into(),
            format!(
                "input-remapper{v} is running, but this build has no gesture support. Keys, combinations, macros and disabling work; gestures cannot be applied."
            ),
            detail,
        );
    }
    (
        "ok",
        format!("input-remapper{v} is running · gestures supported"),
        String::new(),
        String::new(),
    )
}

fn row(
    b: &crate::remap_state::ButtonsState,
    changed: &std::collections::HashSet<String>,
    i: &tuxrazer_core::remap::RemapInput,
) -> InputRowView {
    let action = b.binding(&i.code);
    InputRowView {
        code: i.code.clone().into(),
        label: i.label.clone().into(),
        summary: action
            .map_or_else(|| "Default".into(), action_summary)
            .into(),
        bound: action.is_some(),
        changed: changed.contains(&i.code),
    }
}

/// The open confirmation or name dialog, if any.
fn dialogs(b: &crate::remap_state::ButtonsState, v: &mut ButtonsView) {
    use crate::remap_state::{Confirm, Naming};
    let draft_name = b.draft.as_ref().map(|d| d.name.clone()).unwrap_or_default();
    let (title, body, confirm, danger) = match &b.confirm {
        Some(Confirm::Left(_)) => (
            "Remap the left button?",
            "The left button is your primary click. If you remap it, keep another way to click (for example the right button) until you have checked the result. You can always press Stop remapping.".to_owned(),
            "Remap anyway",
            false,
        ),
        Some(Confirm::Discard(_)) => (
            "Discard unsaved changes?",
            format!("Your edits to “{draft_name}” have not been saved."),
            "Discard",
            true,
        ),
        Some(Confirm::Delete) => {
            let Some(saved) = b.saved() else { return };
            let applied = b.remap.as_ref().and_then(|r| r.active_profile_id.as_ref()) == Some(&saved.id);
            (
                "Delete remap profile?",
                format!(
                    "“{}” will be removed permanently.{}",
                    saved.name,
                    if applied { " It is applied now, so remapping stops." } else { "" }
                ),
                "Delete",
                true,
            )
        }
        None => {
            match b.naming {
                Some(Naming::New) => {
                    v.dialog = "name".into();
                    v.dialog_title = "New remap profile".into();
                    v.dialog_confirm = "Create".into();
                }
                Some(Naming::Rename) => {
                    v.dialog = "name".into();
                    v.dialog_title = "Rename remap profile".into();
                    v.dialog_confirm = "Rename".into();
                    v.name_initial = b.saved().map(|p| p.name.clone()).unwrap_or_default().into();
                }
                None => {}
            }
            return;
        }
    };
    v.dialog = "confirm".into();
    v.dialog_title = title.into();
    v.dialog_body = body.into();
    v.dialog_confirm = confirm.into();
    v.dialog_danger = danger;
}

pub fn build(state: &AppState) -> ButtonsViewData {
    let mut out = ButtonsViewData::default();
    let Some(entry) = state.selected() else {
        return out;
    };
    let v = &mut out.view;
    if state.selected_docked() {
        v.mode = "docked".into();
        out.docked = state
            .devices
            .iter()
            .filter(|c| {
                c.connected
                    && c.device.parent_id.as_deref() == Some(entry.device.id.as_str())
                    && c.device.id != entry.device.id
            })
            .map(|c| DockedLink {
                id: c.device.id.clone().into(),
                name: crate::format::display_name(&c.device.name).into(),
            })
            .collect();
        return out;
    }
    let b = &state.buttons;
    if b.device_id.as_deref() != Some(entry.device.id.as_str()) {
        return out;
    }
    if let (Some(e), None) = (&b.load_error, &b.remap) {
        v.mode = "error".into();
        v.load_error = format!("{}: {}", error_title(e.kind), error_message(e)).into();
        return out;
    }
    let (Some(status), Some(remap)) = (&b.status, &b.remap) else {
        return out;
    };
    if remap.inputs.is_empty() {
        return out;
    }
    v.mode = "ready".into();
    let inputs = &remap.inputs;
    let active = b.active();
    let (inj, inj_tone) = injection_label(remap.injection_state.as_deref());
    v.badge = match active {
        Some(a) if inj_tone == Tone::Ok => format!("{inj}: {}", a.name),
        _ => inj.clone(),
    }
    .into();
    v.badge_tone = tone(inj_tone).into();
    v.badge_label = format!(
        "Remapping: {inj}{}",
        active
            .map(|a| format!(", profile {}", a.name))
            .unwrap_or_default()
    )
    .into();
    let (bt, title, body, detail) = status_banner(status, remap.group.as_deref());
    v.banner_tone = bt.into();
    v.banner_title = title.into();
    v.banner_body = body.into();
    v.banner_detail = detail.into();
    let running = b.running();
    v.running = running;
    v.busy = b.busy;
    if remap.preset_stale && remap.active_profile_id.is_some() {
        v.stale_preset = format!(
            "This device changed since {} was applied (for example after a driver update), so some bindings may no longer work. Apply it again to update it.",
            active.map_or_else(|| "the profile".to_owned(), |a| format!("“{}”", a.name))
        )
        .into();
    }
    if inputs.iter().any(|i| i.requires_driver_mode)
        && let Some(on) = remap.driver_mode
    {
        v.driver_mode = if on {
            "DPI button: driver mode (TuxRazer handles it while remapping)"
        } else {
            "DPI button: normal mode (the mouse cycles DPI itself)"
        }
        .into();
        v.driver_mode_on = on;
    }
    v.dpi_note = remap.dpi_cycle_note.clone().unwrap_or_default().into();

    out.profiles = b
        .profiles
        .iter()
        .map(|p| {
            let suffix = if Some(&p.id) == remap.active_profile_id.as_ref() {
                " (active)"
            } else {
                ""
            };
            SharedString::from(format!("{}{suffix}", p.name))
        })
        .collect();
    v.profile_index = b
        .selected_id
        .as_ref()
        .and_then(|id| b.profiles.iter().position(|p| &p.id == id))
        .map_or(-1, |i| i as i32);
    let saved = b.saved();
    v.selected_name = saved.map(|p| p.name.clone()).unwrap_or_default().into();
    v.has_draft = b.draft.is_some();

    let dirty = b.dirty();
    let issues = b.issues();
    v.dirty = dirty;
    v.can_stop = !b.busy && b.is_active() && running;
    v.can_save = !b.busy && dirty && issues.is_empty();
    v.can_apply = !b.busy && b.draft.is_some() && issues.is_empty() && running;
    v.saved_text = if b.draft.is_none() {
        ""
    } else if dirty {
        "Unsaved changes"
    } else {
        "All changes saved"
    }
    .into();
    v.stale_applied = b.stale_applied() && !dirty;
    v.message = b.message.clone().unwrap_or_default().into();
    v.error = b
        .error
        .as_ref()
        .map(|e| format!("{}: {}", error_title(e.kind), error_message(e)))
        .unwrap_or_default()
        .into();
    out.issues = issues.into_iter().map(|i| i.message.into()).collect();
    dialogs(b, v);

    // Inputs: a mouse diagram, or the key list.
    let changed = b.changed();
    if inputs.iter().all(is_mouse_diagram_input) {
        v.list_kind = "mouse".into();
        let photo = state.photos.get(&entry.device.id).and_then(Option::as_ref);
        let url = state
            .lighting
            .get(&entry.device.id)
            .and_then(|l| l.image_url.as_deref());
        let cal = photo
            .and(url)
            .and_then(|u| photo_calibration_for(u, inputs));
        let spots = cal.as_ref().map_or(MOUSE_SPOTS, |c| c.spots);
        let layout: CalloutLayout = layout_callouts(inputs, 3, &spots);
        let view = cal.as_ref().map_or(
            Rect {
                x: 0.0,
                y: 0.0,
                width: MOUSE_VIEWBOX.0,
                height: MOUSE_VIEWBOX.1,
            },
            |c| c.view,
        );
        let g = diagram_geometry(&layout, view);
        v.diagram_h = g.height;
        v.diagram_w = DIAGRAM_W;
        v.art_x = g.art.x;
        v.art_y = g.art.y;
        v.art_w = g.art.width;
        v.art_h = g.art.height;
        if let (Some(c), Some(p)) = (&cal, photo) {
            let s = p.pixels.width() as f32 / c.width;
            v.photo = true;
            v.clip_x = (c.view.x * s).round() as i32;
            v.clip_y = (c.view.y * s).round() as i32;
            v.clip_w = (c.view.width * s).round() as i32;
            v.clip_h = (c.view.height * s).round() as i32;
        }
        for (k, c) in layout.callouts.iter().enumerate() {
            let input = &inputs[c.index];
            out.callouts.push(CalloutRow {
                row: row(b, &changed, input),
                left: c.side == Side::Left,
                y: g.row_y[k],
            });
            if let Some(l) = g.leaders[k] {
                out.leaders.push(Leader {
                    code: input.code.clone().into(),
                    bound: b.binding(&input.code).is_some(),
                    x1: l[0].0,
                    y1: l[0].1,
                    x2: l[1].0,
                    y2: l[1].1,
                    x3: l[2].0,
                    y3: l[2].1,
                });
            }
        }
    } else {
        v.list_kind = "keys".into();
        let q = b.key_query.trim().to_lowercase();
        out.keys = inputs
            .iter()
            .filter(|i| !b.only_remapped || b.binding(&i.code).is_some())
            .filter(|i| {
                q.is_empty()
                    || i.label.to_lowercase().contains(&q)
                    || i.code.to_lowercase().contains(&q)
            })
            .map(|i| row(b, &changed, i))
            .collect();
        v.key_count = format!("{} of {} keys", out.keys.len(), inputs.len()).into();
        v.only_remapped = b.only_remapped;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remap_state::tests::{input, loaded, mouse_inputs, profile, remap, status};
    use tuxrazer_core::remap::{InputKind, RemapAction};
    use tuxrazer_core::{BackendStatus, ErrorKind, TuxError};
    use tuxrazer_mock::fixtures;

    fn app() -> AppState {
        let mut s = AppState::new(true);
        let g = s.begin_load();
        s.finish_load(
            g,
            crate::state::LoadOutcome::Listed(
                BackendStatus {
                    backend: "mock".into(),
                    available: true,
                    version: None,
                    detail: None,
                },
                fixtures::all().into_iter().map(|d| d.device).collect(),
            ),
        );
        s.select(fixtures::COBRA_ID);
        s.buttons = loaded();
        s.buttons.device_id = Some(fixtures::COBRA_ID.into());
        s
    }

    #[test]
    fn mouse_diagram_with_badge_and_profiles() {
        let s = app();
        assert!(s.buttons_tab());
        let v = build(&s);
        assert_eq!(v.view.mode, "ready");
        assert_eq!(v.view.badge, "Active: Gaming");
        assert_eq!(v.view.badge_label, "Remapping: Active, profile Gaming");
        assert_eq!(v.view.banner_tone, "ok");
        assert_eq!(
            v.view.banner_title,
            "input-remapper 2.1.1 is running · gestures supported"
        );
        assert_eq!(v.profiles, ["Browsing", "Gaming (active)"]);
        assert_eq!(v.view.profile_index, 1);
        assert_eq!(v.view.list_kind, "mouse");
        assert!(!v.view.photo);
        assert_eq!(v.callouts.len(), 5);
        assert_eq!(v.leaders.len(), 5);
        let side = v
            .callouts
            .iter()
            .find(|c| c.row.code == "BTN_SIDE")
            .unwrap();
        assert!(side.left && side.row.bound);
        assert_eq!(side.row.summary, "Ctrl + C");
        assert!(v.view.can_apply && !v.view.can_save && v.view.can_stop);
        assert_eq!(v.view.saved_text, "All changes saved");
    }

    #[test]
    fn edits_mark_rows_and_footer() {
        let mut s = app();
        s.buttons
            .set_action("BTN_EXTRA", Some(RemapAction::Disable));
        let v = build(&s);
        let fwd = v
            .callouts
            .iter()
            .find(|c| c.row.code == "BTN_EXTRA")
            .unwrap();
        assert!(fwd.row.changed);
        assert_eq!(fwd.row.summary, "Disabled");
        assert!(v.view.dirty && v.view.can_save);
        assert_eq!(v.view.saved_text, "Unsaved changes");
        s.buttons.set_action("BTN_LEFT", Some(RemapAction::Disable));
        s.buttons
            .set_action("BTN_RIGHT", Some(RemapAction::Disable));
        let v = build(&s);
        assert!(!v.view.can_save && !v.view.can_apply);
        assert_eq!(v.issues.len(), 1);
    }

    #[test]
    fn keyboard_gets_a_filtered_key_list() {
        let mut s = app();
        let keys: Vec<_> = [
            ("KEY_ESC", "Esc"),
            ("KEY_CAPSLOCK", "Caps Lock"),
            ("KEY_F5", "F5"),
        ]
        .into_iter()
        .map(|(c, l)| input(c, l, InputKind::Key))
        .collect();
        s.buttons.remap = Some(remap(None, keys));
        s.buttons.profiles = vec![profile("p1", "Work", vec![])];
        s.buttons.selected_id = Some("p1".into());
        s.buttons.draft = s.buttons.profiles.first().cloned();
        s.buttons.key_query = "caps".into();
        let v = build(&s);
        assert_eq!(v.view.list_kind, "keys");
        assert_eq!(v.keys.len(), 1);
        assert_eq!(v.view.key_count, "1 of 3 keys");
        s.buttons.key_query.clear();
        s.buttons.only_remapped = true;
        assert!(build(&s).keys.is_empty());
    }

    #[test]
    fn banners_and_notes() {
        let mut s = app();
        let mut st = status(false);
        st.detail = Some("bus".into());
        s.buttons.status = Some(st);
        let mut r = remap(Some("p2"), mouse_inputs());
        r.preset_stale = true;
        r.dpi_cycle_note = Some("note".into());
        s.buttons.remap = Some(r);
        let v = build(&s);
        assert_eq!(v.view.banner_tone, "warn");
        assert_eq!(v.view.banner_title, "input-remapper is not running");
        assert_eq!(v.view.banner_detail, "bus");
        assert!(v.view.stale_preset.contains("since “Gaming” was applied"));
        assert_eq!(v.view.dpi_note, "note");
        assert!(!v.view.can_apply && !v.view.can_stop);
        let (t, title, _, _) = status_banner(
            &tuxrazer_core::remap::RemapStatus {
                installed: false,
                ..status(false)
            },
            None,
        );
        assert_eq!(
            (t, title.as_str()),
            ("fail", "input-remapper is not installed")
        );
        let (t, _, _, _) = status_banner(&status(true), None);
        assert_eq!(t, "warn");
    }

    #[test]
    fn load_error_and_docked() {
        let mut s = app();
        s.buttons = crate::remap_state::ButtonsState::for_device(fixtures::COBRA_ID, 1);
        s.buttons
            .finish_load(Err(TuxError::new(ErrorKind::Io, "boom")));
        let v = build(&s);
        assert_eq!(v.view.mode, "error");
        assert!(v.view.load_error.ends_with("boom"));
        s.select(fixtures::DOCK_ID);
        let v = build(&s);
        assert_eq!(v.view.mode, "docked");
        assert_eq!(v.docked.len(), 1);
        assert!(s.buttons_tab());
    }

    #[test]
    fn dialogs_follow_the_state() {
        use crate::remap_state::{Confirm, Naming, Pending};
        let mut s = app();
        s.buttons.confirm = Some(Confirm::Delete);
        let v = build(&s).view;
        assert_eq!(v.dialog, "confirm");
        assert_eq!(
            v.dialog_body,
            "“Gaming” will be removed permanently. It is applied now, so remapping stops."
        );
        s.buttons.confirm = Some(Confirm::Discard(Pending::New));
        assert_eq!(build(&s).view.dialog_confirm, "Discard");
        s.buttons.confirm = None;
        s.buttons.naming = Some(Naming::Rename);
        let v = build(&s).view;
        assert_eq!(
            (v.dialog.as_str(), v.name_initial.as_str()),
            ("name", "Gaming")
        );
    }
}
