// SPDX-License-Identifier: GPL-3.0-or-later
//! `tuxrazer-gui`: the native TuxRazer window.
//!
//! Backend: winit, rendering with FemtoVG (OpenGL) and falling back to
//! Slint's software renderer if no GL context can be created. Override with
//! the `SLINT_BACKEND` environment variable, e.g. `SLINT_BACKEND=winit-software`
//! to force the software renderer. `TUXRAZER_PROVIDER=mock` selects the
//! simulated devices, as in the Tauri app.

use slint::ComponentHandle;
use std::os::unix::fs::MetadataExt;
use tuxrazer_gui::{Controller, attach, ui::AppWindow};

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
    let (core, images) = tuxrazer_app::open_default();

    let ui = match AppWindow::new() {
        Ok(ui) => ui,
        Err(e) => {
            eprintln!("Cannot open the window: {e}");
            std::process::exit(1);
        }
    };
    let ctrl = Controller::new(core, images, rt.handle().clone());
    let _renderer = attach(&ui, &ctrl, true);
    ctrl.start();
    if let Err(e) = ui.run() {
        eprintln!("TuxRazer stopped: {e}");
        std::process::exit(1);
    }
}
