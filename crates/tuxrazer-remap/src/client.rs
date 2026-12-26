// SPDX-License-Identifier: GPL-3.0-or-later
//! Client for input-remapper's root daemon on the system bus.
//!
//! input-remapper 2.2.1 publishes it with dasbus
//! `DBusServiceIdentifier(namespace=("inputremapper", "Control"))`, which
//! gives the bus name and interface `inputremapper.Control` and the object
//! path `/inputremapper/Control`. Only the 2.2.1 methods are used.

use std::time::Duration;
use tokio::sync::Mutex;
use tuxrazer_core::{ErrorKind, TuxError, TuxResult};
use zbus::Connection;

pub const BUS_NAME: &str = "inputremapper.Control";
pub const OBJECT_PATH: &str = "/inputremapper/Control";
pub const INTERFACE: &str = "inputremapper.Control";

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// `start_injecting` refreshes the device groups first; the daemon's own
/// dasbus timeout is 10 s.
pub const START_TIMEOUT: Duration = Duration::from_secs(12);

pub const START_HINT: &str =
    "Start input-remapper's service: sudo systemctl enable --now input-remapper";

/// The D-Bus policy drop-in TuxRazer's Diagnostics propose to restrict
/// `inputremapper.Control` (the policy text is `tuxrazer_diag::remap_checks`).
pub const HARDENING_DROP_IN: &str = "/etc/dbus-1/system.d/zz-tuxrazer-input-remapper.conf";

/// Shown when the system bus answers AccessDenied (a hardened policy that
/// does not list this user).
pub const ACCESS_DENIED_MSG: &str = "Access to input-remapper is restricted to root and the users \
     its D-Bus policy allows, and your user is not one of them";
pub const ACCESS_DENIED_HINT: &str = "Add your user to the policy drop-in \
     (/etc/dbus-1/system.d/zz-tuxrazer-input-remapper.conf; see the Diagnostics page), \
     then run: sudo systemctl reload dbus";

/// Injector states (`injection/injector.py`).
pub const STATE_RUNNING: &str = "RUNNING";
pub const STATE_FAILED: &str = "FAILED";
pub const STATE_NO_GRAB: &str = "NO_GRAB";
pub const STATE_STARTING: &str = "STARTING";

pub struct ControlClient {
    /// `None` = the system bus.
    address: Option<String>,
    conn: Mutex<Option<Connection>>,
    call_timeout: Duration,
    start_timeout: Duration,
}

fn unavailable(msg: &str) -> TuxError {
    TuxError::new(ErrorKind::BackendUnavailable, msg).with_detail(START_HINT)
}

fn timeout_err(method: &str) -> TuxError {
    TuxError::new(
        ErrorKind::Timeout,
        format!("input-remapper did not answer in time ({method})"),
    )
}

fn map_err(method: &str, e: &zbus::Error) -> TuxError {
    use zbus::DBusError;
    let named = match e {
        zbus::Error::MethodError(name, desc, _) => {
            Some((name.as_str().to_owned(), desc.clone().unwrap_or_default()))
        }
        zbus::Error::FDO(fdo) => Some((
            fdo.name().as_str().to_owned(),
            fdo.description().unwrap_or_default().to_owned(),
        )),
        _ => None,
    };
    if let Some((n, desc)) = named {
        let n = n.as_str();
        return match n {
            "org.freedesktop.DBus.Error.ServiceUnknown"
            | "org.freedesktop.DBus.Error.NameHasNoOwner"
            | "org.freedesktop.DBus.Error.NoReply" => {
                unavailable("input-remapper's service is not running")
            }
            "org.freedesktop.DBus.Error.AccessDenied" => {
                TuxError::new(ErrorKind::PermissionDenied, ACCESS_DENIED_MSG)
                    .with_detail(format!("{ACCESS_DENIED_HINT}. ({desc})"))
            }
            "org.freedesktop.DBus.Error.UnknownMethod"
            | "org.freedesktop.DBus.Error.UnknownObject"
            | "org.freedesktop.DBus.Error.UnknownInterface" => TuxError::new(
                ErrorKind::Unsupported,
                format!("This input-remapper version does not support '{method}'"),
            )
            .with_detail(desc),
            _ => TuxError::new(
                ErrorKind::Internal,
                format!("input-remapper failed in '{method}'"),
            )
            .with_detail(format!("{n}: {desc}")),
        };
    }
    match e {
        zbus::Error::InputOutput(_) | zbus::Error::Handshake(_) => {
            unavailable("Cannot reach the D-Bus system bus")
        }
        _ => TuxError::new(
            ErrorKind::Internal,
            format!("input-remapper call '{method}' failed"),
        )
        .with_detail(e.to_string()),
    }
}

impl Default for ControlClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlClient {
    /// The system bus; connects lazily.
    pub fn new() -> Self {
        Self {
            address: None,
            conn: Mutex::new(None),
            call_timeout: CALL_TIMEOUT,
            start_timeout: START_TIMEOUT,
        }
    }

    /// Another bus (a private test bus); connects lazily.
    pub fn with_address(address: &str) -> Self {
        Self {
            address: Some(address.to_owned()),
            conn: Mutex::new(None),
            call_timeout: CALL_TIMEOUT,
            start_timeout: START_TIMEOUT,
        }
    }

    /// Overrides the per-call timeouts (tests).
    pub fn with_timeouts(mut self, call: Duration, start: Duration) -> Self {
        self.call_timeout = call;
        self.start_timeout = start;
        self
    }

    async fn connection(&self) -> TuxResult<Connection> {
        let mut guard = self.conn.lock().await;
        if let Some(c) = guard.as_ref() {
            return Ok(c.clone());
        }
        let builder = match &self.address {
            Some(a) => zbus::connection::Builder::address(a.as_str()),
            None => zbus::connection::Builder::system(),
        };
        let conn = match tokio::time::timeout(CONNECT_TIMEOUT, builder.build()).await {
            Err(_) => return Err(unavailable("Timed out connecting to the D-Bus system bus")),
            Ok(Err(e)) => {
                return Err(unavailable("Cannot connect to the D-Bus system bus")
                    .with_detail(e.to_string()));
            }
            Ok(Ok(c)) => c,
        };
        *guard = Some(conn.clone());
        Ok(conn)
    }

    async fn drop_connection(&self) {
        *self.conn.lock().await = None;
    }

    async fn call<B, R>(&self, method: &str, body: &B, timeout: Duration) -> TuxResult<R>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType + Sync,
        R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
    {
        let conn = self.connection().await?;
        let fut = conn.call_method(Some(BUS_NAME), OBJECT_PATH, Some(INTERFACE), method, body);
        let msg = match tokio::time::timeout(timeout, fut).await {
            Err(_) => return Err(timeout_err(method)),
            Ok(Err(e)) => {
                if matches!(e, zbus::Error::InputOutput(_)) {
                    self.drop_connection().await;
                }
                return Err(map_err(method, &e));
            }
            Ok(Ok(m)) => m,
        };
        msg.body().deserialize::<R>().map_err(|e| {
            TuxError::new(ErrorKind::Internal, "Unexpected reply from input-remapper")
                .with_detail(format!("{method}: {e}"))
        })
    }

    /// Whether `inputremapper.Control` has an owner. Never activates it.
    pub async fn has_owner(&self) -> TuxResult<bool> {
        let conn = self.connection().await?;
        let fut = conn.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &(BUS_NAME,),
        );
        match tokio::time::timeout(self.call_timeout, fut).await {
            Err(_) => Err(timeout_err("NameHasOwner")),
            Ok(Err(e)) => Err(map_err("NameHasOwner", &e)),
            Ok(Ok(m)) => m.body().deserialize::<bool>().map_err(|e| {
                TuxError::new(ErrorKind::Internal, "Unexpected NameHasOwner reply")
                    .with_detail(e.to_string())
            }),
        }
    }

    /// Fails with `BackendUnavailable` unless the daemon is on the bus.
    async fn ensure_running(&self) -> TuxResult<()> {
        if self.has_owner().await? {
            Ok(())
        } else {
            Err(unavailable("input-remapper's service is not running"))
        }
    }

    pub async fn hello(&self, text: &str) -> TuxResult<String> {
        self.ensure_running().await?;
        self.call("hello", &(text,), self.call_timeout).await
    }

    pub async fn set_config_dir(&self, dir: &str) -> TuxResult<()> {
        self.ensure_running().await?;
        self.call::<_, ()>("set_config_dir", &(dir,), self.call_timeout)
            .await
    }

    pub async fn start_injecting(&self, group_key: &str, preset: &str) -> TuxResult<bool> {
        self.ensure_running().await?;
        self.call("start_injecting", &(group_key, preset), self.start_timeout)
            .await
    }

    pub async fn stop_injecting(&self, group_key: &str) -> TuxResult<()> {
        self.ensure_running().await?;
        self.call::<_, ()>("stop_injecting", &(group_key,), self.call_timeout)
            .await
    }

    pub async fn get_state(&self, group_key: &str) -> TuxResult<String> {
        self.ensure_running().await?;
        self.call("get_state", &(group_key,), self.call_timeout)
            .await
    }

    pub async fn autoload(&self) -> TuxResult<()> {
        self.ensure_running().await?;
        self.call::<_, ()>("autoload", &(), self.call_timeout).await
    }
}
