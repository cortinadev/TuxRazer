// SPDX-License-Identifier: GPL-3.0-or-later
//! Headless smoke test of the Buttons tab: assign a key and stop it, over
//! the mock provider, a fake sysfs and a fake input-remapper on a private
//! bus. Skipped when `dbus-daemon` is missing; the real input-remapper and
//! real devices are never touched.

#[path = "../../tuxrazer-remap/tests/support/mod.rs"]
mod support;

use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::bus::{FakeControl, PrivateBus};
use support::sysfs::{FakeSys, HUNTSMAN_ID};
use tuxrazer_core::profiles::ProfileStore;
use tuxrazer_core::remap::RemapAction;
use tuxrazer_gui::state::{AppState, Phase};
use tuxrazer_gui::ui::{AppWindow, RemapBridge, RemapEditor};
use tuxrazer_gui::{Controller, attach, render_now};
use tuxrazer_mock::{MockProvider, fixtures};
use tuxrazer_remap::files::IrConfigDir;
use tuxrazer_remap::sysfs::Sysfs;
use tuxrazer_remap::{ControlClient, DeviceModeClient, RemapConfig, RemapService, RemapStore};

const SHORT: Duration = Duration::from_millis(400);

fn wait_for(ctrl: &Controller, what: &str, cond: impl Fn(&AppState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond(&ctrl.state()) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
    render_now();
}

fn click(ui: &AppWindow, label: &str) {
    let h = ElementHandle::find_by_accessible_label(ui, label)
        .filter(|h| h.accessible_enabled() != Some(false))
        .find(|h| h.accessible_role() != Some(AccessibleRole::Text))
        .unwrap_or_else(|| panic!("no enabled element labelled {label:?}"));
    h.invoke_accessible_default_action();
    render_now();
}

/// One real mouse press and release at the element's centre. Accessible
/// actions bypass pointer handling, so they can't catch a control that
/// needs two clicks.
fn mouse_click(ui: &AppWindow, label: &str) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let h = ElementHandle::find_by_accessible_label(ui, label)
        .filter(|h| h.accessible_enabled() != Some(false))
        .find(|h| h.accessible_role() != Some(AccessibleRole::Text))
        .unwrap_or_else(|| panic!("no enabled element labelled {label:?}"));
    let (pos, size) = (h.absolute_position(), h.size());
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
    render_now();
}

/// A fake input-remapper install (version file and gesture task).
fn install(root: &std::path::Path) {
    let pkg = root.join("usr/lib/python3.14/site-packages/inputremapper");
    std::fs::create_dir_all(pkg.join("injection/macros/tasks")).unwrap();
    std::fs::write(pkg.join("installation_info.py"), "VERSION = \"2.2.1\"\n").unwrap();
    std::fs::write(pkg.join("injection/macros/tasks/gesture.py"), "").unwrap();
}

#[test]
fn assign_and_stop_a_remap() {
    let Some(bus) = PrivateBus::start() else {
        eprintln!("SKIP: dbus-daemon not available");
        return;
    };
    i_slint_backend_testing::init_no_event_loop();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _guard = rt.enter();
    let control = rt.block_on(FakeControl::start(&bus.address));

    // The mock keyboard carries the fake sysfs keyboard's serial.
    let mut kbd = fixtures::huntsman_v2_tkl();
    kbd.device.id = HUNTSMAN_ID.into();
    let mock = MockProvider::with_devices(vec![kbd]);
    let fake = FakeSys::desk();
    let home = tempfile::tempdir().unwrap();
    install(home.path());
    let remap = RemapService::with_config(RemapConfig {
        store: Ok(RemapStore::new(home.path().join("tuxrazer/remaps"))),
        ir_dir: Ok(IrConfigDir::new(home.path().join("input-remapper-2"))),
        sysfs: Sysfs::new(fake.root()),
        install_root: home.path().to_path_buf(),
        path_env: None,
        client: ControlClient::with_address(&bus.address).with_timeouts(SHORT, SHORT),
        device_mode: DeviceModeClient::with_address(&bus.address).with_timeout(SHORT),
        layout_override: Some("us".into()),
    });
    let core = Arc::new(
        tuxrazer_app::AppCore::new(
            Arc::new(mock),
            Ok(ProfileStore::new(home.path().join("profiles"))),
        )
        .with_remap(remap),
    );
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
    ctrl.start();
    wait_for(&ctrl, "devices", |s| s.phase == Phase::Ready);
    wait_for(&ctrl, "remap state", |s| s.buttons_tab());

    mouse_click(&ui, "Buttons");
    assert_eq!(ui.get_body().current_tab, "buttons");
    let v = ui.global::<RemapBridge>().get_view();
    assert_eq!(v.mode, "ready");
    assert_eq!(v.list_kind, "keys");
    assert!(!v.has_draft);

    // New profile.
    click(&ui, "New profile");
    assert_eq!(ui.global::<RemapBridge>().get_view().dialog, "name");
    ui.global::<RemapBridge>().invoke_name_submit("Work".into());
    render_now();
    wait_for(&ctrl, "profile", |s| {
        !s.buttons.busy && s.buttons.draft.is_some()
    });

    // Caps Lock sends Esc.
    ui.global::<RemapBridge>().invoke_key_query("caps".into());
    render_now();
    mouse_click(&ui, "Edit Caps Lock");
    assert!(ui.global::<RemapEditor>().get_view().open);
    mouse_click(&ui, "Key or combination");
    mouse_click(&ui, "Choose from list for Keys to send");
    ui.global::<RemapEditor>()
        .invoke_picker_query("KEY_ESC".into());
    render_now();
    mouse_click(&ui, "Add key");
    {
        let s = ctrl.state();
        let e = s.buttons.editor.as_ref().unwrap();
        assert_eq!(e.combo, ["KEY_ESC"]);
    }
    mouse_click(&ui, "Done");
    assert!(!ui.global::<RemapEditor>().get_view().open);
    assert_eq!(
        ctrl.state().buttons.binding("KEY_CAPSLOCK"),
        Some(&RemapAction::Keys {
            combo: vec!["KEY_ESC".into()]
        })
    );

    mouse_click(&ui, "Save and apply");
    wait_for(&ctrl, "apply", |s| !s.buttons.busy);
    assert_eq!(
        ui.global::<RemapBridge>().get_view().message,
        "“Work” is applied."
    );
    assert!(control.call("start_injecting").is_some());
    assert!(ui.global::<RemapBridge>().get_view().can_stop);

    click(&ui, "Stop remapping");
    wait_for(&ctrl, "stop", |s| !s.buttons.busy);
    assert!(control.call("stop_injecting").is_some());
    assert_eq!(
        ui.global::<RemapBridge>().get_view().message,
        "Remapping stopped. The device behaves as normal."
    );
    rt.shutdown_timeout(Duration::from_secs(2));
    drop(bus);
}
