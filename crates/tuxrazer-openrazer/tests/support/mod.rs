// SPDX-License-Identifier: GPL-3.0-or-later
//! Test support: a private `dbus-daemon` and a fake `org.razer` service that
//! answers from the real introspection fixtures.
//!
//! Safety rules:
//! - The bus config has no service directories, so nothing can be
//!   D-Bus-activated (the real `org.razer.service` is never started).
//! - Tests are skipped, never redirected to the user's session bus, when
//!   `dbus-daemon` is missing.
#![allow(dead_code)]

use futures_util::StreamExt;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::Connection;
use zbus::Message;
use zbus::fdo::{DBusProxy, RequestNameFlags};
use zbus::message::Type as MsgType;

pub const HUNTSMAN_XML: &str = include_str!("../../fixtures/huntsman_v2_tkl.introspect.xml");
pub const DOCK_XML: &str = include_str!("../../fixtures/mouse_dock_pro.introspect.xml");
/// A made-up URL on the daemon's image host (never fetched by tests).
pub const HUNTSMAN_IMAGE: &str = "https://dl.razerzone.com/src/0000/test-1-en-v1.png";
pub const HUNTSMAN_SERIAL: &str = "XX0000000000001";
pub const DOCK_SERIAL: &str = "XX0000000000002";
pub const MOUSE_SERIAL: &str = "XX0000000000003";

tokio::task_local! {
    /// Address of the current test's private bus.
    static BUS: String;
}

/// Address of the private bus of the running test.
pub fn bus_address() -> String {
    BUS.with(Clone::clone)
}

/// A provider connected to the running test's private bus. Its sysfs root
/// does not exist, so the host's `/sys` is never read.
pub fn provider() -> tuxrazer_openrazer::OpenRazerProvider {
    provider_with_sysfs("/nonexistent/tuxrazer-test-sysfs")
}

/// A provider on the private bus reading docks' `paired_pid` under `root`.
pub fn provider_with_sysfs(
    root: impl Into<std::path::PathBuf>,
) -> tuxrazer_openrazer::OpenRazerProvider {
    provider_with_source(std::sync::Arc::new(
        tuxrazer_openrazer::topology::SysfsPairedPid::new(root),
    ))
}

pub fn provider_with_source(
    source: std::sync::Arc<dyn tuxrazer_openrazer::topology::PairedPidSource>,
) -> tuxrazer_openrazer::OpenRazerProvider {
    tuxrazer_openrazer::OpenRazerProvider::with_paired_pid_source(Some(&bus_address()), source)
}

/// Runs `f` on a fresh multi-threaded runtime against a fresh private bus,
/// whose address is available through `bus_address()`. Nothing touches the
/// environment, so tests run in parallel. Returns without running `f` if
/// `dbus-daemon` is absent.
pub fn with_private_bus<F, Fut>(f: F)
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let Some(bus) = PrivateBus::start() else {
        eprintln!("SKIP: dbus-daemon not available; private-bus test not run");
        return;
    };
    let real = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok();
    assert_ne!(real.as_deref(), Some(bus.address.as_str()));
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(BUS.scope(bus.address.clone(), f()));
    rt.shutdown_timeout(Duration::from_secs(2));
    drop(bus);
}

pub struct PrivateBus {
    child: Child,
    pub address: String,
    _dir: tempfile::TempDir,
}

impl PrivateBus {
    fn start() -> Option<Self> {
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

// ------------------------------------------------------------ fake daemon

/// Reply values, one variant per D-Bus signature the provider reads.
#[derive(Debug, Clone, PartialEq)]
pub enum R {
    Unit,
    S(String),
    I(i32),
    D(f64),
    B(bool),
    Ai(Vec<i32>),
    Aq(Vec<u16>),
    Ay(Vec<u8>),
    As(Vec<String>),
    /// `ya(qq)`: two top-level arguments.
    Stages(u8, Vec<(u16, u16)>),
    /// `(ya(qq))`: one struct argument, as dbus-python declares it.
    StagesStruct(u8, Vec<(u16, u16)>),
}

#[derive(Debug, Clone)]
pub struct FakeDevice {
    pub xml: String,
    pub reads: HashMap<String, R>,
}

impl FakeDevice {
    pub fn huntsman() -> Self {
        let reads = [
            ("getDeviceName", R::S("Razer Huntsman V2 Tenkeyless".into())),
            ("getDeviceType", R::S("keyboard".into())),
            ("getVidPid", R::Ai(vec![0x1532, 0x026b])),
            ("getFirmware", R::S("v1.02".into())),
            ("getDeviceImage", R::S(HUNTSMAN_IMAGE.into())),
            (
                "getSupportedPollRates",
                R::Aq(vec![8000, 125, 250, 500, 1000, 2000, 4000]),
            ),
            ("getPollRate", R::I(1000)),
            ("getBrightness", R::D(62.745_098_039_215_69)),
            ("getEffect", R::S("static".into())),
            ("getEffectColors", R::Ay(vec![0, 255, 0])),
            ("getEffectSpeed", R::I(1)),
            ("getWaveDir", R::I(1)),
        ];
        Self {
            xml: HUNTSMAN_XML.into(),
            reads: reads.into_iter().map(|(k, v)| (k.into(), v)).collect(),
        }
    }

    /// A mouse on the Mouse Dock Pro, as OpenRazer with docked passthrough
    /// reports it: "(Docked)" name and the dock's VID/PID.
    pub fn docked_mouse() -> Self {
        let mut m = Self::mouse();
        m.reads.insert(
            "getDeviceName".into(),
            R::S("Razer Cobra HyperSpeed (Docked)".into()),
        );
        m.reads
            .insert("getVidPid".into(), R::Ai(vec![0x1532, 0x00a4]));
        m
    }

    pub fn dock() -> Self {
        let reads = [
            ("getDeviceName", R::S("Razer Mouse Dock Pro".into())),
            ("getDeviceType", R::S("accessory".into())),
            ("getVidPid", R::Ai(vec![0x1532, 0x00a4])),
            ("getFirmware", R::S("v1.00".into())),
            ("getBrightness", R::D(100.0)),
            ("getEffect", R::S("spectrum".into())),
            ("getEffectColors", R::Ay(vec![0, 0, 0])),
            ("getEffectSpeed", R::I(0)),
            ("getWaveDir", R::I(0)),
        ];
        Self {
            xml: DOCK_XML.into(),
            reads: reads.into_iter().map(|(k, v)| (k.into(), v)).collect(),
        }
    }

    /// A synthetic wireless mouse (DPI, stages, power, logo zone), built
    /// from the method list in research §3.5.
    pub fn mouse() -> Self {
        let m = |name: &str, ins: &str, out: &str| {
            let mut s = format!("<method name=\"{name}\">");
            for t in ins.split(',').filter(|t| !t.is_empty()) {
                s.push_str(&format!("<arg direction=\"in\" type=\"{t}\"/>"));
            }
            if !out.is_empty() {
                s.push_str(&format!("<arg direction=\"out\" type=\"{out}\"/>"));
            }
            s.push_str("</method>");
            s
        };
        let iface = |name: &str, methods: Vec<String>| {
            format!(
                "<interface name=\"{name}\">{}</interface>",
                methods.concat()
            )
        };
        let xml = format!(
            "<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\"\n\
             \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n<node>{}{}{}{}{}</node>",
            iface(
                "razer.device.misc",
                vec![
                    m("getDeviceName", "", "s"),
                    m("getDeviceType", "", "s"),
                    m("getVidPid", "", "ai"),
                    m("getPollRate", "", "i"),
                    m("setPollRate", "q", ""),
                ]
            ),
            iface(
                "razer.device.dpi",
                vec![
                    m("getDPI", "", "ai"),
                    m("setDPI", "q,q", ""),
                    m("maxDPI", "", "i"),
                    m("getDPIStages", "", "(ya(qq))"),
                    m("setDPIStages", "y,a(qq)", ""),
                ]
            ),
            iface(
                "razer.device.power",
                vec![
                    m("getBattery", "", "d"),
                    m("isCharging", "", "b"),
                    m("getIdleTime", "", "q"),
                    m("setIdleTime", "q", ""),
                    m("getLowBatteryThreshold", "", "y"),
                    m("setLowBatteryThreshold", "y", ""),
                ]
            ),
            iface(
                "razer.device.lighting.logo",
                vec![
                    m("getLogoBrightness", "", "d"),
                    m("setLogoBrightness", "d", ""),
                    m("getLogoEffect", "", "s"),
                    m("getLogoEffectColors", "", "ay"),
                    m("getLogoEffectSpeed", "", "i"),
                    m("getLogoWaveDir", "", "i"),
                    m("setLogoStatic", "y,y,y", ""),
                    m("setLogoWave", "i", ""),
                    m("setLogoReactive", "y,y,y,y", ""),
                    m("setLogoNone", "", ""),
                ]
            ),
            iface(
                "org.freedesktop.DBus.Introspectable",
                vec![m("Introspect", "", "s")]
            ),
        );
        let reads = [
            ("getDeviceName", R::S("Razer Test Mouse".into())),
            ("getDeviceType", R::S("mouse".into())),
            ("getVidPid", R::Ai(vec![0x1532, 0x00db])),
            ("getPollRate", R::I(1000)),
            ("getDPI", R::Ai(vec![1600, 1600])),
            ("maxDPI", R::I(26000)),
            (
                "getDPIStages",
                R::Stages(2, vec![(800, 800), (1600, 1600), (3200, 3200)]),
            ),
            ("getBattery", R::D(77.5)),
            ("isCharging", R::B(true)),
            ("getLogoBrightness", R::D(50.0)),
            ("getLogoEffect", R::S("wave".into())),
            ("getLogoEffectColors", R::Ay(vec![0, 0, 0])),
            ("getLogoEffectSpeed", R::I(0)),
            ("getLogoWaveDir", R::I(2)),
        ];
        // `getIdleTime` (q) and `getLowBatteryThreshold` (y) come from
        // `FakeState`.
        Self {
            xml,
            reads: reads.into_iter().map(|(k, v)| (k.into(), v)).collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Call {
    pub path: String,
    pub iface: String,
    pub member: String,
    pub msg: Message,
    pub at: Instant,
}

#[derive(Default)]
pub struct FakeState {
    pub devices: BTreeMap<String, FakeDevice>,
    /// Serial order returned by `getDevices`.
    pub order: Vec<String>,
    pub calls: Vec<Call>,
    /// member -> (D-Bus error name, message body).
    pub errors: HashMap<String, (String, String)>,
    /// member -> reply delay.
    pub delays: HashMap<String, Duration>,
    /// Extra single-value replies with types not in `R` (u16 / u8).
    pub idle_time: u16,
    pub low_battery: u8,
}

/// A fake OpenRazer daemon owning `org.razer` on the private bus.
pub struct FakeRazer {
    pub conn: Connection,
    pub state: Arc<Mutex<FakeState>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

pub const PY_TRACEBACK: &str = "Traceback (most recent call last):\n  File \"/usr/lib/python3/dist-packages/dbus/service.py\", line 712, in _message_cb\n    retval = candidate_method(self, *args, **keywords)\nPermissionError: [Errno 13] Permission denied: '/sys/bus/hid/devices/0003:1532:026B.0001/matrix_brightness'";

impl FakeRazer {
    pub async fn start(devices: Vec<(&str, FakeDevice)>) -> Self {
        let state = Arc::new(Mutex::new(FakeState {
            order: devices.iter().map(|(s, _)| (*s).to_owned()).collect(),
            devices: devices
                .into_iter()
                .map(|(s, d)| (s.to_owned(), d))
                .collect(),
            idle_time: 300,
            low_battery: 10,
            ..Default::default()
        }));
        Self::start_with_state(state).await
    }

    /// Starts a daemon reusing an existing state (simulated restart).
    pub async fn start_with_state(state: Arc<Mutex<FakeState>>) -> Self {
        let conn = zbus::connection::Builder::address(bus_address().as_str())
            .build()
            .await
            .expect("connect fake daemon to private bus");
        let stream = zbus::MessageStream::from(&conn);
        let task = tokio::spawn(serve(conn.clone(), stream, state.clone()));
        let dbus = DBusProxy::new(&conn).await.unwrap();
        dbus.request_name(
            "org.razer".try_into().unwrap(),
            RequestNameFlags::DO_NOT_QUEUE,
        )
        .await
        .expect("own org.razer");
        Self {
            conn,
            state,
            task: Some(task),
        }
    }

    /// Simulates the daemon exiting: releases the name and stops answering.
    pub async fn stop(mut self) {
        let dbus = DBusProxy::new(&self.conn).await.unwrap();
        let _ = dbus.release_name("org.razer".try_into().unwrap()).await;
        if let Some(t) = self.task.take() {
            t.abort();
        }
        let _ = self.conn.clone().close().await;
    }

    pub fn st(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn calls(&self, member: &str) -> Vec<Call> {
        self.st()
            .calls
            .iter()
            .filter(|c| c.member == member)
            .cloned()
            .collect()
    }

    pub fn members(&self) -> Vec<String> {
        self.st().calls.iter().map(|c| c.member.clone()).collect()
    }

    pub fn clear_calls(&self) {
        self.st().calls.clear();
    }

    pub fn fail(&self, member: &str, error: &str, message: &str) {
        self.st()
            .errors
            .insert(member.into(), (error.into(), message.into()));
    }

    pub fn delay(&self, member: &str, d: Duration) {
        self.st().delays.insert(member.into(), d);
    }

    pub async fn wait_for_call(&self, member: &str, n: usize, within: Duration) {
        let end = Instant::now() + within;
        while self.calls(member).len() < n {
            assert!(
                Instant::now() < end,
                "timed out waiting for {n}x {member}; calls: {:?}",
                self.members()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Adds a device and emits `device_added` (no arguments, like OpenRazer).
    pub async fn plug(&self, serial: &str, dev: FakeDevice) {
        {
            let mut st = self.st();
            st.devices.insert(serial.into(), dev);
            st.order.push(serial.into());
        }
        self.conn
            .emit_signal(
                None::<()>,
                "/org/razer",
                "razer.devices",
                "device_added",
                &(),
            )
            .await
            .unwrap();
    }

    pub async fn unplug(&self, serial: &str) {
        {
            let mut st = self.st();
            st.devices.remove(serial);
            st.order.retain(|s| s != serial);
        }
        self.conn
            .emit_signal(
                None::<()>,
                "/org/razer",
                "razer.devices",
                "device_removed",
                &(),
            )
            .await
            .unwrap();
    }
}

impl Drop for FakeRazer {
    fn drop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
    }
}

enum Outcome {
    Reply(R),
    Q(u16),
    Y(u8),
    Error(String, String),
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
        let (outcome, delay) = {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            st.calls.push(Call {
                path: path.clone(),
                iface: iface.clone(),
                member: member.clone(),
                msg: msg.clone(),
                at: Instant::now(),
            });
            let delay = st.delays.get(&member).copied();
            let outcome = match st.errors.get(&member) {
                Some((n, m)) => Outcome::Error(n.clone(), m.clone()),
                None => handle(&mut st, &path, &iface, &member, &msg),
            };
            (outcome, delay)
        };
        let conn = conn.clone();
        let send = async move {
            if let Some(d) = delay {
                tokio::time::sleep(d).await;
            }
            let hdr = msg.header();
            let r = match outcome {
                Outcome::Error(name, text) => conn.reply_error(&hdr, name.as_str(), &text).await,
                Outcome::Q(v) => conn.reply(&hdr, &v).await,
                Outcome::Y(v) => conn.reply(&hdr, &v).await,
                Outcome::Reply(r) => match r {
                    R::Unit => conn.reply(&hdr, &()).await,
                    R::S(v) => conn.reply(&hdr, &v).await,
                    R::I(v) => conn.reply(&hdr, &v).await,
                    R::D(v) => conn.reply(&hdr, &v).await,
                    R::B(v) => conn.reply(&hdr, &v).await,
                    R::Ai(v) => conn.reply(&hdr, &v).await,
                    R::Aq(v) => conn.reply(&hdr, &v).await,
                    R::Ay(v) => conn.reply(&hdr, &v).await,
                    R::As(v) => conn.reply(&hdr, &v).await,
                    R::Stages(a, s) => conn.reply(&hdr, &(a, s)).await,
                    R::StagesStruct(a, s) => conn.reply(&hdr, &((a, s),)).await,
                },
            };
            let _ = r;
        };
        if delay.is_some() {
            tokio::spawn(send);
        } else {
            send.await;
        }
    }
}

fn unknown_method(member: &str) -> Outcome {
    Outcome::Error(
        "org.freedesktop.DBus.Error.UnknownMethod".into(),
        format!("Unknown method {member}"),
    )
}

fn handle(st: &mut FakeState, path: &str, iface: &str, member: &str, msg: &Message) -> Outcome {
    if path == "/org/razer" {
        return match (iface, member) {
            ("razer.devices", "getDevices") => Outcome::Reply(R::As(st.order.clone())),
            ("razer.daemon", "version") => Outcome::Reply(R::S("3.12.5".into())),
            ("org.freedesktop.DBus.Introspectable", "Introspect") => Outcome::Reply(R::S(
                "<node><interface name=\"razer.devices\"><method name=\"getDevices\"><arg direction=\"out\" type=\"as\"/></method></interface></node>".into(),
            )),
            _ => unknown_method(member),
        };
    }
    let Some(serial) = path.strip_prefix("/org/razer/device/") else {
        return Outcome::Error(
            "org.freedesktop.DBus.Error.UnknownObject".into(),
            format!("No object at {path}"),
        );
    };
    let Some(dev) = st.devices.get_mut(serial) else {
        return Outcome::Error(
            "org.freedesktop.DBus.Error.UnknownObject".into(),
            format!("No object at {path}"),
        );
    };
    if member == "Introspect" {
        return Outcome::Reply(R::S(dev.xml.clone()));
    }
    if !dev.xml.contains(&format!("<method name=\"{member}\"")) {
        return unknown_method(member);
    }
    if member == "getIdleTime" {
        return Outcome::Q(st.idle_time);
    }
    if member == "getLowBatteryThreshold" {
        return Outcome::Y(st.low_battery);
    }
    if let Some(r) = dev.reads.get(member) {
        return Outcome::Reply(r.clone());
    }
    // Writes: record (done by the caller) and apply the obvious side effects.
    let body = msg.body();
    match member {
        "setBrightness" => {
            if let Ok(v) = body.deserialize::<f64>() {
                dev.reads.insert("getBrightness".into(), R::D(v));
            }
        }
        "setStatic" => {
            if let Ok((r, g, b)) = body.deserialize::<(u8, u8, u8)>() {
                dev.reads.insert("getEffect".into(), R::S("static".into()));
                dev.reads
                    .insert("getEffectColors".into(), R::Ay(vec![r, g, b]));
            }
        }
        "setSpectrum" => {
            dev.reads
                .insert("getEffect".into(), R::S("spectrum".into()));
        }
        "setIdleTime" => {
            if let Ok(v) = body.deserialize::<u16>() {
                st.idle_time = v;
            }
        }
        _ => {}
    }
    Outcome::Reply(R::Unit)
}
