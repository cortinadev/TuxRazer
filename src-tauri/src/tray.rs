// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional system tray. Skipped when no StatusNotifier host is running
//! (e.g. Hyprland without a bar tray); closing the window then quits.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager};

const SNI_WATCHER: &str = "org.kde.StatusNotifierWatcher";

#[derive(Default)]
pub struct TrayState {
    present: AtomicBool,
    icon: Mutex<Option<TrayIcon>>,
}

impl TrayState {
    pub fn present(&self) -> bool {
        self.present.load(Ordering::Acquire)
    }
}

async fn sni_host_available() -> bool {
    let check = async {
        let conn = zbus::Connection::session().await.ok()?;
        let dbus = zbus::fdo::DBusProxy::new(&conn).await.ok()?;
        let name = zbus::names::BusName::try_from(SNI_WATCHER).ok()?;
        dbus.name_has_owner(name).await.ok()
    };
    tokio::time::timeout(Duration::from_secs(2), check)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    }
}

fn build(app: &AppHandle) -> tauri::Result<TrayIcon> {
    let toggle = MenuItem::with_id(app, "toggle", "Show/Hide", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle, &quit])?;
    let mut b = TrayIconBuilder::with_id("main")
        .tooltip("TuxRazer")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => toggle_main_window(app),
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)
}

pub fn init(app: &AppHandle) {
    if !tauri::async_runtime::block_on(sni_host_available()) {
        tracing::info!("No StatusNotifier host on the session bus; running without a tray");
        return;
    }
    // libappindicator is loaded at runtime; guard against it being missing.
    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(app)));
    match built {
        Ok(Ok(icon)) => {
            let state = app.state::<TrayState>();
            *state.icon.lock().unwrap_or_else(|e| e.into_inner()) = Some(icon);
            state.present.store(true, Ordering::Release);
        }
        Ok(Err(e)) => tracing::warn!("Cannot create tray icon: {e}; running without a tray"),
        Err(_) => tracing::warn!("Tray support crashed while loading; running without a tray"),
    }
}
