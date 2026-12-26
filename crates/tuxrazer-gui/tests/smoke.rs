// SPDX-License-Identifier: GPL-3.0-or-later
//! Headless smoke test: the real window on Slint's testing backend, driven
//! through accessible labels, over the mock provider.

use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::{ComponentHandle, Model};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tuxrazer_core::DeviceProvider;
use tuxrazer_core::lighting::LightingPrefsStore;
use tuxrazer_core::profiles::ProfileStore;
use tuxrazer_core::{Effect, LightingZone};
use tuxrazer_gui::state::Phase;
use tuxrazer_gui::{Controller, attach, render_now, ui::AppWindow};
use tuxrazer_mock::{MockProvider, fixtures};

fn wait_for(ctrl: &Controller, what: &str, cond: impl Fn(&tuxrazer_gui::state::AppState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond(&ctrl.state()) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
    render_now();
}

fn click(ui: &AppWindow, label: &str) {
    let handles: Vec<_> = ElementHandle::find_by_accessible_label(ui, label)
        .filter(|h| h.accessible_enabled() != Some(false))
        .filter(|h| h.accessible_role() != Some(AccessibleRole::Text))
        .collect();
    assert!(!handles.is_empty(), "no enabled element labelled {label:?}");
    handles[0].invoke_accessible_default_action();
}

/// A real mouse press and release at the element's centre, as a user clicks.
/// Accessible actions bypass pointer handling, so they can't catch a control
/// that needs two clicks.
fn mouse_click(ui: &AppWindow, handle: &ElementHandle) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let pos = handle.absolute_position();
    let size = handle.size();
    let position = slint::LogicalPosition::new(pos.x + size.width / 2.0, pos.y + size.height / 2.0);
    let window = ui.window();
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    window.dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
}

#[test]
fn window_over_mock_provider() {
    i_slint_backend_testing::init_no_event_loop();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _guard = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    let mock = MockProvider::new();
    let core = Arc::new(
        tuxrazer_app::AppCore::new(
            Arc::new(mock.clone()),
            Ok(ProfileStore::new(dir.path().join("profiles"))),
        )
        .with_lighting_prefs(Ok(LightingPrefsStore::new(
            dir.path().join("lighting.json"),
        ))),
    );
    // No prefs file: product images stay off, so no network access.
    let images = Arc::new(tuxrazer_app::ImageService::new(
        None,
        None,
        Arc::new(tuxrazer_app::images::UreqFetcher::new()),
    ));

    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1280.0, 820.0));
    ui.show().unwrap();
    let ctrl = Controller::new(core, images, rt.handle().clone());
    let _renderer = attach(&ui, &ctrl, false);
    assert_eq!(ui.get_page().kind, "loading");

    ctrl.start();
    wait_for(&ctrl, "devices", |s| {
        s.phase == Phase::Ready && s.devices.iter().all(|e| e.state.is_some())
    });
    assert!(ui.get_simulated());
    assert_eq!(ui.get_devices().row_count(), 4);
    assert_eq!(ui.get_daemon().text, "Simulated backend active");
    assert_eq!(ui.get_page().kind, "device");

    // Pick the wireless Cobra in the sidebar.
    let row = ElementHandle::find_by_accessible_label(
        &ui,
        "Cobra HyperSpeed (mock), Mouse, Connected via wireless receiver, battery 78%",
    )
    .next()
    .expect("sidebar row");
    // One real mouse click selects it (regression: overlay FocusScopes used to
    // swallow the first press, so navigation needed a double click).
    mouse_click(&ui, &row);
    render_now();
    assert_eq!(ui.get_header().name, "Cobra HyperSpeed (mock)");
    assert_eq!(ui.get_body().current_tab, "performance");
    assert!(ui.get_dpi().visible && ui.get_poll().visible);

    // Change the polling rate and apply it.
    click(&ui, "500 Hz");
    render_now();
    assert!(ui.get_poll().dirty);
    assert_eq!(ui.get_poll().status, "pending");
    click(&ui, "Apply");
    wait_for(&ctrl, "apply", |s| !s.forms.poll.card.applying());
    assert_eq!(ui.get_poll().status, "applied");
    assert!(!ui.get_poll().dirty);
    let st = rt.block_on(mock.device_state(fixtures::COBRA_ID)).unwrap();
    assert_eq!(st.poll_rate, Some(500));

    // The DPI slider is keyboard/AT operable and snaps to the grid.
    let slider = ElementHandle::find_by_accessible_label(&ui, "DPI")
        .find(|h| h.accessible_role() == Some(AccessibleRole::Slider))
        .expect("DPI slider");
    slider.invoke_accessible_increment_action();
    render_now();
    assert!(ui.get_dpi().dirty);
    let draft = ui.get_dpi().x;

    // The DPI button changes the stage on the mouse: the fast DPI poll
    // shows it, and the unsaved draft stays.
    assert_eq!(ctrl.dpi_poll_target().as_deref(), Some(fixtures::COBRA_ID));
    let stage = |s: &tuxrazer_gui::state::AppState| {
        s.entry(fixtures::COBRA_ID)
            .and_then(|e| e.state.as_ref()?.dpi_stages.as_ref().map(|d| d.active))
    };
    let next = if stage(&ctrl.state()) == Some(1) {
        2
    } else {
        1
    };
    assert!(mock.set_active_stage(fixtures::COBRA_ID, next));
    wait_for(&ctrl, "fast DPI poll", |s| stage(s) == Some(next));
    assert!(ui.get_dpi().dirty);
    assert_eq!(ui.get_dpi().x, draft);
    click(&ui, "Revert");
    render_now();
    assert!(!ui.get_dpi().dirty);

    // Hidden in the tray: no fast poll.
    ctrl.set_window_shown(false);
    assert_eq!(ctrl.dpi_poll_target(), None);
    ctrl.set_window_shown(true);
    assert!(ctrl.dpi_poll_target().is_some());

    // Lighting: a static red on All LEDs.
    click(&ui, "Lighting");
    render_now();
    assert_eq!(ui.get_body().current_tab, "lighting");
    assert_eq!(ctrl.dpi_poll_target(), None, "DPI not on screen");
    let effect = ElementHandle::find_by_accessible_label(&ui, "Effect")
        .find(|h| h.accessible_role() == Some(AccessibleRole::Combobox))
        .expect("effect picker");
    effect.set_accessible_value("Static");
    render_now();
    let chip = ElementHandle::find_by_accessible_label(&ui, "Color #8f9bff, edit color")
        .next()
        .expect("colour chip");
    // Real clicks: the colour chip and swatches sit under FocusScopes too.
    mouse_click(&ui, &chip);
    render_now();
    let red = ElementHandle::find_by_accessible_label(&ui, "Red")
        .next()
        .expect("red swatch");
    mouse_click(&ui, &red);
    render_now();
    click(&ui, "Apply");
    wait_for(&ctrl, "lighting apply", |s| {
        s.lighting_forms
            .zone(LightingZone::Main)
            .is_some_and(|f| !f.card.applying() && f.draft_effect.is_none())
    });
    let st = rt.block_on(mock.device_state(fixtures::COBRA_ID)).unwrap();
    let main = st
        .lighting
        .iter()
        .find(|z| z.zone == LightingZone::Main)
        .unwrap();
    assert_eq!(
        main.effect,
        Some(Effect::Static {
            color: tuxrazer_gui::lighting::SWATCHES[2]
        })
    );

    // The logo gets its own settings back when it stops following.
    // Re-open the tab: the testing backend has no render pass, so rows
    // replaced in place are only re-instantiated with the tab.
    click(&ui, "Performance");
    render_now();
    click(&ui, "Lighting");
    render_now();
    click(&ui, "Same as All LEDs");
    wait_for(&ctrl, "follow switch", |s| {
        s.lighting_forms
            .zone(LightingZone::Logo)
            .is_some_and(|f| !f.switching)
    });
    let prefs = std::fs::read_to_string(dir.path().join("lighting.json")).unwrap();
    assert!(prefs.contains("logo"), "{prefs}");
    let st = rt.block_on(mock.device_state(fixtures::COBRA_ID)).unwrap();
    let logo = st
        .lighting
        .iter()
        .find(|z| z.zone == LightingZone::Logo)
        .unwrap();
    assert!(matches!(logo.effect, Some(Effect::Wave { .. })));

    // Hotplug: unplugging shows the device as disconnected.
    assert!(mock.disconnect(fixtures::COBRA_ID));
    wait_for(&ctrl, "removal", |s| {
        s.entry(fixtures::COBRA_ID).is_some_and(|e| !e.connected)
    });
    assert!(!ui.get_header().connected);

    // Daemon gone: banner and sidebar state.
    mock.set_backend_available(false);
    wait_for(&ctrl, "backend down", |s| s.backend_down);
    assert!(ui.get_banner().shown);
    assert_eq!(ui.get_page().kind, "backend-down");
    assert_eq!(ui.get_daemon().tone, "off");
    mock.set_backend_available(true);
    wait_for(&ctrl, "backend back", |s| {
        !s.backend_down && s.phase == Phase::Ready
    });
    assert_eq!(ui.get_daemon().tone, "on");

    // Other sections (their flows are in smoke_pages.rs).
    click(&ui, "Profiles");
    render_now();
    assert_eq!(ui.get_page().kind, "profiles");
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Save current settings as profile")
            .next()
            .is_some()
    );
    click(&ui, "Devices");
    render_now();
    assert_eq!(ui.get_page().kind, "device");
}
