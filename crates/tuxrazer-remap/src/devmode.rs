// SPDX-License-Identifier: GPL-3.0-or-later
//! OpenRazer device mode (`razer.device.misc.setDeviceMode` /
//! `getDeviceMode`) on the session bus, unprivileged.
//!
//! Only used for devices whose DPI button TuxRazer remaps: in driver mode
//! (`3:0`) the Cobra HyperSpeed reports the button as keys and its firmware
//! stops cycling DPI; normal mode (`0:0`) gives the button back. On a
//! docked Cobra, TuxRazer's patched driver applies it to dock and mouse.

use std::time::Duration;
use tokio::sync::Mutex;
use tuxrazer_core::validate::validate_device_id;
use tuxrazer_core::{ErrorKind, TuxError, TuxResult};
use tuxrazer_openrazer::mapping::map_zbus_error;
use tuxrazer_openrazer::{BUS_NAME, CONNECT_TIMEOUT, device_path};
use zbus::Connection;

pub const IFACE_MISC: &str = "razer.device.misc";
pub const CALL_TIMEOUT: Duration = Duration::from_secs(3);

/// `(mode, param)` as `setDeviceMode(yy)` takes it.
pub type DeviceMode = (u8, u8);
pub const MODE_NORMAL: DeviceMode = (0, 0);
pub const MODE_DRIVER: DeviceMode = (3, 0);

/// Parses `getDeviceMode`'s `"3:0"`.
pub fn parse_mode(s: &str) -> Option<DeviceMode> {
    let (a, b) = s.trim().split_once(':')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

pub struct DeviceModeClient {
    /// `None` = the session bus.
    address: Option<String>,
    conn: Mutex<Option<Connection>>,
    timeout: Duration,
}

impl Default for DeviceModeClient {
    fn default() -> Self {
        Self::new()
    }
}

fn unavailable(detail: String) -> TuxError {
    TuxError::new(
        ErrorKind::BackendUnavailable,
        "Cannot reach the OpenRazer daemon to change the mouse's mode",
    )
    .with_detail(detail)
}

impl DeviceModeClient {
    /// The session bus; connects lazily.
    pub fn new() -> Self {
        Self {
            address: None,
            conn: Mutex::new(None),
            timeout: CALL_TIMEOUT,
        }
    }

    /// Another bus (a private test bus); connects lazily.
    pub fn with_address(address: &str) -> Self {
        Self {
            address: Some(address.to_owned()),
            ..Self::new()
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    async fn connection(&self) -> TuxResult<Connection> {
        let mut guard = self.conn.lock().await;
        if let Some(c) = guard.as_ref() {
            return Ok(c.clone());
        }
        let builder = match &self.address {
            Some(a) => zbus::connection::Builder::address(a.as_str()),
            None => zbus::connection::Builder::session(),
        };
        let conn = match tokio::time::timeout(CONNECT_TIMEOUT, builder.build()).await {
            Err(_) => {
                return Err(unavailable(
                    "Timed out connecting to the session bus".into(),
                ));
            }
            Ok(Err(e)) => return Err(unavailable(e.to_string())),
            Ok(Ok(c)) => c,
        };
        *guard = Some(conn.clone());
        Ok(conn)
    }

    async fn call<B, R>(&self, serial: &str, method: &str, body: &B) -> TuxResult<R>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType + Sync,
        R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
    {
        validate_device_id(serial)?;
        let conn = self.connection().await?;
        let path = device_path(serial);
        let fut = conn.call_method(
            Some(BUS_NAME),
            path.as_str(),
            Some(IFACE_MISC),
            method,
            body,
        );
        let msg = match tokio::time::timeout(self.timeout, fut).await {
            Err(_) => {
                return Err(TuxError::new(
                    ErrorKind::Timeout,
                    format!("The OpenRazer daemon did not answer in time ({method})"),
                ));
            }
            Ok(Err(e)) => {
                if matches!(e, zbus::Error::InputOutput(_)) {
                    *self.conn.lock().await = None;
                }
                let err = map_zbus_error(&e);
                return Err(TuxError {
                    message: format!("{} ({method})", err.message),
                    ..err
                });
            }
            Ok(Ok(m)) => m,
        };
        msg.body().deserialize::<R>().map_err(|e| {
            TuxError::new(
                ErrorKind::Internal,
                "Unexpected reply from the OpenRazer daemon",
            )
            .with_detail(format!("{method}: {e}"))
        })
    }

    /// Reads the device's mode. Read-only.
    pub async fn get(&self, serial: &str) -> TuxResult<DeviceMode> {
        let s: String = self.call(serial, "getDeviceMode", &()).await?;
        parse_mode(&s).ok_or_else(|| {
            TuxError::new(
                ErrorKind::Internal,
                "Unexpected device mode from the OpenRazer daemon",
            )
            .with_detail(s)
        })
    }

    /// Writes the device's mode (no read-back).
    pub async fn set(&self, serial: &str, mode: DeviceMode) -> TuxResult<()> {
        self.call::<_, ()>(serial, "setDeviceMode", &mode).await
    }

    /// Writes the mode and reads it back.
    pub async fn set_verified(&self, serial: &str, mode: DeviceMode) -> TuxResult<()> {
        self.set(serial, mode).await?;
        let got = self.get(serial).await?;
        if got != mode {
            let what = if mode == MODE_DRIVER {
                "The mouse did not switch to driver mode"
            } else {
                "The mouse did not return to normal mode"
            };
            return Err(
                TuxError::new(ErrorKind::Internal, what).with_detail(format!(
                    "Asked for {}:{}, the device reports {}:{}",
                    mode.0, mode.1, got.0, got.1
                )),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_parse() {
        assert_eq!(parse_mode("3:0"), Some(MODE_DRIVER));
        assert_eq!(parse_mode("0:0\n"), Some(MODE_NORMAL));
        assert_eq!(parse_mode("3"), None);
        assert_eq!(parse_mode("x:0"), None);
    }

    #[tokio::test]
    async fn bad_serial_is_rejected_without_io() {
        let c = DeviceModeClient::with_address("unix:path=/nonexistent/tuxrazer-bus");
        assert_eq!(c.get("../x").await.unwrap_err().kind, ErrorKind::Invalid);
    }
}
