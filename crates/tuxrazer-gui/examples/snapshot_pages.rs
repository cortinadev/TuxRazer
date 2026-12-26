// SPDX-License-Identifier: GPL-3.0-or-later
//! Renders the Profiles or Diagnostics view, or a device page with the
//! product-image prompt, over the mock provider into a PNG:
//!   cargo run -p tuxrazer-gui --example snapshot_pages -- profiles|diagnostics|prompt out.png
//! Diagnostics shows a canned report; nothing is probed or downloaded.

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize, Rgb8Pixel};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use tuxrazer_core::images::ImagePrefs;
use tuxrazer_core::profiles::ProfileStore;
use tuxrazer_core::{
    CheckStatus, DeviceProvider, DiagnosticCheck, DiagnosticReport, Distro, FixHint, SettingChange,
};
use tuxrazer_gui::{Controller, attach, render_now, ui::AppWindow};
use tuxrazer_mock::fixtures;

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

fn report() -> DiagnosticReport {
    let check = |id: &str, title: &str, status, detail: &str, fix| DiagnosticCheck {
        id: id.into(),
        title: title.into(),
        status,
        detail: detail.into(),
        fix,
    };
    DiagnosticReport {
        distro: Distro::Arch,
        generated_at: "2026-12-26T21:05:03Z".into(),
        checks: vec![
            check(
                "dbus.session",
                "Session D-Bus reachable",
                CheckStatus::Pass,
                "Connected to the session bus.",
                None,
            ),
            check(
                "groups.plugdev",
                "User is in the plugdev group",
                CheckStatus::Fail,
                "Your user is not in plugdev, so the daemon cannot open the devices.",
                Some(FixHint {
                    summary: "Add your user to plugdev, then log out and back in.".into(),
                    commands: vec!["sudo gpasswd -a \"$USER\" plugdev".into()],
                    requires_root: true,
                }),
            ),
            check(
                "daemon.running",
                "OpenRazer daemon running",
                CheckStatus::Warn,
                "org.razer is not on the session bus.",
                Some(FixHint {
                    summary: "Start the daemon for your session.".into(),
                    commands: vec!["systemctl --user enable --now openrazer-daemon.service".into()],
                    requires_root: false,
                }),
            ),
            check(
                "remap.gestures",
                "Mouse gestures",
                CheckStatus::Skipped,
                "input-remapper is not installed.",
                None,
            ),
        ],
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let what = args.first().cloned().unwrap_or_else(|| "profiles".into());
    let out = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| format!("{what}.png"));
    let (w, h) = (1280u32, 820u32);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    window.set_size(PhysicalSize::new(w, h));
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    let _g = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    let mock = tuxrazer_mock::MockProvider::new();
    let core = Arc::new(tuxrazer_app::AppCore::new(
        Arc::new(mock.clone()),
        Ok(ProfileStore::new(dir.path().join("profiles"))),
    ));
    let images = Arc::new(tuxrazer_app::ImageService::new(
        None,
        None,
        Arc::new(tuxrazer_app::images::UreqFetcher::new()),
    ));
    let ui = AppWindow::new().unwrap();
    let ctrl = Controller::new(core.clone(), images, rt.handle().clone());
    ctrl.set_diagnostics_runner(Arc::new(|| Box::pin(async { report() })));
    let _r = attach(&ui, &ctrl, false);
    rt.block_on(ctrl.load());
    let settle = || std::thread::sleep(Duration::from_millis(300));

    match what.as_str() {
        "profiles" => {
            for name in ["Desk", "Night"] {
                let p = rt
                    .block_on(core.profile_from_device(fixtures::COBRA_ID, name))
                    .unwrap();
                core.save_profile(&p).unwrap();
            }
            rt.block_on(mock.apply(fixtures::COBRA_ID, &SettingChange::PollRate { hz: 125 }))
                .unwrap();
            ctrl.navigate(1);
            settle();
            let id = ctrl
                .state()
                .profiles
                .list
                .as_ref()
                .and_then(|l| l.iter().find(|p| p.name == "Desk").map(|p| p.id.clone()))
                .unwrap();
            ui.global::<tuxrazer_gui::ui::Pages>()
                .invoke_apply(id.into());
            settle();
        }
        "diagnostics" => {
            ctrl.navigate(2);
            settle();
            let mut s = ctrl.state();
            s.images.prefs = Some(ImagePrefs::default());
        }
        _ => {
            ctrl.select_device(fixtures::COBRA_ID);
            settle();
            let mut s = ctrl.state();
            s.images.prefs = Some(ImagePrefs::default());
            s.images.has_url.insert(fixtures::COBRA_ID.into(), true);
        }
    }
    render_now();
    slint::platform::update_timers_and_animations();

    let mut buf = vec![Rgb8Pixel::new(0, 0, 0); (w * h) as usize];
    window.draw_if_needed(|r| {
        r.render(&mut buf, w as usize);
    });
    let raw: Vec<u8> = buf.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    image::RgbImage::from_raw(w, h, raw)
        .unwrap()
        .save(&out)
        .unwrap();
    println!("wrote {out}");
}
