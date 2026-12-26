// SPDX-License-Identifier: GPL-3.0-or-later
//! Remap actions for the Buttons tab (ButtonsSection.tsx handlers) and the
//! RemapBridge models. Remapping changes only on Save and apply, Stop,
//! Re-apply or deleting the applied profile.

use crate::controller::{Controller, render_now, sync_rows};
use crate::remap_state::{Confirm, Naming, Pending};
use crate::remap_view::{self, ButtonsViewData};
use crate::ui::*;
use slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use tuxrazer_core::TuxError;
use tuxrazer_core::remap::RemapProfile;

impl Controller {
    /// Status, device remap state and its profiles (no remap changes).
    pub async fn load_remap(&self, id: &str) {
        let generation = self.state().buttons.generation;
        let status = self.core.remap_status().await;
        let result = async {
            let rs = self.core.device_remap_state(id).await?;
            let list = self.core.list_remap_profiles(Some(id))?;
            Ok((status, rs, list))
        }
        .await;
        self.state().finish_remap_load(id, generation, result);
        self.request_render();
    }

    fn remap_reload(self: &Arc<Self>) {
        let fx = self.state().invalidate_remap();
        self.run_effects(fx);
    }

    /// Runs an action with the busy flag; `f` returns the success message.
    fn remap_run<F, Fut>(self: &Arc<Self>, f: F)
    where
        F: FnOnce(Arc<Self>, String) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<Option<String>, TuxError>> + Send,
    {
        let id = {
            let mut s = self.state();
            let Some(id) = s.buttons.device_id.clone() else {
                return;
            };
            if !s.buttons.begin() {
                return;
            }
            id
        };
        let me = self.clone();
        self.rt.spawn(async move {
            let r = f(me.clone(), id).await;
            me.state().buttons.finish(r);
            me.request_render();
        });
    }

    async fn save_draft(&self) -> Result<Option<RemapProfile>, TuxError> {
        let Some(draft) = self.state().buttons.draft.clone() else {
            return Ok(None);
        };
        let p = self.core.save_remap_profile(&draft).await?;
        self.state().buttons.select_saved(&p);
        Ok(Some(p))
    }

    pub fn remap_save(self: &Arc<Self>) {
        self.remap_run(|me, _| async move {
            Ok(me.save_draft().await?.map(|p| {
                format!(
                    "Saved “{}”. Not applied: press Save and apply to use it.",
                    p.name
                )
            }))
        });
    }

    pub fn remap_save_apply(self: &Arc<Self>) {
        self.remap_run(|me, _| async move {
            let dirty = me.state().buttons.dirty();
            let p = if dirty {
                me.save_draft().await?
            } else {
                me.state().buttons.saved().cloned()
            };
            let Some(p) = p else { return Ok(None) };
            let rs = me.core.apply_remap_profile(&p.id).await?;
            me.state().buttons.applied(&p, rs);
            Ok(Some(format!("“{}” is applied.", p.name)))
        });
    }

    pub fn remap_stop(self: &Arc<Self>) {
        self.remap_run(|me, id| async move {
            let rs = me.core.stop_remap(&id).await?;
            me.state().buttons.remap = Some(rs);
            Ok(Some(
                "Remapping stopped. The device behaves as normal.".into(),
            ))
        });
    }

    pub fn remap_reapply(self: &Arc<Self>) {
        self.remap_run(|me, _| async move {
            let (active, name) = {
                let s = me.state();
                let b = &s.buttons;
                (
                    b.remap.as_ref().and_then(|r| r.active_profile_id.clone()),
                    b.active().map(|p| format!("“{}”", p.name)),
                )
            };
            let Some(active) = active else {
                return Ok(None);
            };
            let rs = me.core.apply_remap_profile(&active).await?;
            me.state().buttons.remap = Some(rs);
            Ok(Some(format!(
                "{} is applied again.",
                name.unwrap_or_else(|| "The profile".into())
            )))
        });
    }

    fn remap_create(self: &Arc<Self>, name: String) {
        self.state().buttons.naming = None;
        self.remap_run(move |me, _| async move {
            let Some(p) = me.state().buttons.new_profile(&name, vec![]) else {
                return Ok(None);
            };
            let p = me.core.save_remap_profile(&p).await?;
            me.state().buttons.select_saved(&p);
            Ok(None)
        });
    }

    fn remap_rename(self: &Arc<Self>, name: String) {
        self.state().buttons.naming = None;
        self.remap_run(move |me, _| async move {
            let Some(mut p) = me.state().buttons.saved().cloned() else {
                return Ok(None);
            };
            p.name = name;
            let p = me.core.save_remap_profile(&p).await?;
            me.state().buttons.renamed(&p);
            Ok(None)
        });
    }

    fn remap_duplicate(self: &Arc<Self>) {
        self.remap_run(|me, _| async move {
            let copy = {
                let s = me.state();
                let b = &s.buttons;
                let Some(saved) = b.saved() else {
                    return Ok(None);
                };
                b.new_profile(&format!("{} (copy)", saved.name), saved.bindings.clone())
            };
            let Some(copy) = copy else { return Ok(None) };
            let p = me.core.save_remap_profile(&copy).await?;
            me.state().buttons.select_saved(&p);
            Ok(None)
        });
    }

    fn remap_delete(self: &Arc<Self>) {
        self.state().buttons.confirm = None;
        self.remap_run(|me, id| async move {
            let Some(saved) = me.state().buttons.saved().map(|p| p.id.clone()) else {
                return Ok(None);
            };
            me.core.delete_remap_profile(&saved).await?;
            let rs = me.core.device_remap_state(&id).await;
            let mut s = me.state();
            s.buttons.removed(&saved, rs.as_ref().ok().cloned());
            rs.map(|_| None)
        });
    }

    fn remap_pending(self: &Arc<Self>, p: Pending) {
        let next = self.state().buttons.run_pending(p);
        if let Some(Pending::Duplicate) = next {
            self.remap_duplicate();
        }
    }

    fn remap_guard(self: &Arc<Self>, p: Pending) {
        let now = self.state().buttons.guard(p);
        if let Some(p) = now {
            self.remap_pending(p);
        }
    }

    pub fn remap_select_profile(self: &Arc<Self>, index: i32) {
        let id = {
            let s = self.state();
            usize::try_from(index)
                .ok()
                .and_then(|i| s.buttons.profiles.get(i))
                .map(|p| p.id.clone())
        };
        if let Some(id) = id
            && self.state().buttons.selected_id.as_deref() != Some(id.as_str())
        {
            self.remap_guard(Pending::Select(id));
        }
    }

    pub fn remap_select_profile_label(self: &Arc<Self>, label: &str) {
        let index = {
            let s = self.state();
            let active = s
                .buttons
                .remap
                .as_ref()
                .and_then(|r| r.active_profile_id.clone());
            s.buttons.profiles.iter().position(|p| {
                p.name == label
                    || (Some(&p.id) == active.as_ref() && format!("{} (active)", p.name) == label)
            })
        };
        if let Some(i) = index {
            self.remap_select_profile(i as i32);
        }
    }

    pub fn remap_dialog_confirm(self: &Arc<Self>) {
        let c = self.state().buttons.confirm.take();
        match c {
            Some(Confirm::Left(input)) => self.state().buttons.open_editor(input),
            Some(Confirm::Discard(then)) => {
                self.state().buttons.discard();
                self.remap_pending(then);
            }
            Some(Confirm::Delete) => self.remap_delete(),
            None => {}
        }
    }

    pub fn remap_dialog_cancel(&self) {
        let mut s = self.state();
        s.buttons.confirm = None;
        s.buttons.naming = None;
    }

    pub fn remap_name_submit(self: &Arc<Self>, name: &str) {
        let name = name.trim().to_owned();
        if name.is_empty() || name.chars().count() > crate::remap::limits::NAME_MAX_CHARS {
            return;
        }
        let naming = self.state().buttons.naming;
        match naming {
            Some(Naming::New) => self.remap_create(name),
            Some(Naming::Rename) => self.remap_rename(name),
            None => {}
        }
    }
}

// ------------------------------------------------------------------ models

pub struct RemapModels {
    profiles: Rc<VecModel<SharedString>>,
    callouts: Rc<VecModel<CalloutRow>>,
    leaders: Rc<VecModel<Leader>>,
    keys: Rc<VecModel<InputRowView>>,
    issues: Rc<VecModel<SharedString>>,
    docked: Rc<VecModel<DockedLink>>,
    last: RefCell<Option<ButtonsViewData>>,
    photo_key: RefCell<Option<(String, usize)>>,
}

impl RemapModels {
    pub fn new(ui: &AppWindow) -> Self {
        let m = Self {
            profiles: Rc::default(),
            callouts: Rc::default(),
            leaders: Rc::default(),
            keys: Rc::default(),
            issues: Rc::default(),
            docked: Rc::default(),
            last: RefCell::default(),
            photo_key: RefCell::default(),
        };
        let g = ui.global::<RemapBridge>();
        g.set_profiles(ModelRc::from(m.profiles.clone()));
        g.set_callouts(ModelRc::from(m.callouts.clone()));
        g.set_leaders(ModelRc::from(m.leaders.clone()));
        g.set_keys(ModelRc::from(m.keys.clone()));
        g.set_issues(ModelRc::from(m.issues.clone()));
        g.set_docked(ModelRc::from(m.docked.clone()));
        m
    }

    pub fn render(&self, ui: &AppWindow, ctrl: &Arc<Controller>) {
        let (v, photo) = {
            let s = ctrl.state();
            let v = remap_view::build(&s);
            let photo = v
                .view
                .photo
                .then(|| {
                    s.selected()
                        .and_then(|e| s.photos.get(&e.device.id).cloned().flatten())
                })
                .flatten()
                .map(|p| (s.selected_id.clone().unwrap_or_default(), p));
            (v, photo)
        };
        let g = ui.global::<RemapBridge>();
        let mut last = self.last.borrow_mut();
        if last.as_ref() != Some(&v) {
            if last.as_ref().map(|l| &l.view) != Some(&v.view) {
                g.set_view(v.view.clone());
            }
            sync_rows(&self.profiles, &v.profiles);
            sync_rows(&self.callouts, &v.callouts);
            sync_rows(&self.leaders, &v.leaders);
            sync_rows(&self.keys, &v.keys);
            sync_rows(&self.issues, &v.issues);
            sync_rows(&self.docked, &v.docked);
            *last = Some(v);
        }
        let key = photo
            .as_ref()
            .map(|(id, p)| (id.clone(), p.pixels.as_bytes().as_ptr() as usize));
        if *self.photo_key.borrow() != key {
            g.set_photo(
                photo
                    .map(|(_, p)| Image::from_rgba8(p.pixels))
                    .unwrap_or_default(),
            );
            *self.photo_key.borrow_mut() = key;
        }
    }
}

/// Wires the Buttons tab callbacks.
pub fn wire(ui: &AppWindow, ctrl: &Arc<Controller>) {
    let g = ui.global::<RemapBridge>();
    macro_rules! on {
        ($setter:ident, |$c:ident $(, $arg:ident : $t:ty)*| $body:expr) => {{
            let $c = ctrl.clone();
            g.$setter(move |$($arg: $t),*| {
                $body;
                render_now();
            });
        }};
    }
    on!(on_recheck, |c| c.remap_reload());
    on!(on_retry, |c| c.remap_reload());
    on!(on_open_diagnostics, |c| c.navigate(2));
    on!(on_reapply, |c| c.remap_reapply());
    on!(on_select_profile, |c, i: i32| c.remap_select_profile(i));
    on!(on_select_profile_label, |c, l: SharedString| c
        .remap_select_profile_label(&l));
    on!(on_new_profile, |c| c.remap_guard(Pending::New));
    on!(on_rename, |c| {
        let mut s = c.state();
        if !s.buttons.busy && s.buttons.saved().is_some() {
            s.buttons.naming = Some(Naming::Rename);
        }
    });
    on!(on_duplicate, |c| c.remap_guard(Pending::Duplicate));
    on!(on_delete, |c| {
        let mut s = c.state();
        if !s.buttons.busy && s.buttons.saved().is_some() {
            s.buttons.confirm = Some(Confirm::Delete);
        }
    });
    on!(on_edit, |c, code: SharedString| c
        .state()
        .buttons
        .edit(&code));
    on!(on_reset, |c, code: SharedString| c
        .state()
        .buttons
        .set_action(&code, None));
    on!(on_stop, |c| c.remap_stop());
    on!(on_discard, |c| c.state().buttons.discard());
    on!(on_save, |c| c.remap_save());
    on!(on_save_apply, |c| c.remap_save_apply());
    on!(on_key_query, |c, q: SharedString| c
        .state()
        .buttons
        .key_query =
        q.to_string());
    on!(on_only_remapped, |c, on: bool| c
        .state()
        .buttons
        .only_remapped = on);
    on!(on_select_device, |c, id: SharedString| c.select_device(&id));
    on!(on_dialog_confirm, |c| c.remap_dialog_confirm());
    on!(on_dialog_cancel, |c| c.remap_dialog_cancel());
    on!(on_name_submit, |c, n: SharedString| c.remap_name_submit(&n));
}
