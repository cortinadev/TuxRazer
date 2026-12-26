// SPDX-License-Identifier: GPL-3.0-or-later
//! `DeviceProvider` backed by the OpenRazer daemon (`org.razer`, session bus).

pub mod mapping;
pub mod topology;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use futures_util::StreamExt;
use mapping::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;
use tokio::sync::broadcast;
use topology::{PairedPidSource, SysfsPairedPid};
use tuxrazer_core::validate::{validate_change, validate_device_id};
use tuxrazer_core::*;
use zbus::Connection;
use zbus::proxy::CacheProperties;

pub const BACKEND: &str = "openrazer";
pub const BUS_NAME: &str = "org.razer";
pub const ROOT_PATH: &str = "/org/razer";
pub const IFACE_DEVICES: &str = "razer.devices";
pub const IFACE_DAEMON: &str = "razer.daemon";

pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(30);
const WATCH_TICK: Duration = Duration::from_secs(10);
/// Upper bound for the read-only `paired_pid` sysfs read.
const SYSFS_TIMEOUT: Duration = Duration::from_millis(500);

pub fn device_path(serial: &str) -> String {
    format!("{ROOT_PATH}/device/{serial}")
}

#[derive(Debug, Clone)]
struct Cached {
    device: Device,
    intro: Introspection,
    /// VID/PID as the daemon reports it; for a docked device that is the
    /// dock's, so `device.vid_pid` is recomputed from it on every refresh.
    reported_vid_pid: Option<VidPid>,
}

impl Cached {
    fn path(&self) -> String {
        device_path(&self.device.id)
    }
}

struct Shared {
    /// Bus address; `None` means the session bus.
    address: Option<String>,
    conn: tokio::sync::Mutex<Option<Connection>>,
    devices: Mutex<BTreeMap<String, Cached>>,
    /// Every id ever enumerated, to tell "unplugged" from "never existed".
    seen: Mutex<BTreeSet<String>>,
    /// Serializes enumeration so concurrent callers share one introspection.
    refresh_lock: tokio::sync::Mutex<()>,
    tx: broadcast::Sender<DeviceEvent>,
    watcher_started: AtomicBool,
    paired_pid: Arc<dyn PairedPidSource>,
    /// Set while a sysfs read runs, so a stuck read never piles up threads.
    sysfs_busy: Arc<AtomicBool>,
}

/// OpenRazer backend. Cheap to clone; clones share connection and cache.
#[derive(Clone)]
pub struct OpenRazerProvider {
    shared: Arc<Shared>,
}

impl Default for OpenRazerProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl OpenRazerProvider {
    /// Does no I/O; the bus is contacted lazily.
    pub fn new() -> Self {
        Self::build(None, Arc::new(SysfsPairedPid::default()))
    }

    /// Uses the bus at `address` (e.g. a private test bus) instead of the
    /// session bus. Does no I/O.
    pub fn with_address(address: &str) -> Self {
        Self::build(
            Some(address.to_owned()),
            Arc::new(SysfsPairedPid::default()),
        )
    }

    /// Like [`with_address`](Self::with_address) (`None` = session bus), with
    /// another source for docked devices' paired PID (tests: a fake sysfs).
    pub fn with_paired_pid_source(address: Option<&str>, source: Arc<dyn PairedPidSource>) -> Self {
        Self::build(address.map(str::to_owned), source)
    }

    fn build(address: Option<String>, paired_pid: Arc<dyn PairedPidSource>) -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            shared: Arc::new(Shared {
                address,
                conn: tokio::sync::Mutex::new(None),
                devices: Mutex::new(BTreeMap::new()),
                seen: Mutex::new(BTreeSet::new()),
                refresh_lock: tokio::sync::Mutex::new(()),
                tx,
                watcher_started: AtomicBool::new(false),
                paired_pid,
                sysfs_busy: Arc::new(AtomicBool::new(false)),
            }),
        }
    }
}

fn timeout_err() -> TuxError {
    TuxError::new(
        ErrorKind::Timeout,
        "The OpenRazer daemon did not answer in time",
    )
}

impl Shared {
    fn cache(&self) -> MutexGuard<'_, BTreeMap<String, Cached>> {
        self.devices.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn emit(&self, ev: DeviceEvent) {
        let _ = self.tx.send(ev);
    }

    async fn connection(&self) -> TuxResult<Connection> {
        let mut guard = self.conn.lock().await;
        if let Some(c) = guard.as_ref() {
            return Ok(c.clone());
        }
        // No zbus method_timeout: calls are bounded by `CALL_TIMEOUT` in
        // `call()`, which reports `Timeout` and keeps the connection.
        let builder = match &self.address {
            Some(a) => zbus::connection::Builder::address(a.as_str()),
            None => zbus::connection::Builder::session(),
        };
        let build = builder.build();
        let conn = match tokio::time::timeout(CONNECT_TIMEOUT, build).await {
            Err(_) => {
                return Err(TuxError::new(
                    ErrorKind::BackendUnavailable,
                    "Timed out connecting to the D-Bus session bus",
                ));
            }
            Ok(Err(e)) => {
                return Err(TuxError::new(
                    ErrorKind::BackendUnavailable,
                    "Cannot connect to the D-Bus session bus",
                )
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

    async fn call<B, R>(&self, path: &str, iface: &str, method: &str, body: &B) -> TuxResult<R>
    where
        B: serde::Serialize + zbus::DynamicType + Sync,
        R: for<'d> zbus::wire::DynamicDeserialize<'d>,
    {
        let conn = self.connection().await?;
        let fut = conn.call_method(Some(BUS_NAME), path, Some(iface), method, body);
        let msg = match tokio::time::timeout(CALL_TIMEOUT, fut).await {
            Err(_) => return Err(timeout_err()),
            Ok(Err(e)) => {
                let fatal = match &e {
                    zbus::Error::InputOutput(io) => io.kind() != std::io::ErrorKind::TimedOut,
                    zbus::Error::Connection(..) => true,
                    _ => false,
                };
                if fatal {
                    self.drop_connection().await;
                }
                return Err(map_zbus_error(&e));
            }
            Ok(Ok(m)) => m,
        };
        msg.body().deserialize::<R>().map_err(|e| {
            TuxError::new(
                ErrorKind::Internal,
                "Unexpected reply from the OpenRazer daemon",
            )
            .with_detail(format!("{iface}.{method}: {e}"))
        })
    }

    async fn status(&self) -> BackendStatus {
        match self
            .call::<_, String>(ROOT_PATH, IFACE_DAEMON, "version", &())
            .await
        {
            Ok(v) => BackendStatus {
                backend: BACKEND.into(),
                available: true,
                version: Some(v),
                detail: None,
            },
            Err(e) => BackendStatus {
                backend: BACKEND.into(),
                available: false,
                version: None,
                detail: Some(e.message),
            },
        }
    }

    async fn introspect(&self, path: &str) -> TuxResult<Introspection> {
        let xml: String = self
            .call(
                path,
                "org.freedesktop.DBus.Introspectable",
                "Introspect",
                &(),
            )
            .await?;
        parse_introspection(&xml)
    }

    /// Reads `method` if introspection lists it; any failure yields `None`.
    async fn read_opt<R>(
        &self,
        path: &str,
        intro: &Introspection,
        iface: &str,
        method: &str,
    ) -> Option<R>
    where
        R: for<'d> zbus::wire::DynamicDeserialize<'d>,
    {
        if !intro.has(iface, method) {
            return None;
        }
        match self.call(path, iface, method, &()).await {
            Ok(v) => Some(v),
            Err(e) => {
                tracing::debug!("{iface}.{method} failed: {e}");
                None
            }
        }
    }

    async fn build_device(&self, serial: &str) -> TuxResult<Cached> {
        let path = device_path(serial);
        let intro = self.introspect(&path).await?;
        let name: Option<String> = self
            .read_opt(&path, &intro, IFACE_MISC, "getDeviceName")
            .await;
        let kind: Option<String> = self
            .read_opt(&path, &intro, IFACE_MISC, "getDeviceType")
            .await;
        let vp: Option<Vec<i32>> = self.read_opt(&path, &intro, IFACE_MISC, "getVidPid").await;
        let firmware: Option<String> = self
            .read_opt(&path, &intro, IFACE_MISC, "getFirmware")
            .await;
        let max_dpi: Option<i32> = self.read_opt(&path, &intro, IFACE_DPI, "maxDPI").await;
        let rates: Option<Vec<u16>> = self
            .read_opt(&path, &intro, IFACE_MISC, "getSupportedPollRates")
            .await;
        let reads = CapsReads {
            max_dpi: max_dpi.and_then(|v| u32::try_from(v).ok()),
            supported_poll_rates: rates.map(|v| v.into_iter().map(u32::from).collect()),
        };
        let name = name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("Razer device {serial}"));
        let reported_vid_pid = vp.as_deref().and_then(vid_pid);
        Ok(Cached {
            device: Device {
                id: serial.to_owned(),
                connection: topology::connection_from_name(&name),
                parent_id: None,
                name,
                kind: kind
                    .as_deref()
                    .map(device_kind)
                    .unwrap_or(DeviceKind::Unknown),
                vid_pid: reported_vid_pid,
                firmware: firmware.filter(|f| !f.trim().is_empty()),
                backend: BACKEND.into(),
                capabilities: capabilities(&intro, &reads),
            },
            intro,
            reported_vid_pid,
        })
    }

    /// Reads the dock's paired PID without ever blocking the caller: the read
    /// runs on a blocking thread bounded by `SYSFS_TIMEOUT`, and is skipped
    /// while an earlier one is still stuck. Any failure is `None`.
    async fn read_paired_pid(&self, dock: VidPid) -> Option<u16> {
        if self.sysfs_busy.swap(true, Ordering::AcqRel) {
            return None;
        }
        let source = self.paired_pid.clone();
        let busy = self.sysfs_busy.clone();
        let task = tokio::task::spawn_blocking(move || {
            let r = source.paired_pid(dock);
            busy.store(false, Ordering::Release);
            r
        });
        match tokio::time::timeout(SYSFS_TIMEOUT, task).await {
            Ok(Ok(pid)) => pid,
            Ok(Err(_)) => {
                self.sysfs_busy.store(false, Ordering::Release);
                None
            }
            Err(_) => {
                tracing::debug!("paired_pid read timed out");
                None
            }
        }
    }

    /// Recomputes `parent_id` and docked devices' VID/PID from the reported
    /// values of the whole list.
    async fn link(&self, entries: &mut [Cached]) {
        let mut devs: Vec<Device> = entries
            .iter()
            .map(|c| Device {
                vid_pid: c.reported_vid_pid,
                ..c.device.clone()
            })
            .collect();
        let paired = match topology::paired_pid_query(&devs) {
            Some(dock) => self.read_paired_pid(dock).await.map(|pid| (dock, pid)),
            None => None,
        };
        topology::link_docked(&mut devs, paired);
        for (c, d) in entries.iter_mut().zip(devs) {
            c.device = d;
        }
    }

    /// Re-enumerates devices, reusing cached descriptions.
    async fn refresh(&self) -> TuxResult<Vec<Device>> {
        let _guard = self.refresh_lock.lock().await;
        let serials: Vec<String> = self
            .call(ROOT_PATH, IFACE_DEVICES, "getDevices", &())
            .await?;
        let mut entries: Vec<Cached> = Vec::new();
        for serial in serials {
            if let Err(e) = validate_device_id(&serial) {
                tracing::warn!("Skipping device with unusable serial: {}", e.message);
                continue;
            }
            let cached = self.cache().get(&serial).cloned();
            let entry = match cached {
                Some(c) => c,
                None => match self.build_device(&serial).await {
                    Ok(c) => c,
                    Err(e) if e.kind == ErrorKind::BackendUnavailable => return Err(e),
                    Err(e) => {
                        tracing::warn!("Skipping device {serial}: {e}");
                        continue;
                    }
                },
            };
            if entries.iter().any(|c| c.device.id == serial) {
                continue;
            }
            entries.push(entry);
        }
        self.link(&mut entries).await;
        let order: Vec<Device> = entries.iter().map(|c| c.device.clone()).collect();
        let fresh: BTreeMap<String, Cached> = entries
            .into_iter()
            .map(|c| (c.device.id.clone(), c))
            .collect();
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(fresh.keys().cloned());
        *self.cache() = fresh;
        Ok(order)
    }

    async fn cached(&self, id: &str) -> TuxResult<Cached> {
        validate_device_id(id)?;
        if let Some(c) = self.cache().get(id).cloned() {
            return Ok(c);
        }
        self.refresh().await?;
        if let Some(c) = self.cache().get(id).cloned() {
            return Ok(c);
        }
        let was_seen = self
            .seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(id);
        Err(if was_seen {
            TuxError::new(ErrorKind::Disconnected, "The device is no longer available")
        } else {
            TuxError::new(ErrorKind::NotFound, format!("Device '{id}' not found"))
        })
    }

    async fn read_state(&self, c: &Cached) -> TuxResult<DeviceState> {
        let path = c.path();
        let intro = &c.intro;
        let caps = &c.device.capabilities;
        let mut reader = Reader {
            shared: self,
            path: &path,
            intro,
            attempted: 0,
            first_err: None,
            stop: false,
        };
        let mut st = DeviceState::default();

        let d = read_dpi(&mut reader, caps).await;
        st.dpi = d.dpi;
        st.dpi_stages = d.stages;
        if !caps.poll_rates.is_empty() {
            st.poll_rate = reader
                .get::<i32>(IFACE_MISC, "getPollRate")
                .await
                .and_then(|v| u32::try_from(v).ok());
        }
        if caps.battery {
            let percent = reader.get::<f64>(IFACE_POWER, "getBattery").await;
            let charging = if caps.charging_status {
                reader.get::<bool>(IFACE_POWER, "isCharging").await
            } else {
                None
            };
            st.battery = percent
                .filter(|p| p.is_finite() && *p >= 0.0)
                .map(|p| BatteryState {
                    percent: p.min(100.0) as f32,
                    charging,
                });
        }
        if caps.idle_time.is_some() {
            st.idle_time = reader
                .get::<u16>(IFACE_POWER, "getIdleTime")
                .await
                .map(u32::from);
        }
        if caps.low_battery_threshold.is_some() {
            st.low_battery_threshold = reader
                .get::<u8>(IFACE_POWER, "getLowBatteryThreshold")
                .await
                .map(u32::from);
        }
        for zc in &caps.lighting {
            let spec = zone_spec(zc.zone);
            let brightness = if zc.brightness {
                let (iface, get, _) = brightness_methods(spec);
                reader
                    .get::<f64>(iface, &get)
                    .await
                    .filter(|b| b.is_finite())
                    .map(|b| b.clamp(0.0, 100.0))
            } else {
                None
            };
            let [g_eff, g_col, g_speed, g_dir] = effect_getters(spec);
            let effect = match reader.get::<String>(spec.iface, &g_eff).await {
                Some(name) => {
                    let colors: Vec<u8> = reader.get(spec.iface, &g_col).await.unwrap_or_default();
                    let speed: i32 = reader.get(spec.iface, &g_speed).await.unwrap_or(0);
                    let dir: i32 = reader.get(spec.iface, &g_dir).await.unwrap_or(0);
                    effect_from_parts(&name, &colors, speed, dir)
                }
                None => None,
            };
            st.lighting.push(ZoneState {
                zone: zc.zone,
                brightness,
                effect,
            });
        }

        // If nothing at all could be read, surface why.
        if st == empty_like(caps)
            && reader.attempted > 0
            && let Some(e) = reader.first_err
        {
            return Err(e);
        }
        Ok(st)
    }

    /// `getDPI` and `getDPIStages` only.
    async fn read_dpi_only(&self, c: &Cached) -> TuxResult<DpiReading> {
        let path = c.path();
        let mut reader = Reader {
            shared: self,
            path: &path,
            intro: &c.intro,
            attempted: 0,
            first_err: None,
            stop: false,
        };
        let d = read_dpi(&mut reader, &c.device.capabilities).await;
        match reader.first_err {
            Some(e) if d == DpiReading::default() => Err(e),
            _ => Ok(d),
        }
    }

    async fn write(&self, c: &Cached, change: &SettingChange) -> TuxResult<()> {
        validate_change(&c.device.capabilities, change)?;
        let w = plan_write(&c.intro, change)?;
        let p = c.path();
        let (i, m) = (w.iface, w.method.as_str());
        match w.args {
            Args::Unit => self.call::<_, ()>(&p, i, m, &()).await,
            Args::Qq(a, b) => self.call::<_, ()>(&p, i, m, &(a, b)).await,
            Args::Stages(a, s) => self.call::<_, ()>(&p, i, m, &(a, s)).await,
            Args::Q(a) => self.call::<_, ()>(&p, i, m, &(a,)).await,
            Args::D(a) => self.call::<_, ()>(&p, i, m, &(a,)).await,
            Args::Y(a) => self.call::<_, ()>(&p, i, m, &(a,)).await,
            Args::I(a) => self.call::<_, ()>(&p, i, m, &(a,)).await,
            Args::Y3(a, b, c) => self.call::<_, ()>(&p, i, m, &(a, b, c)).await,
            Args::Y4(a, b, c, d) => self.call::<_, ()>(&p, i, m, &(a, b, c, d)).await,
            Args::Y6(a, b, c, d, e, f) => self.call::<_, ()>(&p, i, m, &(a, b, c, d, e, f)).await,
            Args::Y7(a, b, c, d, e, f, g) => {
                self.call::<_, ()>(&p, i, m, &(a, b, c, d, e, f, g)).await
            }
        }
    }
}

/// The DPI part of the state, best effort.
async fn read_dpi(reader: &mut Reader<'_>, caps: &Capabilities) -> DpiReading {
    let Some(dc) = caps.dpi else {
        return DpiReading::default();
    };
    let dpi = reader
        .get::<Vec<i32>>(IFACE_DPI, "getDPI")
        .await
        .and_then(|v| match v[..] {
            [x, y] => Some(Dpi {
                x: u32::try_from(x).ok()?,
                y: u32::try_from(y).ok()?,
            }),
            _ => None,
        });
    let stages = if dc.max_stages.is_some() {
        reader
            .get::<(u8, Vec<(u16, u16)>)>(IFACE_DPI, "getDPIStages")
            .await
            .map(|(active, s)| DpiStages {
                active,
                stages: s
                    .into_iter()
                    .map(|(x, y)| Dpi {
                        x: x.into(),
                        y: y.into(),
                    })
                    .collect(),
            })
    } else {
        None
    };
    DpiReading { dpi, stages }
}

/// State with every zone present but nothing readable.
fn empty_like(caps: &Capabilities) -> DeviceState {
    DeviceState {
        lighting: caps
            .lighting
            .iter()
            .map(|z| ZoneState {
                zone: z.zone,
                brightness: None,
                effect: None,
            })
            .collect(),
        ..Default::default()
    }
}

/// Sequential best-effort reader that stops after the device stops answering
/// (asleep wireless devices would otherwise cost one timeout per call).
struct Reader<'a> {
    shared: &'a Shared,
    path: &'a str,
    intro: &'a Introspection,
    attempted: usize,
    first_err: Option<TuxError>,
    stop: bool,
}

impl Reader<'_> {
    async fn get<R>(&mut self, iface: &str, method: &str) -> Option<R>
    where
        R: for<'d> zbus::wire::DynamicDeserialize<'d>,
    {
        if self.stop || !self.intro.has(iface, method) {
            return None;
        }
        self.attempted += 1;
        match self.shared.call(self.path, iface, method, &()).await {
            Ok(v) => Some(v),
            Err(e) => {
                tracing::debug!("{iface}.{method} failed: {e}");
                if matches!(
                    e.kind,
                    ErrorKind::Disconnected | ErrorKind::BackendUnavailable | ErrorKind::Timeout
                ) {
                    self.stop = true;
                }
                self.first_err.get_or_insert(e);
                None
            }
        }
    }
}

// ----------------------------------------------------------------- events

struct WatchState {
    up: Option<bool>,
    /// Last device list seen, by id (to report additions and changes).
    known: BTreeMap<String, Device>,
}

async fn watch(weak: Weak<Shared>) {
    let mut backoff = BACKOFF_MIN;
    let mut state = WatchState {
        up: None,
        known: BTreeMap::new(),
    };
    loop {
        let Some(shared) = weak.upgrade() else { return };
        let conn = shared.connection().await;
        drop(shared);
        match conn {
            Ok(conn) => match watch_connection(&weak, &conn, &mut state, &mut backoff).await {
                Ok(()) => return,
                Err(e) => tracing::warn!("OpenRazer watcher: {e}; reconnecting"),
            },
            Err(e) => {
                tracing::debug!("OpenRazer watcher cannot connect: {e}");
                if let Some(shared) = weak.upgrade() {
                    set_backend(&shared, &mut state, false).await;
                }
            }
        }
        if let Some(shared) = weak.upgrade() {
            shared.drop_connection().await;
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(BACKOFF_MAX);
    }
}

/// Runs until the provider is dropped (`Ok`) or the subscription breaks (`Err`).
async fn watch_connection(
    weak: &Weak<Shared>,
    conn: &Connection,
    state: &mut WatchState,
    backoff: &mut Duration,
) -> TuxResult<()> {
    let map = |e: zbus::Error| map_zbus_error(&e);
    let dbus = zbus::fdo::DBusProxy::builder(conn)
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .map_err(map)?;
    let mut owner = dbus
        .receive_name_owner_changed_with_args(&[(0, BUS_NAME)])
        .await
        .map_err(map)?;
    let root = zbus::proxy::Builder::<zbus::Proxy<'static>>::new(conn)
        .destination(BUS_NAME)
        .path(ROOT_PATH)
        .interface(IFACE_DEVICES)
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .map_err(map)?;
    let mut added = root.receive_signal("device_added").await.map_err(map)?;
    let mut removed = root.receive_signal("device_removed").await.map_err(map)?;
    *backoff = BACKOFF_MIN;

    let name: zbus::names::BusName<'_> = BUS_NAME.try_into().map_err(map)?;
    let has_owner = tokio::time::timeout(CALL_TIMEOUT, dbus.name_has_owner(name))
        .await
        .map_err(|_| timeout_err())?
        .map_err(|e| map_zbus_error(&e.into()))?;
    {
        let Some(shared) = weak.upgrade() else {
            return Ok(());
        };
        set_backend(&shared, state, has_owner).await;
    }

    let mut tick = tokio::time::interval(WATCH_TICK);
    loop {
        tokio::select! {
            sig = owner.next() => {
                let Some(sig) = sig else {
                    return Err(TuxError::new(ErrorKind::BackendUnavailable, "NameOwnerChanged stream ended"));
                };
                let up = sig.args().map(|a| a.new_owner().is_some()).unwrap_or(false);
                let Some(shared) = weak.upgrade() else { return Ok(()) };
                set_backend(&shared, state, up).await;
            }
            sig = added.next() => {
                if sig.is_none() {
                    return Err(TuxError::new(ErrorKind::BackendUnavailable, "device_added stream ended"));
                }
                let Some(shared) = weak.upgrade() else { return Ok(()) };
                sync_devices(&shared, state).await;
            }
            sig = removed.next() => {
                if sig.is_none() {
                    return Err(TuxError::new(ErrorKind::BackendUnavailable, "device_removed stream ended"));
                }
                let Some(shared) = weak.upgrade() else { return Ok(()) };
                sync_devices(&shared, state).await;
            }
            _ = tick.tick() => {
                if weak.strong_count() == 0 {
                    return Ok(());
                }
            }
        }
    }
}

async fn set_backend(shared: &Shared, state: &mut WatchState, up: bool) {
    let prev = state.up.replace(up);
    match (prev, up) {
        (Some(true), true) | (Some(false), false) => {}
        (None, true) => {
            // First observation: seed silently; the UI lists devices itself.
            if let Ok(devs) = shared.refresh().await {
                state.known = devs.into_iter().map(|d| (d.id.clone(), d)).collect();
            }
        }
        (None, false) => {}
        (Some(false), true) => {
            let status = shared.status().await;
            shared.emit(DeviceEvent::BackendUp { status });
            sync_devices(shared, state).await;
        }
        (Some(true), false) => {
            for id in std::mem::take(&mut state.known).into_keys() {
                shared.emit(DeviceEvent::Removed { id });
            }
            shared.cache().clear();
            shared.emit(DeviceEvent::BackendDown {
                status: BackendStatus {
                    backend: BACKEND.into(),
                    available: false,
                    version: None,
                    detail: Some("The OpenRazer daemon stopped".into()),
                },
            });
        }
    }
}

/// `device_added`/`device_removed` carry no arguments: diff against the last list.
///
/// A known id whose `Device` changed (e.g. a docked mouse gaining its
/// `parent_id` when the dock is listed later, or a new paired PID) is
/// emitted as `Added` again; the UI replaces it in place.
async fn sync_devices(shared: &Shared, state: &mut WatchState) {
    match shared.refresh().await {
        Ok(devs) => {
            let now: BTreeMap<String, Device> =
                devs.iter().map(|d| (d.id.clone(), d.clone())).collect();
            for id in state.known.keys().filter(|id| !now.contains_key(*id)) {
                shared.emit(DeviceEvent::Removed { id: id.clone() });
            }
            for d in devs {
                if state.known.get(&d.id) != Some(&d) {
                    shared.emit(DeviceEvent::Added { device: d });
                }
            }
            state.known = now;
        }
        Err(e) => tracing::warn!("Cannot refresh OpenRazer devices: {e}"),
    }
}

fn broadcast_stream<T: Clone + Send + 'static>(
    rx: broadcast::Receiver<T>,
) -> BoxStream<'static, T> {
    Box::pin(futures_util::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(v) => return Some((v, rx)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }))
}

#[async_trait]
impl DeviceProvider for OpenRazerProvider {
    fn name(&self) -> &'static str {
        BACKEND
    }

    async fn status(&self) -> BackendStatus {
        self.shared.status().await
    }

    async fn list_devices(&self) -> TuxResult<Vec<Device>> {
        self.shared.refresh().await
    }

    async fn device_state(&self, id: &str) -> TuxResult<DeviceState> {
        let c = self.shared.cached(id).await?;
        self.shared.read_state(&c).await
    }

    async fn apply(&self, id: &str, change: &SettingChange) -> TuxResult<()> {
        let c = self.shared.cached(id).await?;
        self.shared.write(&c, change).await
    }

    async fn dpi_reading(&self, id: &str) -> TuxResult<DpiReading> {
        let c = self.shared.cached(id).await?;
        self.shared.read_dpi_only(&c).await
    }

    async fn device_image_url(&self, id: &str) -> TuxResult<Option<String>> {
        let c = self.shared.cached(id).await?;
        let url: Option<String> = self
            .shared
            .read_opt(&c.path(), &c.intro, IFACE_MISC, "getDeviceImage")
            .await;
        Ok(url.map(|u| u.trim().to_owned()).filter(|u| !u.is_empty()))
    }

    fn events(&self) -> BoxStream<'static, DeviceEvent> {
        let rx = self.shared.tx.subscribe();
        if !self.shared.watcher_started.load(Ordering::Acquire) {
            match tokio::runtime::Handle::try_current() {
                Ok(h) => {
                    if !self.shared.watcher_started.swap(true, Ordering::AcqRel) {
                        h.spawn(watch(Arc::downgrade(&self.shared)));
                    }
                }
                Err(_) => tracing::warn!("No Tokio runtime: OpenRazer hotplug events disabled"),
            }
        }
        broadcast_stream(rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(device_path("XX1"), "/org/razer/device/XX1");
    }

    #[test]
    fn empty_state_shape() {
        let caps = Capabilities {
            lighting: vec![LightingZoneCaps {
                zone: LightingZone::Main,
                effects: vec![],
                brightness: true,
            }],
            ..Default::default()
        };
        assert_eq!(empty_like(&caps).lighting.len(), 1);
    }

    #[tokio::test]
    async fn rejects_bad_ids_without_io() {
        let p = OpenRazerProvider::new();
        let e = p.device_state("../../x").await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid);
        let e = p
            .apply("a b", &SettingChange::PollRate { hz: 1000 })
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid);
    }

    #[tokio::test]
    async fn no_bus_is_unavailable_and_fast() {
        let p = OpenRazerProvider::with_address("unix:path=/nonexistent/tuxrazer-test-bus");
        let t = std::time::Instant::now();
        let e = p.list_devices().await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::BackendUnavailable);
        let s = p.status().await;
        assert!(!s.available && s.detail.is_some());
        assert_eq!(
            p.device_state("XX1").await.unwrap_err().kind,
            ErrorKind::BackendUnavailable
        );
        assert!(t.elapsed() < CONNECT_TIMEOUT * 3);
    }

    /// Read-only check against a running daemon: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "needs a running OpenRazer daemon on the session bus"]
    async fn real_daemon_read_only() {
        let p = OpenRazerProvider::new();
        let status = p.status().await;
        println!("status: {status:?}");
        assert!(status.available);
        let devices = p.list_devices().await.unwrap();
        for d in &devices {
            println!(
                "{} {:?} {:?} caps={:?}",
                d.name, d.kind, d.vid_pid, d.capabilities
            );
            let st = p.device_state(&d.id).await.unwrap();
            println!("  state={st:?}");
        }
    }
}
