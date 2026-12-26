// SPDX-License-Identifier: GPL-3.0-or-later
//! Headless smoke test of the Profiles and Diagnostics views and the
//! product-image prompt, on the mock provider. No network: the image
//! fetcher is a fake that counts requests.

use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::{ComponentHandle, Model};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tuxrazer_app::images::{Fetched, Fetcher};
use tuxrazer_core::images::ImagePrefs;
use tuxrazer_core::profiles::ProfileStore;
use tuxrazer_core::{
    CheckStatus, DeviceProvider, DiagnosticCheck, DiagnosticReport, Distro, FixHint, SettingChange,
};
use tuxrazer_gui::state::{AppState, Phase};
use tuxrazer_gui::ui::{AppWindow, Pages};
use tuxrazer_gui::{Controller, attach, render_now};
use tuxrazer_mock::{MockProvider, fixtures};

const IMAGE_URL: &str = "https://dl.razerzone.com/src/0000/mock-cobra.png";

struct FakeFetcher {
    calls: Arc<AtomicUsize>,
}

impl Fetcher for FakeFetcher {
    fn get(&self, url: &str) -> Result<Fetched, String> {
        assert_eq!(url, IMAGE_URL);
        self.calls.fetch_add(1, Ordering::SeqCst);
        let img = image::RgbaImage::from_pixel(8, 6, image::Rgba([40, 200, 40, 255]));
        let mut body = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut body),
            image::ImageFormat::Png,
        )
        .map_err(|e| e.to_string())?;
        Ok(Fetched {
            content_type: Some("image/png".into()),
            body,
        })
    }
}

fn wait_for(ctrl: &Controller, what: &str, cond: impl Fn(&AppState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond(&ctrl.state()) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
    render_now();
}

fn find(ui: &AppWindow, label: &str) -> ElementHandle {
    ElementHandle::find_by_accessible_label(ui, label)
        .filter(|h| h.accessible_enabled() != Some(false))
        .find(|h| h.accessible_role() != Some(AccessibleRole::Text))
        .unwrap_or_else(|| panic!("no enabled element labelled {label:?}"))
}

fn click(ui: &AppWindow, label: &str) {
    find(ui, label).invoke_accessible_default_action();
    render_now();
}

fn exists(ui: &AppWindow, label: &str) -> bool {
    ElementHandle::find_by_accessible_label(ui, label)
        .next()
        .is_some()
}

fn diag_report() -> DiagnosticReport {
    let check = |id: &str, title: &str, status, fix| DiagnosticCheck {
        id: id.into(),
        title: title.into(),
        status,
        detail: format!("{title}: detail"),
        fix,
    };
    DiagnosticReport {
        distro: Distro::Arch,
        generated_at: "2026-12-26T21:05:03Z".into(),
        checks: vec![
            check(
                "dbus.session",
                "Session bus reachable",
                CheckStatus::Pass,
                None,
            ),
            check(
                "daemon.running",
                "OpenRazer daemon running",
                CheckStatus::Fail,
                Some(FixHint {
                    summary: "Start the daemon.".into(),
                    commands: vec!["systemctl --user enable --now openrazer-daemon.service".into()],
                    requires_root: false,
                }),
            ),
            check(
                "remap.hardening",
                "input-remapper D-Bus access",
                CheckStatus::Warn,
                Some(FixHint {
                    summary: "Limit input-remapper's D-Bus interface.".into(),
                    commands: vec![
                        "printf '%s\\n' '<busconfig/>' | sudo tee /etc/dbus-1/system.d/x.conf"
                            .into(),
                        "sudo systemctl reload dbus".into(),
                    ],
                    requires_root: true,
                }),
            ),
            check(
                "remap.gestures",
                "Mouse gestures",
                CheckStatus::Skipped,
                None,
            ),
        ],
    }
}

#[test]
fn profiles_diagnostics_and_image_prompt() {
    i_slint_backend_testing::init_no_event_loop();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _guard = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    let mock = MockProvider::new();
    mock.set_image_url(fixtures::COBRA_ID, Some(IMAGE_URL));
    let core = Arc::new(tuxrazer_app::AppCore::new(
        Arc::new(mock.clone()),
        Ok(ProfileStore::new(dir.path().join("profiles"))),
    ));
    let fetches = Arc::new(AtomicUsize::new(0));
    let images = Arc::new(tuxrazer_app::ImageService::new(
        Some(dir.path().join("images.json")),
        None,
        Arc::new(FakeFetcher {
            calls: fetches.clone(),
        }),
    ));

    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1280.0, 820.0));
    ui.show().unwrap();
    let ctrl = Controller::new(core, images, rt.handle().clone());
    let runs = Arc::new(AtomicUsize::new(0));
    let r = runs.clone();
    ctrl.set_diagnostics_runner(Arc::new(move || {
        r.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { diag_report() })
    }));
    let _renderer = attach(&ui, &ctrl, false);
    ctrl.start();
    wait_for(&ctrl, "devices", |s| {
        s.phase == Phase::Ready
            && s.devices.iter().all(|e| e.state.is_some())
            && s.images.prefs.is_some()
    });
    let pages = ui.global::<Pages>();

    // --- Image prompt: Not now.
    find(
        &ui,
        "Cobra HyperSpeed (mock), Mouse, Connected via wireless receiver, battery 78%",
    )
    .invoke_accessible_default_action();
    wait_for(&ctrl, "image lookup", |s| {
        s.images.has_url.contains_key(fixtures::COBRA_ID)
    });
    assert!(pages.get_image_prompt().shown);
    assert!(exists(&ui, "Product images"));
    click(&ui, "Not now");
    wait_for(&ctrl, "prefs saved", |s| {
        !s.images.busy && s.images.prefs.is_some_and(|p| p.asked)
    });
    assert!(!pages.get_image_prompt().shown);
    assert!(!ctrl.state().images.enabled());
    assert!(!ui.get_header().has_photo);
    assert_eq!(fetches.load(Ordering::SeqCst), 0, "nothing downloaded");

    // --- Image prompt: Show (as on a first run again).
    std::fs::remove_file(dir.path().join("images.json")).unwrap();
    ctrl.state().images.prefs = Some(ImagePrefs::default());
    render_now();
    assert!(pages.get_image_prompt().shown);
    assert_eq!(fetches.load(Ordering::SeqCst), 0);
    click(&ui, "Show");
    wait_for(&ctrl, "photo", |s| {
        s.photos
            .get(fixtures::COBRA_ID)
            .is_some_and(|p| p.is_some())
    });
    assert!(!pages.get_image_prompt().shown);
    assert!(ui.get_header().has_photo);
    assert_eq!(fetches.load(Ordering::SeqCst), 1);

    // --- Profiles: save the Cobra's settings.
    click(&ui, "Profiles");
    assert_eq!(ui.get_page().kind, "profiles");
    wait_for(&ctrl, "profile list", |s| s.profiles.list.is_some());
    assert!(pages.get_profiles().empty);
    let cobra = ctrl
        .state()
        .devices
        .iter()
        .filter(|e| e.connected)
        .position(|e| e.device.id == fixtures::COBRA_ID)
        .unwrap();
    pages.invoke_save_device(cobra as i32);
    find(&ui, "Profile name").set_accessible_value("Desk");
    render_now();
    assert_eq!(pages.get_profiles().save_name, "Desk");
    assert!(pages.get_profiles().can_save);
    click(&ui, "Save profile");
    wait_for(&ctrl, "saved profile", |s| {
        s.profiles.list.as_ref().is_some_and(|l| l.len() == 1)
    });
    assert_eq!(pages.get_profiles().saved, "Desk");
    assert_eq!(pages.get_profile_rows().row_count(), 1);
    let row = pages.get_profile_rows().row_data(0).unwrap();
    assert_eq!(row.name, "Desk");
    assert_eq!(row.target_index, cobra as i32);

    // Change the polling rate behind TuxRazer's back, then apply.
    let saved_rate = rt
        .block_on(mock.device_state(fixtures::COBRA_ID))
        .unwrap()
        .poll_rate
        .unwrap();
    let other = if saved_rate == 125 { 500 } else { 125 };
    rt.block_on(mock.apply(fixtures::COBRA_ID, &SettingChange::PollRate { hz: other }))
        .unwrap();
    click(&ui, "Apply Desk");
    wait_for(&ctrl, "apply report", |s| {
        s.profiles
            .items
            .get(&row.id.to_string())
            .is_some_and(|i| i.report.is_some())
    });
    let row = pages.get_profile_rows().row_data(0).unwrap();
    assert!(row.has_report && !row.report_failed);
    assert_eq!(row.applied_count, 1, "{}", row.report_title);
    assert!(row.report_title.contains("1 applied"));
    assert!(row.report_title.contains("0 failed"));
    assert!(row.applied.contains("Polling rate"));
    assert!(row.unchanged_count > 0);
    assert!(exists(&ui, &format!("Apply report: {}", row.report_title)));
    // The re-read state reached the device page (StateChanged).
    assert_eq!(
        ctrl.state()
            .entry(fixtures::COBRA_ID)
            .and_then(|e| e.state.as_ref())
            .and_then(|s| s.poll_rate),
        Some(saved_rate)
    );

    // Rename, then delete after confirming.
    click(&ui, "Rename Desk");
    find(&ui, "New name for Desk").set_accessible_value("Late");
    render_now();
    click(&ui, "Save name");
    wait_for(&ctrl, "rename", |s| {
        s.profiles
            .list
            .as_ref()
            .is_some_and(|l| l.first().is_some_and(|p| p.name == "Late"))
    });
    click(&ui, "Delete Late");
    assert!(pages.get_profile_rows().row_data(0).unwrap().confirm_delete);
    click(&ui, "Cancel");
    assert!(!pages.get_profile_rows().row_data(0).unwrap().confirm_delete);
    click(&ui, "Delete Late");
    click(&ui, "Delete");
    wait_for(&ctrl, "delete", |s| {
        s.profiles.list.as_ref().is_some_and(|l| l.is_empty())
    });
    assert!(pages.get_profiles().empty);

    // --- Diagnostics.
    click(&ui, "Diagnostics");
    assert_eq!(ui.get_page().kind, "diagnostics");
    wait_for(&ctrl, "diagnostics", |s| s.diag.report.is_some());
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    assert_eq!(pages.get_diag_rows().row_count(), 4);
    assert_eq!(
        pages.get_diag().summary,
        "1 passed, 1 warnings, 1 failed, 1 skipped."
    );
    assert_eq!(pages.get_diag().distro, "Arch Linux (or derivative)");
    assert!(exists(&ui, "OpenRazer daemon running"));
    let hardening = pages.get_diag_rows().row_data(2).unwrap();
    assert!(hardening.requires_root);
    assert!(hardening.script.contains("sudo systemctl reload dbus"));
    click(&ui, "Copy commands for OpenRazer daemon running");
    assert!(pages.get_diag_rows().row_data(1).unwrap().copied);
    assert!(pages.get_diag().images_enabled);
    click(&ui, "Show product images from Razer's servers");
    wait_for(&ctrl, "images off", |s| {
        !s.images.busy && !s.images.enabled()
    });
    assert!(!pages.get_diag().images_enabled);
    click(&ui, "Run again");
    wait_for(&ctrl, "second run", |s| !s.diag.running);
    assert_eq!(runs.load(Ordering::SeqCst), 2);

    // "Open diagnostics" from the backend-down banner.
    click(&ui, "Devices");
    mock.set_backend_available(false);
    wait_for(&ctrl, "backend down", |s| s.backend_down);
    click(&ui, "Open diagnostics");
    assert_eq!(ui.get_page().kind, "diagnostics");
}
