// SPDX-License-Identifier: GPL-3.0-or-later
//! Renders the window over the mock provider into a PNG, without a display:
//!   cargo run -p tuxrazer-gui --example snapshot -- out.png [device-id] [tab]
//! `SNAPSHOT_PHOTO=<png>` shows that image as the selected device's photo;
//! `SNAPSHOT_PHOTO_URL=<url>` sets the URL it came from (photo calibration);
//! `SNAPSHOT_STATIC=<#hex>` applies that static colour to All LEDs (mock);
//! `SNAPSHOT_REMAP=mouse|keys` shows a sample Buttons tab (no input-remapper);
//! `SNAPSHOT_EDIT=<code>[:kind]` opens its binding editor; `SNAPSHOT_HEIGHT`
//! sets the window height.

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
    let h = std::env::var("SNAPSHOT_HEIGHT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(820u32);
    let w = 1280u32;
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
    // Let the per-device follow-up loads (lighting, remap) finish.
    rt.block_on(tokio::time::sleep(std::time::Duration::from_millis(300)));
    if let Some(id) = args.get(1) {
        if let Ok(url) = std::env::var("SNAPSHOT_PHOTO_URL") {
            let mut s = ctrl.state();
            s.lighting.entry(id.clone()).or_default().image_url = Some(url);
        }
        if let Ok(path) = std::env::var("SNAPSHOT_PHOTO") {
            let bytes = std::fs::read(path).unwrap();
            let photo =
                tuxrazer_gui::photo::decode(tuxrazer_core::images::ImageFormat::Png, &bytes);
            ctrl.state().set_photo(id, photo);
        }
        ctrl.select_device(id);
        if let Ok(hex) = std::env::var("SNAPSHOT_STATIC") {
            let color = tuxrazer_gui::lighting::hex_to_rgb(&hex).expect("hex colour");
            let change = tuxrazer_core::SettingChange::Effect {
                zone: tuxrazer_core::LightingZone::Main,
                effect: tuxrazer_core::Effect::Static { color },
            };
            rt.block_on(ctrl.apply_lighting_changes(id, &[change]))
                .unwrap();
        }
    }
    rt.block_on(tokio::time::sleep(std::time::Duration::from_millis(300)));
    if let (Ok(kind), Some(id)) = (std::env::var("SNAPSHOT_REMAP"), args.get(1)) {
        sample_remap(&mut ctrl.state(), id, &kind);
        if let Ok(edit) = std::env::var("SNAPSHOT_EDIT") {
            let (code, kind) = edit.split_once(':').unwrap_or((&edit, ""));
            ctrl.state().buttons.edit(code);
            if !kind.is_empty() {
                ctrl.editor_kind(kind);
            }
        }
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

/// A Buttons tab as input-remapper would report it, for the picture only.
fn sample_remap(s: &mut tuxrazer_gui::state::AppState, id: &str, kind: &str) {
    use tuxrazer_core::remap::*;
    let input = |code: &str, label: &str, kind: InputKind| RemapInput {
        code: code.into(),
        kind,
        label: label.into(),
        gesture_capable: kind == InputKind::MouseButton,
        requires_driver_mode: false,
    };
    let inputs: Vec<RemapInput> = if kind == "keys" {
        [
            ("KEY_ESC", "Esc"),
            ("KEY_F1", "F1"),
            ("KEY_F2", "F2"),
            ("KEY_CAPSLOCK", "Caps Lock"),
            ("KEY_TAB", "Tab"),
            ("KEY_A", "A"),
            ("KEY_S", "S"),
            ("KEY_LEFTMETA", "Left Super"),
            ("KEY_SPACE", "Space"),
        ]
        .into_iter()
        .map(|(c, l)| input(c, l, InputKind::Key))
        .collect()
    } else {
        let mut v: Vec<RemapInput> = [
            ("BTN_LEFT", "Left button"),
            ("BTN_RIGHT", "Right button"),
            ("BTN_MIDDLE", "Wheel click"),
            ("BTN_SIDE", "Back (side button)"),
            ("BTN_EXTRA", "Forward (side button)"),
        ]
        .into_iter()
        .map(|(c, l)| input(c, l, InputKind::MouseButton))
        .collect();
        for (c, l) in [
            ("KEY_F23", "DPI button (click)"),
            ("KEY_F24", "DPI button (hold)"),
        ] {
            v.push(RemapInput {
                requires_driver_mode: true,
                gesture_capable: c == "KEY_F24",
                ..input(c, l, InputKind::Key)
            });
        }
        v
    };
    let bound = if kind == "keys" {
        "KEY_CAPSLOCK"
    } else {
        "BTN_SIDE"
    };
    let profile = RemapProfile {
        schema_version: REMAP_SCHEMA_VERSION,
        id: "sample".into(),
        name: "Everyday".into(),
        device_id: id.into(),
        bindings: vec![Binding {
            input: bound.into(),
            action: RemapAction::Keys {
                combo: vec!["KEY_LEFTCTRL".into(), "KEY_C".into()],
            },
        }],
        created_at: String::new(),
        updated_at: String::new(),
    };
    let status = RemapStatus {
        installed: true,
        daemon_running: true,
        version: Some("2.1.1".into()),
        gestures_supported: true,
        detail: None,
    };
    let state = DeviceRemapState {
        device_id: id.into(),
        group: Some("Razer".into()),
        inputs,
        active_profile_id: Some("sample".into()),
        injection_state: Some("RUNNING".into()),
        driver_mode: (kind != "keys").then_some(true),
        preset_stale: false,
        dpi_cycle_note: None,
    };
    let generation = s.buttons.generation;
    s.buttons.device_id = Some(id.into());
    s.finish_remap_load(id, generation, Ok((status, state, vec![profile])));
}
