// SPDX-License-Identifier: GPL-3.0-or-later
//! Renders the window over the mock provider into a PNG, without a display:
//!   cargo run -p tuxrazer-gui --example snapshot -- out.png [device-id] [tab]
//! `SNAPSHOT_PHOTO=<png>` shows that image as the selected device's photo.

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{PhysicalSize, Rgb8Pixel};
use std::rc::Rc;
use std::sync::Arc;
use tuxrazer_core::profiles::ProfileStore;
use tuxrazer_gui::{Controller, attach, render_now, ui::AppWindow};

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .first()
        .cloned()
        .unwrap_or_else(|| "snapshot.png".into());
    let (w, h) = (1280u32, 820u32);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    window.set_size(PhysicalSize::new(w, h));
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    let _g = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    let core = Arc::new(tuxrazer_app::AppCore::new(
        Arc::new(tuxrazer_mock::MockProvider::new()),
        Ok(ProfileStore::new(dir.path().join("profiles"))),
    ));
    let images = Arc::new(tuxrazer_app::ImageService::new(
        None,
        None,
        Arc::new(tuxrazer_app::images::UreqFetcher::new()),
    ));
    let ui = AppWindow::new().unwrap();
    let ctrl = Controller::new(core, images, rt.handle().clone());
    let _r = attach(&ui, &ctrl, false);
    rt.block_on(ctrl.load());
    if let Some(id) = args.get(1) {
        if let Ok(path) = std::env::var("SNAPSHOT_PHOTO") {
            let bytes = std::fs::read(path).unwrap();
            let photo =
                tuxrazer_gui::photo::decode(tuxrazer_core::images::ImageFormat::Png, &bytes);
            ctrl.state().set_photo(id, photo);
        }
        ctrl.select_device(id);
    }
    if let Some(tab) = args.get(2) {
        ctrl.select_tab(tab);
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
