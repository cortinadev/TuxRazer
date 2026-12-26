// SPDX-License-Identifier: GPL-3.0-or-later
//! A private `dbus-daemon` and a fake `inputremapper.Control` service.
//!
//! Safety: the bus config has no service directories (nothing can be
//! activated), and tests are skipped, never redirected to a real bus, when
//! `dbus-daemon` is missing. The real input-remapper is never contacted.
#![allow(dead_code)]

use futures_util::StreamExt;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::Connection;
use zbus::fdo::{DBusProxy, RequestNameFlags};
use zbus::message::Type as MsgType;

pub struct PrivateBus {
    child: Child,
    pub address: String,
    _dir: tempfile::TempDir,
}

impl PrivateBus {
    pub fn start() -> Option<Self> {
        let ok = Command::new("dbus-daemon")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return None;
        }
        let dir = tempfile::tempdir().ok()?;
        let cfg = dir.path().join("bus.conf");
        std::fs::write(
            &cfg,
            format!(
                r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:dir={}</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
                dir.path().display()
            ),
        )
        .ok()?;
        let mut child = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", cfg.display()))
            .arg("--nofork")
            .arg("--print-address=1")
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .ok()?;
        let mut line = String::new();
        BufReader::new(child.stdout.take()?)
            .read_line(&mut line)
            .ok()?;
        let address = line.trim().to_owned();
        if address.is_empty() {
            let _ = child.kill();
            return None;
        }
        Some(Self {
            child,
            address,
            _dir: dir,
        })
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Runs `f(address)` on a fresh runtime against a fresh private bus.
/// Returns without running `f` when `dbus-daemon` is absent.
pub fn with_private_bus<F, Fut>(f: F)
where
    F: FnOnce(String) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let Some(bus) = PrivateBus::start() else {
        eprintln!("SKIP: dbus-daemon not available; private-bus test not run");
        return;
    };
    for var in ["DBUS_SESSION_BUS_ADDRESS", "DBUS_SYSTEM_BUS_ADDRESS"] {
        assert_ne!(
            std::env::var(var).ok().as_deref(),
            Some(bus.address.as_str())
        );
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(f(bus.address.clone()));
    rt.shutdown_timeout(Duration::from_secs(2));
    drop(bus);
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub path: String,
    pub iface: String,
    pub member: String,
    /// String arguments, in order.
    pub args: Vec<String>,
}

#[derive(Default)]
pub struct FakeState {
    pub calls: Vec<Call>,
    /// Replies of successive `get_state` calls; the last one repeats.
    pub states: VecDeque<String>,
    pub start_result: bool,
    /// member -> (error name, message).
    pub errors: HashMap<String, (String, String)>,
    pub delays: HashMap<String, Duration>,
}

pub struct FakeControl {
    pub conn: Connection,
    pub state: Arc<Mutex<FakeState>>,
}

pub const PATH: &str = "/inputremapper/Control";
pub const IFACE: &str = "inputremapper.Control";

impl FakeControl {
    pub async fn start(address: &str) -> Self {
        let conn = zbus::connection::Builder::address(address)
            .build()
            .await
            .expect("connect fake input-remapper");
        let state = Arc::new(Mutex::new(FakeState {
            states: VecDeque::from(["RUNNING".to_owned()]),
            start_result: true,
            ..Default::default()
        }));
        let stream = zbus::MessageStream::from(&conn);
        tokio::spawn(serve(conn.clone(), stream, state.clone()));
        DBusProxy::new(&conn)
            .await
            .unwrap()
            .request_name(
                "inputremapper.Control".try_into().unwrap(),
                RequestNameFlags::DO_NOT_QUEUE,
            )
            .await
            .expect("own inputremapper.Control");
        Self { conn, state }
    }

    pub fn st(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn members(&self) -> Vec<String> {
        self.st().calls.iter().map(|c| c.member.clone()).collect()
    }

    pub fn call(&self, member: &str) -> Option<Call> {
        self.st().calls.iter().find(|c| c.member == member).cloned()
    }
}

enum Reply {
    Unit,
    S(String),
    B(bool),
    Err(String, String),
}

async fn serve(conn: Connection, mut stream: zbus::MessageStream, state: Arc<Mutex<FakeState>>) {
    while let Some(Ok(msg)) = stream.next().await {
        if msg.message_type() != MsgType::MethodCall {
            continue;
        }
        let hdr = msg.header();
        let path = hdr.path().map(|p| p.to_string()).unwrap_or_default();
        let iface = hdr.interface().map(|i| i.to_string()).unwrap_or_default();
        let member = hdr.member().map(|m| m.to_string()).unwrap_or_default();
        let sig = msg.body().signature().to_string().replace(['(', ')'], "");
        let args: Vec<String> = match sig.as_str() {
            "s" => vec![msg.body().deserialize::<String>().unwrap_or_default()],
            "ss" => {
                let (a, b): (String, String) = msg.body().deserialize().unwrap_or_default();
                vec![a, b]
            }
            _ => vec![],
        };
        let (reply, delay) = {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            st.calls.push(Call {
                path: path.clone(),
                iface: iface.clone(),
                member: member.clone(),
                args: args.clone(),
            });
            let delay = st.delays.get(&member).copied();
            let reply = if path != PATH || iface != IFACE {
                Reply::Err(
                    "org.freedesktop.DBus.Error.UnknownObject".into(),
                    format!("{path} {iface}"),
                )
            } else if let Some((n, m)) = st.errors.get(&member) {
                Reply::Err(n.clone(), m.clone())
            } else {
                match member.as_str() {
                    "hello" => Reply::S(args.first().cloned().unwrap_or_default()),
                    "set_config_dir" | "stop_injecting" | "autoload" | "stop_all" => Reply::Unit,
                    "start_injecting" => Reply::B(st.start_result),
                    "get_state" => {
                        let s = if st.states.len() > 1 {
                            st.states.pop_front().unwrap()
                        } else {
                            st.states
                                .front()
                                .cloned()
                                .unwrap_or_else(|| "UNKNOWN".into())
                        };
                        Reply::S(s)
                    }
                    _ => Reply::Err(
                        "org.freedesktop.DBus.Error.UnknownMethod".into(),
                        member.clone(),
                    ),
                }
            };
            (reply, delay)
        };
        let conn = conn.clone();
        tokio::spawn(async move {
            if let Some(d) = delay {
                tokio::time::sleep(d).await;
            }
            let hdr = msg.header();
            let _ = match reply {
                Reply::Unit => conn.reply(&hdr, &()).await,
                Reply::S(s) => conn.reply(&hdr, &s).await,
                Reply::B(b) => conn.reply(&hdr, &b).await,
                Reply::Err(n, m) => conn.reply_error(&hdr, n.as_str(), &m).await,
            };
        });
    }
}
