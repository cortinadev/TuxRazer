// SPDX-License-Identifier: GPL-3.0-or-later
//! `tuxrazer-gui`: the native TuxRazer window.
//!
//! Backend: winit, rendering with FemtoVG (OpenGL) and falling back to
//! Slint's software renderer if no GL context can be created. Override with
//! the `SLINT_BACKEND` environment variable, e.g. `SLINT_BACKEND=winit-software`
//! to force the software renderer. `TUXRAZER_PROVIDER=mock` selects the
//! simulated devices, as in the Tauri app.
//!
//! One instance per session: a second launch asks the first, over the
//! session bus, to show its window and exits. With a tray (StatusNotifier
//! host present) closing the window hides it; otherwise closing quits.

use slint::{CloseRequestResponse, ComponentHandle};
use std::os::unix::fs::MetadataExt;
use tuxrazer_gui::lifecycle::{self, Activation, Claim, CloseAction};
use tuxrazer_gui::ui::{AppWindow, TuxTray};
use tuxrazer_gui::{Controller, attach};

fn running_as_root() -> bool {
    std::fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0)
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    if running_as_root() {
        eprintln!(
            "TuxRazer must not run as root. Run it as your user; device access comes from the OpenRazer group."
        );
        std::process::exit(1);
    }

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("tuxrazer-rt")
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Cannot start the async runtime: {e}");
            std::process::exit(1);
        }
    };
    // Providers and the image service may spawn tasks on creation.
    let _guard = rt.enter();

    let activation = Activation::default();
    let _bus = match rt.block_on(lifecycle::claim(activation.clone())) {
        Claim::Primary(conn) => Some(conn),
        Claim::Secondary => {
            eprintln!("TuxRazer is already running; showing its window.");
            return;
        }
        Claim::NoBus => None,
    };
    let (core, images) = tuxrazer_app::open_default();

    let ui = match AppWindow::new() {
        Ok(ui) => ui,
        Err(e) => {
            eprintln!("Cannot open the window: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = slint::set_xdg_app_id(lifecycle::APP_ID) {
        tracing::warn!("Cannot set the app id: {e}");
    }
    let ctrl = Controller::new(core, images, rt.handle().clone());
    let weak = ui.as_weak();
    let c = ctrl.clone();
    activation.set(move || {
        let c = c.clone();
        let _ = weak.upgrade_in_event_loop(move |ui| {
            lifecycle::raise(ui.window());
            c.set_window_shown(true);
        });
    });

    let tray = if rt.block_on(lifecycle::sni_host_available()) {
        match TuxTray::new() {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::warn!("Cannot create the tray icon: {e}; running without a tray");
                None
            }
        }
    } else {
        tracing::info!("No StatusNotifier host on the session bus; running without a tray");
        None
    };
    if let Some(t) = &tray {
        let weak = ui.as_weak();
        let c = ctrl.clone();
        t.on_toggle(move || {
            if let Some(ui) = weak.upgrade() {
                lifecycle::toggle(ui.window());
                let w = ui.window();
                c.set_window_shown(w.is_visible() && !w.is_minimized());
            }
        });
        t.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
    }
    let action = lifecycle::close_action(tray.is_some());
    let c = ctrl.clone();
    ui.window().on_close_requested(move || {
        if action == CloseAction::Quit {
            let _ = slint::quit_event_loop();
        }
        c.set_window_shown(false);
        CloseRequestResponse::HideWindow
    });

    let _renderer = attach(&ui, &ctrl, true);
    ctrl.start();
    if let Err(e) = ui.show() {
        eprintln!("Cannot open the window: {e}");
        std::process::exit(1);
    }
    if let Err(e) = slint::run_event_loop_until_quit() {
        eprintln!("TuxRazer stopped: {e}");
        std::process::exit(1);
    }
    drop(tray);
}
