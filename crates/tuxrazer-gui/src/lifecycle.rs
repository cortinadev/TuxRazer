// SPDX-License-Identifier: GPL-3.0-or-later
//! Window and app lifecycle: app id, single instance over the session bus,
//! optional tray (src-tauri/src/tray.rs semantics) and close behaviour.

use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Wayland app_id and X11 WM_CLASS; matches `StartupWMClass` in the
/// desktop file.
pub const APP_ID: &str = "tuxrazer";
/// Well-known name held by the running instance.
pub const BUS_NAME: &str = "io.github.cortinadev.TuxRazer";
pub const OBJECT_PATH: &str = "/io/github/cortinadev/TuxRazer";
const SNI_WATCHER: &str = "org.kde.StatusNotifierWatcher";
const BUS_TIMEOUT: Duration = Duration::from_secs(2);

type Activate = Box<dyn Fn() + Send + Sync>;

/// What a second launch asks the running instance to do.
#[derive(Clone, Default)]
pub struct Activation(Arc<Mutex<Option<Activate>>>);

impl Activation {
    pub fn set(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f));
    }

    fn fire(&self) {
        if let Some(f) = &*self.0.lock().unwrap_or_else(|e| e.into_inner()) {
            f();
        }
    }
}

struct Instance {
    activation: Activation,
}

#[zbus::interface(name = "io.github.cortinadev.TuxRazer")]
impl Instance {
    /// Shows and focuses the window.
    fn activate(&self) {
        self.activation.fire();
    }
}

pub enum Claim {
    /// This is the only instance; keep the connection to hold the name.
    Primary(zbus::Connection),
    /// Another instance was asked to show itself.
    Secondary,
    /// No session bus: run without single-instance.
    NoBus,
}

/// Takes `BUS_NAME`, or asks its owner to activate.
pub async fn claim(activation: Activation) -> Claim {
    match tokio::time::timeout(BUS_TIMEOUT * 2, claim_inner(activation)).await {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => {
            tracing::warn!("Single instance unavailable: {e}");
            Claim::NoBus
        }
        Err(_) => {
            tracing::warn!("Single instance unavailable: session bus timed out");
            Claim::NoBus
        }
    }
}

async fn claim_inner(activation: Activation) -> zbus::Result<Claim> {
    use zbus::fdo::{RequestNameFlags, RequestNameReply};
    let conn = zbus::Connection::session().await?;
    conn.object_server()
        .at(OBJECT_PATH, Instance { activation })
        .await?;
    let taken = match conn
        .request_name_with_flags(BUS_NAME, RequestNameFlags::DO_NOT_QUEUE)
        .await
    {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => false,
        Ok(_) | Err(zbus::Error::NameTaken) => true,
        Err(e) => return Err(e),
    };
    if !taken {
        return Ok(Claim::Primary(conn));
    }
    // Another instance owns the name: ask it to show itself, then leave
    // even if it does not answer.
    if let Err(e) = conn
        .call_method(Some(BUS_NAME), OBJECT_PATH, Some(BUS_NAME), "Activate", &())
        .await
    {
        tracing::warn!("The running instance did not answer: {e}");
    }
    Ok(Claim::Secondary)
}

/// Whether a StatusNotifier host (tray) runs on the session bus.
pub async fn sni_host_available() -> bool {
    let check = async {
        let conn = zbus::Connection::session().await.ok()?;
        let dbus = zbus::fdo::DBusProxy::new(&conn).await.ok()?;
        let name = zbus::names::BusName::try_from(SNI_WATCHER).ok()?;
        dbus.name_has_owner(name).await.ok()
    };
    tokio::time::timeout(BUS_TIMEOUT, check)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

/// What closing the window does: hide to the tray when there is one,
/// otherwise quit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    Hide,
    Quit,
}

pub fn close_action(tray: bool) -> CloseAction {
    if tray {
        CloseAction::Hide
    } else {
        CloseAction::Quit
    }
}

/// Shows, un-minimizes and focuses the window (best effort: Wayland
/// compositors may only flag it as wanting attention).
pub fn raise(window: &slint::Window) {
    use slint::winit_030::WinitWindowAccessor;
    if let Err(e) = window.show() {
        tracing::warn!("Cannot show the window: {e}");
    }
    window.set_minimized(false);
    window.with_winit_window(|w| {
        w.focus_window();
        w.request_user_attention(Some(
            slint::winit_030::winit::window::UserAttentionType::Informational,
        ));
    });
}

/// Tray "Show/Hide".
pub fn toggle(window: &slint::Window) {
    if window.is_visible() && !window.is_minimized() {
        if let Err(e) = window.hide() {
            tracing::warn!("Cannot hide the window: {e}");
        }
    } else {
        raise(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_hides_only_with_a_tray() {
        assert_eq!(close_action(true), CloseAction::Hide);
        assert_eq!(close_action(false), CloseAction::Quit);
    }

    #[test]
    fn app_id_matches_the_desktop_file() {
        let desktop =
            include_str!("../../../packaging/linux/io.github.cortinadev.TuxRazer.desktop");
        assert!(
            desktop
                .lines()
                .any(|l| l == format!("StartupWMClass={APP_ID}"))
        );
    }

    #[test]
    fn activation_runs_the_installed_action() {
        let a = Activation::default();
        a.fire();
        let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let h = hits.clone();
        a.set(move || {
            h.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        a.clone().fire();
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
