// SPDX-License-Identifier: GPL-3.0-or-later
//! Profiles, Diagnostics and the product-image prompt: their I/O on the
//! tokio runtime, the mapping from `AppState` to the `Pages` global, and the
//! wiring of its callbacks.

use crate::controller::{Controller, render_now, sync_rows};
use crate::diagnostics as diag;
use crate::format::display_name;
use crate::image_prompt::PROMPT_TEXT;
use crate::profiles::{self, connected, inline_error};
use crate::state::{AppState, Effect, View};
use crate::ui::*;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use tuxrazer_core::DeviceEvent;

// ------------------------------------------------------------------- I/O

/// Reads the image preference (a small local file) once at start.
pub fn start(ctrl: &Arc<Controller>) {
    let c = ctrl.clone();
    ctrl.rt().spawn_blocking(move || {
        let prefs = c.images().prefs();
        c.state().images.prefs = Some(prefs);
        c.request_render();
    });
}

/// Called when the user opens a view: Profiles lists, Diagnostics runs.
pub fn entered(ctrl: &Arc<Controller>, view: View) {
    match view {
        View::Profiles => reload_profiles(ctrl),
        View::Diagnostics => run_diagnostics(ctrl),
        View::Devices => {}
    }
}

pub fn reload_profiles(ctrl: &Arc<Controller>) {
    let generation = ctrl.state().profiles.begin_list();
    let c = ctrl.clone();
    ctrl.rt().spawn_blocking(move || {
        let result = c.core().list_profiles();
        c.state().profiles.finish_list(generation, result);
        c.request_render();
    });
}

fn save_profile(ctrl: &Arc<Controller>) {
    let job = {
        let mut s = ctrl.state();
        let devices = s.devices.clone();
        s.profiles.begin_save(&devices)
    };
    let Some((device, name)) = job else { return };
    let c = ctrl.clone();
    ctrl.rt().spawn(async move {
        let result = match c.core().profile_from_device(&device, &name).await {
            Ok(draft) => c.core().save_profile(&draft),
            Err(e) => Err(e),
        };
        let reload = c.state().profiles.finish_save(result);
        c.request_render();
        if reload {
            reload_profiles(&c);
        }
    });
}

fn apply_profile(ctrl: &Arc<Controller>, profile_id: &str) {
    let job = {
        let mut s = ctrl.state();
        let devices = s.devices.clone();
        s.profiles.begin_apply(profile_id, &devices)
    };
    let Some(device_id) = job else { return };
    let c = ctrl.clone();
    let profile_id = profile_id.to_owned();
    ctrl.rt().spawn(async move {
        let result = c.core().apply_profile(&profile_id, &device_id).await;
        let mut s = c.state();
        let name = s
            .entry(&device_id)
            .map(|e| display_name(&e.device.name))
            .unwrap_or_else(|| device_id.clone());
        // As the Tauri command does: the re-read state goes out as an event.
        let mut fx = vec![];
        let result = result.map(|(report, state)| {
            if let Some(state) = state {
                fx = s.handle_event(DeviceEvent::StateChanged {
                    id: device_id.clone(),
                    state,
                });
            }
            report
        });
        s.profiles.finish_apply(&profile_id, name, result);
        drop(s);
        c.run_effects(fx);
        c.request_render();
    });
}

fn rename_profile(ctrl: &Arc<Controller>, id: &str) {
    let Some(profile) = ctrl.state().profiles.begin_rename(id) else {
        return;
    };
    let c = ctrl.clone();
    let id = id.to_owned();
    ctrl.rt().spawn_blocking(move || {
        let result = c.core().save_profile(&profile);
        let reload = c.state().profiles.finish_rename(&id, result);
        c.request_render();
        if reload {
            reload_profiles(&c);
        }
    });
}

fn delete_profile(ctrl: &Arc<Controller>, id: &str) {
    if !ctrl.state().profiles.begin_delete(id) {
        return;
    }
    let c = ctrl.clone();
    let id = id.to_owned();
    ctrl.rt().spawn_blocking(move || {
        let result = c.core().delete_profile(&id);
        let reload = c.state().profiles.finish_delete(&id, result);
        c.request_render();
        if reload {
            reload_profiles(&c);
        }
    });
}

pub fn run_diagnostics(ctrl: &Arc<Controller>) {
    if !ctrl.state().diag.begin_run() {
        return;
    }
    let c = ctrl.clone();
    let run = ctrl.diagnostics_runner();
    ctrl.rt().spawn(async move {
        let result = match c.rt().spawn(run()).await {
            Ok(r) => Ok(r),
            Err(e) => Err(format!("Diagnostics could not run: {e}")),
        };
        c.state().diag.finish_run(result);
        c.request_render();
    });
}

/// Saves the image preference (prompt or setting), then looks the photos
/// up again under the new choice.
pub fn set_images(ctrl: &Arc<Controller>, enabled: bool) {
    if !ctrl.state().images.begin_set() {
        return;
    }
    let c = ctrl.clone();
    ctrl.rt().spawn_blocking(move || {
        let result = c.images().set_prefs(enabled).map_err(|e| {
            tracing::warn!("Cannot save the image preference: {}", e.message);
        });
        let mut s = c.state();
        let fx = if s.images.finish_set(result) {
            s.photos.clear();
            s.selected_id
                .clone()
                .map(Effect::LoadPhoto)
                .into_iter()
                .collect()
        } else {
            vec![]
        };
        drop(s);
        c.run_effects(fx);
        c.request_render();
    });
}

// ------------------------------------------------------------------ view

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PagesData {
    pub profiles: ProfilesPageView,
    pub profile_rows: Vec<ProfileRow>,
    pub device_names: Vec<SharedString>,
    pub diag: DiagPageView,
    pub diag_rows: Vec<DiagRow>,
    pub image_prompt: ImagePromptView,
}

fn bullets(lines: &str) -> SharedString {
    lines
        .lines()
        .map(|l| format!("• {l}"))
        .collect::<Vec<_>>()
        .join("\n")
        .into()
}

fn index_of(ids: &[&str], id: Option<&str>) -> i32 {
    id.and_then(|id| ids.iter().position(|x| *x == id))
        .map_or(-1, |i| i as i32)
}

pub fn build(s: &AppState) -> PagesData {
    let conn = connected(&s.devices);
    let ids: Vec<&str> = conn.iter().map(|e| e.device.id.as_str()).collect();
    let p = &s.profiles;
    let list = p.list.as_deref();
    let profiles = ProfilesPageView {
        loading: list.is_none(),
        error: p
            .error
            .as_ref()
            .map(inline_error)
            .unwrap_or_default()
            .into(),
        empty: list.is_some_and(<[_]>::is_empty),
        has_connected: !conn.is_empty(),
        save_device_index: index_of(&ids, p.save_device(&s.devices).as_deref()),
        save_name: p.save.name.as_str().into(),
        save_busy: p.save.busy,
        can_save: p.can_save(&s.devices),
        save_error: p
            .save
            .error
            .as_ref()
            .map(inline_error)
            .unwrap_or_default()
            .into(),
        saved: p.save.saved.clone().unwrap_or_default().into(),
    };
    let profile_rows = list
        .unwrap_or_default()
        .iter()
        .map(|prof| {
            let item = p.item(&prof.id);
            let mut row = ProfileRow {
                id: prof.id.as_str().into(),
                name: prof.name.as_str().into(),
                meta: profiles::profile_meta(prof, &s.devices).into(),
                busy: item.busy,
                error: item
                    .error
                    .as_ref()
                    .map(inline_error)
                    .unwrap_or_default()
                    .into(),
                renaming: item.renaming.is_some(),
                rename_text: item.renaming.clone().unwrap_or_default().into(),
                can_rename: !item.busy
                    && item
                        .renaming
                        .as_deref()
                        .is_some_and(|n| !n.trim().is_empty()),
                target_index: index_of(&ids, p.target(prof, &s.devices).as_deref()),
                confirm_delete: item.confirm_delete,
                ..Default::default()
            };
            if let Some(r) = &item.report {
                let (a, u, f) = profiles::report_lines(&r.report);
                row.has_report = true;
                row.report_title = profiles::report_title(r).into();
                row.report_failed = !r.report.failed.is_empty();
                row.applied = bullets(&a);
                row.applied_count = r.report.applied.len() as i32;
                row.unchanged = bullets(&u);
                row.unchanged_count = r.report.unchanged.len() as i32;
                row.failed = bullets(&f);
                row.failed_count = r.report.failed.len() as i32;
            }
            row
        })
        .collect();

    let d = &s.diag;
    let report = d.report.as_ref();
    let diag = DiagPageView {
        running: d.running,
        has_report: report.is_some(),
        error: d.error.clone().unwrap_or_default().into(),
        backend: diag::backend_fact(s.backend.as_ref()).into(),
        distro: report
            .map(|r| diag::distro_label(r.distro))
            .unwrap_or_default()
            .into(),
        generated: report
            .map(|r| profiles::format_timestamp(&r.generated_at))
            .unwrap_or_default()
            .into(),
        summary: report.map(diag::summary).unwrap_or_default().into(),
        images_known: s.images.prefs.is_some(),
        images_enabled: s.images.enabled(),
        images_error: s.images.setting_error,
    };
    let diag_rows = report
        .map(|r| r.checks.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|c| DiagRow {
            id: c.id.as_str().into(),
            status: diag::status_id(c.status).into(),
            status_label: diag::status_label(c.status).into(),
            title: c.title.as_str().into(),
            detail: c.detail.as_str().into(),
            has_fix: c.fix.is_some(),
            fix_summary: c
                .fix
                .as_ref()
                .map(|f| f.summary.as_str())
                .unwrap_or_default()
                .into(),
            requires_root: c.fix.as_ref().is_some_and(|f| f.requires_root),
            script: c.fix.as_ref().map(diag::script).unwrap_or_default().into(),
            copied: d.copied.as_deref() == Some(c.id.as_str()),
        })
        .collect();

    PagesData {
        profiles,
        profile_rows,
        device_names: conn
            .iter()
            .map(|e| display_name(&e.device.name).into())
            .collect(),
        diag,
        diag_rows,
        image_prompt: ImagePromptView {
            shown: s.view == View::Devices && s.images.prompt_shown(s.selected_id.as_deref()),
            busy: s.images.busy,
            text: PROMPT_TEXT.into(),
        },
    }
}

// --------------------------------------------------------------- render

/// The `Pages` global's models; UI thread only.
#[derive(Default)]
pub struct PagesRenderer {
    last: RefCell<Option<PagesData>>,
    profile_rows: Rc<VecModel<ProfileRow>>,
    device_names: Rc<VecModel<SharedString>>,
    diag_rows: Rc<VecModel<DiagRow>>,
}

impl PagesRenderer {
    pub fn apply(&self, ui: &AppWindow, v: PagesData) {
        let g = ui.global::<Pages>();
        let mut last = self.last.borrow_mut();
        let old = last.take().unwrap_or_default();
        if old.profiles != v.profiles {
            g.set_profiles(v.profiles.clone());
        }
        if old.diag != v.diag {
            g.set_diag(v.diag.clone());
        }
        if old.image_prompt != v.image_prompt {
            g.set_image_prompt(v.image_prompt.clone());
        }
        sync_rows(&self.profile_rows, &v.profile_rows);
        sync_rows(&self.device_names, &v.device_names);
        sync_rows(&self.diag_rows, &v.diag_rows);
        *last = Some(v);
    }

    pub fn attach(&self, ui: &AppWindow, ctrl: &Arc<Controller>) {
        let g = ui.global::<Pages>();
        g.set_profile_rows(ModelRc::from(self.profile_rows.clone()));
        g.set_device_names(ModelRc::from(self.device_names.clone()));
        g.set_diag_rows(ModelRc::from(self.diag_rows.clone()));

        macro_rules! on {
            ($setter:ident, |$c:ident $(, $arg:ident : $t:ty)*| $body:expr) => {{
                let $c = ctrl.clone();
                g.$setter(move |$($arg: $t),*| {
                    $body;
                    render_now();
                });
            }};
        }
        /// The id of the `i`-th connected device (the pickers' order).
        fn connected_id(c: &Controller, i: i32) -> Option<String> {
            let s = c.state();
            let conn = connected(&s.devices);
            usize::try_from(i)
                .ok()
                .and_then(|i| conn.get(i))
                .map(|e| e.device.id.clone())
        }
        on!(
            on_save_device,
            |c, i: i32| if let Some(id) = connected_id(&c, i) {
                c.state().profiles.set_save_device(id);
            }
        );
        on!(on_save_name, |c, t: SharedString| c
            .state()
            .profiles
            .set_save_name(&t));
        on!(on_save, |c| save_profile(&c));
        on!(
            on_target,
            |c, pid: SharedString, i: i32| if let Some(id) = connected_id(&c, i) {
                c.state().profiles.set_target(&pid, id);
            }
        );
        on!(on_apply, |c, pid: SharedString| apply_profile(&c, &pid));
        on!(on_rename_start, |c, pid: SharedString| c
            .state()
            .profiles
            .start_rename(&pid));
        on!(on_rename_edit, |c, pid: SharedString, t: SharedString| c
            .state()
            .profiles
            .edit_rename(&pid, &t));
        on!(on_rename_save, |c, pid: SharedString| rename_profile(
            &c, &pid
        ));
        on!(on_rename_cancel, |c, pid: SharedString| c
            .state()
            .profiles
            .cancel_rename(&pid));
        on!(on_delete_ask, |c, pid: SharedString| c
            .state()
            .profiles
            .ask_delete(&pid));
        on!(on_delete_cancel, |c, pid: SharedString| c
            .state()
            .profiles
            .cancel_delete(&pid));
        on!(on_delete_confirm, |c, pid: SharedString| delete_profile(
            &c, &pid
        ));
        on!(on_diag_run, |c| run_diagnostics(&c));
        on!(on_diag_copied, |c, id: SharedString| c
            .state()
            .diag
            .mark_copied(&id));
        on!(on_images_set, |c, on: bool| set_images(&c, on));
        on!(on_image_prompt_choose, |c, on: bool| set_images(&c, on));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LoadOutcome;
    use tuxrazer_core::images::ImagePrefs;
    use tuxrazer_core::{
        ApplyReport, BackendStatus, CheckStatus, DiagnosticCheck, DiagnosticReport, Distro,
        FixHint, Profile, SettingChange,
    };
    use tuxrazer_mock::fixtures;

    fn loaded() -> AppState {
        let mut s = AppState::new(true);
        let g = s.begin_load();
        let status = BackendStatus {
            backend: "mock".into(),
            available: true,
            version: None,
            detail: None,
        };
        let devices = fixtures::all().into_iter().map(|d| d.device).collect();
        s.finish_load(g, LoadOutcome::Listed(status, devices));
        s
    }

    fn profile(id: &str) -> Profile {
        Profile {
            schema_version: 1,
            id: id.into(),
            name: format!("{id} (mock)"),
            device_id: Some(fixtures::COBRA_ID.into()),
            vid_pid: None,
            settings: vec![SettingChange::PollRate { hz: 500 }],
            created_at: "2026-12-26T21:05:03Z".into(),
            updated_at: "2026-12-26T21:05:03Z".into(),
        }
    }

    #[test]
    fn profiles_page() {
        let mut s = loaded();
        let v = build(&s);
        assert!(v.profiles.loading && !v.profiles.empty);
        assert_eq!(v.device_names.len(), s.devices.len());
        assert_eq!(v.profiles.save_device_index, 0);
        let g = s.profiles.begin_list();
        s.profiles.finish_list(g, Ok(vec![]));
        let v = build(&s);
        assert!(!v.profiles.loading && v.profiles.empty);

        let g = s.profiles.begin_list();
        s.profiles
            .finish_list(g, Ok(vec![profile("desk"), profile("night")]));
        let devices = s.devices.clone();
        s.profiles.begin_apply("desk", &devices);
        s.profiles.finish_apply(
            "desk",
            "Cobra".into(),
            Ok(ApplyReport {
                applied: vec![SettingChange::PollRate { hz: 500 }],
                unchanged: vec![],
                failed: vec![],
            }),
        );
        let v = build(&s);
        assert_eq!(v.profile_rows.len(), 2);
        let desk = &v.profile_rows[0];
        let cobra = s
            .devices
            .iter()
            .position(|e| e.device.id == fixtures::COBRA_ID)
            .unwrap();
        assert_eq!(desk.target_index, cobra as i32);
        assert!(desk.has_report && !desk.report_failed);
        assert_eq!(desk.applied.as_str(), "• Polling rate 500 Hz");
        assert_eq!(desk.applied_count, 1);
        assert!(!v.profile_rows[1].has_report);

        // Nothing connected: no pickers.
        for e in &mut s.devices {
            e.connected = false;
        }
        let v = build(&s);
        assert!(!v.profiles.has_connected && !v.profiles.can_save);
        assert!(v.device_names.is_empty());
        assert_eq!(v.profile_rows[0].target_index, -1);
    }

    #[test]
    fn diagnostics_page() {
        let mut s = loaded();
        let v = build(&s);
        assert!(!v.diag.has_report);
        assert_eq!(v.diag.backend.as_str(), "mock  (available)");
        assert!(!v.diag.images_known);
        s.diag.begin_run();
        s.diag.finish_run(Ok(DiagnosticReport {
            distro: Distro::Fedora,
            generated_at: "2026-12-26T21:05:03Z".into(),
            checks: vec![DiagnosticCheck {
                id: "daemon.running".into(),
                title: "OpenRazer daemon running".into(),
                status: CheckStatus::Fail,
                detail: "Not on the bus.".into(),
                fix: Some(FixHint {
                    summary: "Start it.".into(),
                    commands: vec!["systemctl --user enable --now openrazer-daemon.service".into()],
                    requires_root: false,
                }),
            }],
        }));
        s.diag.mark_copied("daemon.running");
        let v = build(&s);
        assert_eq!(v.diag.distro.as_str(), "Fedora");
        assert_eq!(v.diag.generated.as_str(), "2026-12-26 21:05 UTC");
        assert_eq!(
            v.diag.summary.as_str(),
            "0 passed, 0 warnings, 1 failed, 0 skipped."
        );
        let row = &v.diag_rows[0];
        assert_eq!(row.status.as_str(), "fail");
        assert_eq!(row.status_label.as_str(), "Fail");
        assert!(row.has_fix && !row.requires_root && row.copied);
        assert_eq!(
            row.script.as_str(),
            "systemctl --user enable --now openrazer-daemon.service"
        );
    }

    #[test]
    fn image_prompt_on_device_pages_only() {
        let mut s = loaded();
        let id = s.selected_id.clone().unwrap();
        s.images.prefs = Some(ImagePrefs::default());
        assert!(!build(&s).image_prompt.shown, "image URL not known yet");
        s.images.has_url.insert(id, true);
        assert!(build(&s).image_prompt.shown);
        assert_eq!(build(&s).image_prompt.text.as_str(), PROMPT_TEXT);
        s.set_view(View::Profiles);
        assert!(!build(&s).image_prompt.shown);
        s.set_view(View::Devices);
        s.images.prefs = Some(ImagePrefs {
            enabled: false,
            asked: true,
        });
        assert!(!build(&s).image_prompt.shown);
    }
}
