// SPDX-License-Identifier: GPL-3.0-or-later
//! Glue between the window and the app layer. State lives in a mutex shared
//! with tokio tasks; the window is only touched on the UI thread, which
//! renders the current state whenever a task asks for it. No device I/O
//! ever runs on the UI thread.

use crate::forms::{Axis, CardKind, validate_all};
use crate::state::{AppState, Effect, LoadOutcome, Tab, View};
use crate::ui::*;
use crate::view::{self, ViewData};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tuxrazer_app::{AppCore, EventSink, ImageService};

/// Asks the UI thread to render. Called from any thread.
pub type Notifier = Box<dyn Fn() + Send + Sync>;

pub struct Controller {
    state: Mutex<AppState>,
    pub(crate) core: Arc<AppCore>,
    pub(crate) images: Arc<ImageService>,
    pub(crate) rt: tokio::runtime::Handle,
    notify: Mutex<Option<Notifier>>,
    render_pending: AtomicBool,
    /// Device for the fast DPI poll (`tuxrazer_app::poll_dpi`).
    dpi_target: tokio::sync::watch::Sender<Option<String>>,
    /// False while the window is hidden (tray).
    window_shown: AtomicBool,
    diag_runner: Mutex<crate::diagnostics::DiagRunner>,
}

impl Controller {
    pub fn new(
        core: Arc<AppCore>,
        images: Arc<ImageService>,
        rt: tokio::runtime::Handle,
    ) -> Arc<Self> {
        let simulated = core.provider.name() == "mock";
        Arc::new(Self {
            state: Mutex::new(AppState::new(simulated)),
            core,
            images,
            rt,
            notify: Mutex::new(None),
            render_pending: AtomicBool::new(false),
            dpi_target: tokio::sync::watch::channel(None).0,
            window_shown: AtomicBool::new(true),
            diag_runner: Mutex::new(crate::diagnostics::default_runner()),
        })
    }

    pub(crate) fn core(&self) -> &Arc<AppCore> {
        &self.core
    }

    pub(crate) fn images(&self) -> &Arc<ImageService> {
        &self.images
    }

    pub(crate) fn rt(&self) -> &tokio::runtime::Handle {
        &self.rt
    }

    /// Replaces `tuxrazer_diag::run` (tests).
    pub fn set_diagnostics_runner(&self, runner: crate::diagnostics::DiagRunner) {
        *self.diag_runner.lock().unwrap_or_else(|e| e.into_inner()) = runner;
    }

    pub(crate) fn diagnostics_runner(&self) -> crate::diagnostics::DiagRunner {
        self.diag_runner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_notifier(&self, n: Notifier) {
        *self.notify.lock().unwrap_or_else(|e| e.into_inner()) = Some(n);
    }

    pub fn state(&self) -> MutexGuard<'_, AppState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn request_render(&self) {
        if !self.render_pending.swap(true, Ordering::AcqRel)
            && let Some(n) = &*self.notify.lock().unwrap_or_else(|e| e.into_inner())
        {
            n();
        }
    }

    /// Called by the renderer before it reads the state.
    fn rendered(&self) {
        self.render_pending.store(false, Ordering::Release);
    }

    /// Hiding the window (tray) pauses the fast DPI poll.
    pub fn set_window_shown(&self, shown: bool) {
        self.window_shown.store(shown, Ordering::Release);
        self.sync_dpi_target();
    }

    /// Points the fast DPI poll at the device whose DPI is on screen.
    pub(crate) fn sync_dpi_target(&self) {
        let target = if self.window_shown.load(Ordering::Acquire) {
            view::dpi_poll_target(&self.state())
        } else {
            None
        };
        self.dpi_target.send_if_modified(|t| {
            let changed = *t != target;
            *t = target;
            changed
        });
    }

    /// The fast DPI poll's current device (tests).
    pub fn dpi_poll_target(&self) -> Option<String> {
        self.dpi_target.borrow().clone()
    }

    /// Subscribes to provider events, starts the poller and loads.
    pub fn start(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let sink: EventSink = Arc::new(move |ev| {
            if let Some(c) = me.upgrade() {
                let fx = c.state().handle_event(ev);
                c.run_effects(fx);
                c.request_render();
            }
        });
        self.rt.spawn(tuxrazer_app::forward_events(
            self.core.clone(),
            sink.clone(),
        ));
        self.rt.spawn(tuxrazer_app::poll_states(
            self.core.clone(),
            sink.clone(),
            tuxrazer_app::POLL_INTERVAL,
        ));
        self.rt.spawn(tuxrazer_app::poll_dpi(
            self.core.clone(),
            sink,
            self.dpi_target.subscribe(),
            tuxrazer_app::DPI_POLL_INTERVAL,
        ));
        crate::pages::start(self);
        self.reload();
    }

    pub fn run_effects(self: &Arc<Self>, effects: Vec<Effect>) {
        for fx in effects {
            let me = self.clone();
            match fx {
                Effect::Reload => self.reload(),
                Effect::Refresh(id) => {
                    self.rt.spawn(async move { me.refresh(&id).await });
                }
                Effect::LoadPhoto(id) => {
                    self.rt.spawn(async move { me.load_photo(&id).await });
                }
                Effect::LoadLighting(id) => {
                    self.rt.spawn(async move { me.load_lighting(&id).await });
                }
                Effect::LoadRemap(id) => {
                    self.rt.spawn(async move { me.load_remap(&id).await });
                }
            }
        }
    }

    pub fn reload(self: &Arc<Self>) {
        let me = self.clone();
        self.rt.spawn(async move { me.load().await });
    }

    /// Backend status, device list, then every device's state (appStore.load).
    pub async fn load(self: &Arc<Self>) {
        let generation = self.state().begin_load();
        self.request_render();
        let status = self.core.backend_status().await;
        let outcome = if !status.available {
            LoadOutcome::Unavailable(status)
        } else {
            match self.core.list_devices().await {
                Ok(devices) => LoadOutcome::Listed(status, devices),
                Err(e) => LoadOutcome::ListFailed(status, e),
            }
        };
        let fx = self.state().finish_load(generation, outcome);
        self.request_render();
        let (refresh, other): (Vec<_>, Vec<_>) = fx
            .into_iter()
            .partition(|f| matches!(f, Effect::Refresh(_)));
        self.run_effects(other);
        let jobs = refresh.into_iter().filter_map(|f| match f {
            Effect::Refresh(id) => Some(id),
            _ => None,
        });
        futures_join(jobs.map(|id| {
            let me = self.clone();
            async move { me.refresh(&id).await }
        }))
        .await;
    }

    pub async fn refresh(&self, id: &str) {
        self.state().begin_refresh(id);
        self.request_render();
        let result = self.core.device_state(id).await;
        self.state().finish_refresh(id, result);
        self.request_render();
    }

    /// Notes whether the device has an image URL (no network), then loads
    /// the photo only if the user opted in and it is cached or can be
    /// fetched through the existing allow-listed path.
    pub async fn load_photo(&self, id: &str) {
        let generation = self.state().images.generation;
        let url = match self
            .images
            .device_image_url(self.core.provider.as_ref(), id)
            .await
        {
            Ok(u) => u,
            Err(e) => {
                tracing::debug!("No product image for {id}: {}", e.message);
                None
            }
        };
        self.state()
            .images
            .has_url
            .insert(id.to_owned(), url.is_some());
        self.request_render();
        let bytes = match url {
            Some(url) if self.images.prefs().enabled => self.images.load_bytes(&url).await,
            _ => None,
        };
        let photo = match bytes {
            Some((format, bytes)) => {
                tokio::task::spawn_blocking(move || crate::photo::decode(format, &bytes))
                    .await
                    .ok()
                    .flatten()
            }
            None => None,
        };
        let mut s = self.state();
        // The preference changed meanwhile: a newer lookup is on its way.
        if s.images.generation == generation {
            s.set_photo(id, photo);
        }
        drop(s);
        self.request_render();
    }

    async fn apply(
        self: Arc<Self>,
        id: String,
        card: CardKind,
        changes: Vec<tuxrazer_core::SettingChange>,
    ) {
        let mut result = Ok(());
        for change in changes {
            match self.core.apply_setting(&id, &change).await {
                Ok(st) => {
                    self.state().applied(&id, st);
                    self.request_render();
                }
                Err(e) => {
                    let reread = self.state().apply_failed(&id, &e);
                    if reread {
                        self.refresh(&id).await;
                    }
                    result = Err(e);
                    break;
                }
            }
        }
        self.state().finish_apply(&id, card, result);
        self.request_render();
    }

    // ------------------------------------------------ UI-thread entry points

    pub fn navigate(self: &Arc<Self>, view: i32) {
        let view = View::from_index(view);
        self.state().set_view(view);
        crate::pages::entered(self, view);
    }

    pub fn select_device(self: &Arc<Self>, id: &str) {
        let fx = self.state().select(id);
        self.run_effects(fx);
    }

    pub fn select_tab(&self, id: &str) {
        if let Some(t) = Tab::from_id(id) {
            self.state().select_tab(t);
        }
    }

    pub fn retry_device(self: &Arc<Self>) {
        let id = self.state().selected_id.clone();
        if let Some(id) = id {
            self.run_effects(vec![Effect::Refresh(id)]);
        }
    }

    /// Runs `f` on the selected device's drafts if it is connected.
    fn edit(
        &self,
        f: impl FnOnce(
            &mut crate::forms::Forms,
            &tuxrazer_core::Capabilities,
            &tuxrazer_core::DeviceState,
        ),
    ) {
        let mut s = self.state();
        let Some(entry) = s.selected().filter(|e| e.connected).cloned() else {
            return;
        };
        let st = entry.state.clone().unwrap_or_default();
        f(&mut s.forms, &entry.device.capabilities, &st);
    }

    pub fn dpi_select_stage(&self, n: i32) {
        self.edit(|f, _, st| {
            if let Ok(n) = u8::try_from(n) {
                f.dpi.select_stage(n, st.dpi_stages.as_ref());
            }
        });
    }

    pub fn dpi_set_axis(&self, axis: i32, v: f32) {
        self.edit(|f, caps, st| {
            if let Some(dc) = &caps.dpi {
                f.dpi
                    .slide(Axis::from_index(axis), f64::from(v), dc, st.dpi);
            }
        });
    }

    pub fn dpi_text_edited(&self, axis: i32, text: &str) {
        self.edit(|f, caps, st| {
            if let Some(dc) = &caps.dpi {
                f.dpi.text_edited(Axis::from_index(axis), text, dc, st.dpi);
            }
        });
    }

    pub fn dpi_text_committed(&self, axis: i32, text: &str) {
        self.edit(|f, caps, st| {
            if let Some(dc) = &caps.dpi {
                f.dpi
                    .text_committed(Axis::from_index(axis), text, dc, st.dpi);
            }
        });
    }

    pub fn dpi_set_locked(&self, on: bool) {
        self.edit(|f, caps, st| {
            if let Some(dc) = &caps.dpi {
                f.dpi.set_locked(on, dc, st.dpi);
            }
        });
    }

    pub fn poll_select(&self, hz: i32) {
        self.edit(|f, caps, _| {
            if let Ok(hz) = u32::try_from(hz)
                && caps.poll_rates.contains(&hz)
            {
                f.poll.select(hz);
            }
        });
    }

    pub fn power_set_idle(&self, v: f32) {
        self.edit(|f, caps, _| {
            if let Some(r) = &caps.idle_time {
                let step = crate::forms::idle_step(r);
                f.power
                    .set_idle(crate::forms::snap_range(f64::from(v), r, step));
            }
        });
    }

    pub fn power_set_threshold(&self, v: f32) {
        self.edit(|f, caps, _| {
            if let Some(r) = &caps.low_battery_threshold {
                f.power
                    .set_threshold(crate::forms::snap_range(f64::from(v), r, 1));
            }
        });
    }

    pub fn revert(&self, card: CardKind) {
        self.state().forms.revert(card);
    }

    /// Sends the card's drafts, after checking them with tuxrazer-core.
    pub fn apply_card(self: &Arc<Self>, card: CardKind) {
        let mut s = self.state();
        let Some(entry) = s.selected().filter(|e| e.connected).cloned() else {
            return;
        };
        let caps = &entry.device.capabilities;
        let st = entry.state.clone().unwrap_or_default();
        let changes = match card {
            CardKind::Dpi => match &caps.dpi {
                Some(dc) => s.forms.dpi.changes(dc, st.dpi, st.dpi_stages.as_ref()),
                None => vec![],
            },
            CardKind::Poll => s.forms.poll.changes(st.poll_rate),
            CardKind::Power => s
                .forms
                .power
                .changes(st.idle_time, st.low_battery_threshold),
        };
        if changes.is_empty() {
            return;
        }
        let id = entry.device.id.clone();
        if let Err(e) = validate_all(caps, &changes) {
            s.forms.card_mut(card).settle(Err(e));
            return;
        }
        if !s.begin_apply(&id, card) {
            return;
        }
        drop(s);
        self.rt.spawn(self.clone().apply(id, card, changes));
    }
}

/// Awaits all futures concurrently (no extra dependency for join_all).
async fn futures_join<F: std::future::Future<Output = ()> + Send + 'static>(
    futs: impl Iterator<Item = F>,
) {
    let handles: Vec<_> = futs.map(tokio::spawn).collect();
    for h in handles {
        let _ = h.await;
    }
}

// ------------------------------------------------------------------ render

thread_local! {
    static RENDERER: RefCell<Option<Rc<Renderer>>> = const { RefCell::new(None) };
}

/// Owns the window's models and pushes state changes into it. UI thread only.
pub struct Renderer {
    ctrl: Arc<Controller>,
    ui: slint::Weak<AppWindow>,
    last: RefCell<Option<ViewData>>,
    last_photo: RefCell<Option<String>>,
    pages: crate::pages::PagesRenderer,
    devices: Rc<VecModel<DeviceRow>>,
    children: Rc<VecModel<ChildLink>>,
    tabs: Rc<VecModel<TabItem>>,
    stages: Rc<VecModel<StageChip>>,
    poll_options: Rc<VecModel<PollOption>>,
    extra: crate::bridge::Bridge,
}

/// Updates a model in place so unchanged rows keep their elements (and focus).
pub(crate) fn sync_rows<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: &[T]) {
    for (i, r) in rows.iter().enumerate() {
        if i < model.row_count() {
            if model.row_data(i).as_ref() != Some(r) {
                model.set_row_data(i, r.clone());
            }
        } else {
            model.push(r.clone());
        }
    }
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
}

impl Renderer {
    pub fn render(&self) {
        self.ctrl.rendered();
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let (v, photo, pages) = {
            let s = self.ctrl.state();
            let v = view::build(&s);
            let photo = v
                .photo_id
                .as_ref()
                .and_then(|id| s.photos.get(id).cloned().flatten());
            (v, photo, crate::pages::build(&s))
        };
        self.pages.apply(&ui, pages);
        let mut last = self.last.borrow_mut();
        let old = last.take().unwrap_or_default();
        macro_rules! set {
            ($field:ident, $setter:ident) => {
                if old.$field != v.$field {
                    ui.$setter(v.$field.clone());
                }
            };
        }
        set!(view, set_view);
        set!(simulated, set_simulated);
        set!(daemon, set_daemon);
        set!(banner, set_banner);
        set!(devices_loading, set_devices_loading);
        set!(backend_down, set_backend_down);
        set!(device_count, set_device_count);
        set!(page, set_page);
        set!(header, set_header);
        set!(body, set_body);
        set!(dpi, set_dpi);
        set!(poll, set_poll);
        set!(battery, set_battery);
        set!(power, set_power);
        sync_rows(&self.devices, &v.devices);
        sync_rows(&self.children, &v.children);
        sync_rows(&self.tabs, &v.tabs);
        sync_rows(&self.stages, &v.dpi_stages);
        sync_rows(&self.poll_options, &v.poll_options);
        self.extra.render(&ui, &self.ctrl);
        if *self.last_photo.borrow() != v.photo_id {
            *self.last_photo.borrow_mut() = v.photo_id.clone();
            ui.set_photo(
                photo
                    .map(|p| slint::Image::from_rgba8(p.pixels))
                    .unwrap_or_default(),
            );
        }
        *last = Some(v);
        self.ctrl.sync_dpi_target();
    }
}

/// Renders now if called on the UI thread with a window attached.
pub fn render_now() {
    if let Some(r) = RENDERER.with(|r| r.borrow().clone()) {
        r.render();
    }
}

/// Wires the window's callbacks to the controller and installs the
/// renderer. With `threaded`, background tasks render through the Slint
/// event loop; otherwise call `render_now` yourself (tests).
pub fn attach(ui: &AppWindow, ctrl: &Arc<Controller>, threaded: bool) -> Rc<Renderer> {
    let r = Rc::new(Renderer {
        ctrl: ctrl.clone(),
        ui: ui.as_weak(),
        last: RefCell::new(None),
        last_photo: RefCell::new(None),
        pages: crate::pages::PagesRenderer::default(),
        devices: Rc::new(VecModel::default()),
        children: Rc::new(VecModel::default()),
        tabs: Rc::new(VecModel::default()),
        stages: Rc::new(VecModel::default()),
        poll_options: Rc::new(VecModel::default()),
        extra: crate::bridge::Bridge::new(ui),
    });
    ui.set_devices(ModelRc::from(r.devices.clone()));
    ui.set_children(ModelRc::from(r.children.clone()));
    ui.set_tabs(ModelRc::from(r.tabs.clone()));
    ui.set_dpi_stages(ModelRc::from(r.stages.clone()));
    ui.set_poll_options(ModelRc::from(r.poll_options.clone()));
    r.pages.attach(ui, ctrl);
    RENDERER.with(|slot| *slot.borrow_mut() = Some(r.clone()));

    if threaded {
        ctrl.set_notifier(Box::new(|| {
            if let Err(e) = slint::invoke_from_event_loop(render_now) {
                tracing::debug!("Render request dropped: {e}");
            }
        }));
    }

    macro_rules! on {
        ($setter:ident, |$c:ident $(, $arg:ident : $t:ty)*| $body:expr) => {{
            let $c = ctrl.clone();
            ui.$setter(move |$($arg: $t),*| {
                $body;
                render_now();
            });
        }};
    }
    on!(on_navigate, |c, v: i32| c.navigate(v));
    on!(on_select_device, |c, id: slint::SharedString| c
        .select_device(&id));
    on!(on_select_tab, |c, id: slint::SharedString| c
        .select_tab(&id));
    on!(on_reload, |c| c.reload());
    on!(on_retry_device, |c| c.retry_device());
    on!(on_dpi_select_stage, |c, n: i32| c.dpi_select_stage(n));
    on!(on_dpi_set_axis, |c, a: i32, v: f32| c.dpi_set_axis(a, v));
    on!(on_dpi_text_edited, |c, a: i32, t: slint::SharedString| c
        .dpi_text_edited(a, &t));
    on!(
        on_dpi_text_committed,
        |c, a: i32, t: slint::SharedString| c.dpi_text_committed(a, &t)
    );
    on!(on_dpi_set_locked, |c, on: bool| c.dpi_set_locked(on));
    on!(on_dpi_apply, |c| c.apply_card(CardKind::Dpi));
    on!(on_dpi_revert, |c| c.revert(CardKind::Dpi));
    on!(on_poll_select, |c, hz: i32| c.poll_select(hz));
    on!(on_poll_apply, |c| c.apply_card(CardKind::Poll));
    on!(on_poll_revert, |c| c.revert(CardKind::Poll));
    on!(on_power_set_idle, |c, v: f32| c.power_set_idle(v));
    on!(on_power_set_threshold, |c, v: f32| c.power_set_threshold(v));
    on!(on_power_apply, |c| c.apply_card(CardKind::Power));
    on!(on_power_revert, |c| c.revert(CardKind::Power));
    crate::bridge::wire(ui, ctrl);

    r.render();
    r
}
