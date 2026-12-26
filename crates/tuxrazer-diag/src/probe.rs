// SPDX-License-Identifier: GPL-3.0-or-later
//! System access abstraction. Every check reads the system only through
//! [`SystemProbe`], so tests can substitute a fake. The real probe is
//! strictly read-only and unprivileged: it reads files, lists directories,
//! runs a few query commands with a timeout and asks the session bus.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Timeout applied to every external command.
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(3);
/// Timeout applied to every D-Bus call.
pub const DBUS_TIMEOUT: Duration = Duration::from_secs(3);

/// Result of running an external command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CmdOutcome {
    /// The command ran to completion. `success` mirrors the exit status.
    Finished { success: bool, stdout: String },
    /// The program is not installed (not found in `PATH`).
    NotFound,
    /// The command was killed after [`COMMAND_TIMEOUT`].
    TimedOut,
    /// Spawning or waiting failed for another reason.
    Error(String),
}

/// Ownership and accessibility of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileMeta {
    pub uid: u32,
    pub gid: u32,
    /// Permission bits (`mode & 0o7777`).
    pub mode: u32,
    /// The current process could open the file for reading.
    pub readable: bool,
}

/// A device object exported by the OpenRazer daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonDevice {
    pub serial: String,
    pub vid: u16,
    pub pid: u16,
    pub name: Option<String>,
}

/// Facts gathered from the session bus before the checks run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BusFacts {
    /// `Some(reason)` when the session bus could not be reached at all.
    pub unreachable: Option<String>,
    /// `org.razer` currently has an owner.
    pub razer_has_owner: bool,
    /// `razer.daemon.version()`, when the daemon answered.
    pub daemon_version: Option<String>,
    /// Devices from `razer.devices.getDevices` + `getVidPid`.
    /// `None` when the daemon is not running or the call failed.
    pub daemon_devices: Option<Vec<DaemonDevice>>,
    /// `org.kde.StatusNotifierWatcher` has an owner (a tray host exists).
    pub status_notifier_watcher: bool,
    /// `Some(reason)` when the system bus could not be reached.
    pub system_unreachable: Option<String>,
    /// `inputremapper.Control` has an owner on the system bus.
    pub remap_has_owner: bool,
    /// input-remapper's `hello` echoed back; `None` when not tried
    /// (only called when the daemon is already running).
    pub remap_hello: Option<bool>,
}

/// Read-only view of the system used by every check.
pub trait SystemProbe: Send + Sync {
    /// Reads a whole file. `None` if missing or unreadable.
    fn read_bytes(&self, path: &Path) -> Option<Vec<u8>>;
    /// Lists entry names of a directory. `None` if missing or unreadable.
    fn list_dir(&self, path: &Path) -> Option<Vec<String>>;
    /// Resolves a symlink target (not canonicalised).
    fn read_link(&self, path: &Path) -> Option<PathBuf>;
    /// Whether a path exists.
    fn exists(&self, path: &Path) -> bool;
    /// Ownership, mode and readability of a file, without reading it.
    fn file_meta(&self, path: &Path) -> Option<FileMeta>;
    /// Looks up a program in `PATH`.
    fn which(&self, program: &str) -> Option<PathBuf>;
    /// Runs a read-only query command with a timeout.
    fn run(&self, program: &str, args: &[&str]) -> CmdOutcome;
    /// Reads an environment variable (empty values count as unset).
    fn env_var(&self, key: &str) -> Option<String>;
    /// Session bus facts.
    fn bus(&self) -> &BusFacts;

    /// Reads a file as UTF-8 (lossy).
    fn read_to_string(&self, path: &Path) -> Option<String> {
        self.read_bytes(path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }
}

/// The probe used in production.
#[derive(Debug, Clone, Default)]
pub struct RealProbe {
    bus: BusFacts,
}

impl RealProbe {
    /// Builds a probe from already gathered bus facts.
    pub fn with_bus(bus: BusFacts) -> Self {
        Self { bus }
    }

    /// Gathers session bus facts, then returns a ready probe.
    pub async fn collect() -> Self {
        let mut bus = collect_bus_facts().await;
        collect_system_facts(&mut bus).await;
        Self::with_bus(bus)
    }
}

impl SystemProbe for RealProbe {
    fn read_bytes(&self, path: &Path) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }

    fn list_dir(&self, path: &Path) -> Option<Vec<String>> {
        let entries = std::fs::read_dir(path).ok()?;
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        Some(names)
    }

    fn read_link(&self, path: &Path) -> Option<PathBuf> {
        std::fs::read_link(path).ok()
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn file_meta(&self, path: &Path) -> Option<FileMeta> {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(path).ok()?;
        // Opening a sysfs attribute does not touch the hardware; only read() does.
        let readable = std::fs::File::open(path).is_ok();
        Some(FileMeta {
            uid: m.uid(),
            gid: m.gid(),
            mode: m.mode() & 0o7777,
            readable,
        })
    }

    fn which(&self, program: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|dir| dir.join(program))
            .find(|candidate| is_executable(candidate))
    }

    fn run(&self, program: &str, args: &[&str]) -> CmdOutcome {
        let Some(exe) = self.which(program) else {
            return CmdOutcome::NotFound;
        };
        run_with_timeout(&exe, args, COMMAND_TIMEOUT)
    }

    fn env_var(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.is_empty())
    }

    fn bus(&self) -> &BusFacts {
        &self.bus
    }
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

fn run_with_timeout(exe: &Path, args: &[&str], timeout: Duration) -> CmdOutcome {
    let mut child = match Command::new(exe)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return CmdOutcome::NotFound,
        Err(e) => return CmdOutcome::Error(e.to_string()),
    };
    // Drain stdout on a thread so a chatty command cannot block on a full pipe.
    let mut stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(out) = stdout.as_mut() {
            let _ = out.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return CmdOutcome::TimedOut;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return CmdOutcome::Error(e.to_string()),
        }
    };
    let out = reader.join().unwrap_or_default();
    CmdOutcome::Finished {
        success: status.success(),
        stdout: String::from_utf8_lossy(&out).into_owned(),
    }
}

async fn call(
    conn: &zbus::Connection,
    dest: &str,
    path: &str,
    iface: &str,
    method: &str,
    body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> Option<zbus::Message> {
    let fut = conn.call_method(Some(dest), path, Some(iface), method, body);
    tokio::time::timeout(DBUS_TIMEOUT, fut).await.ok()?.ok()
}

async fn name_has_owner(conn: &zbus::Connection, name: &str) -> Option<bool> {
    let reply = call(
        conn,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        &(name,),
    )
    .await?;
    reply.body().deserialize::<bool>().ok()
}

async fn razer(
    conn: &zbus::Connection,
    path: &str,
    iface: &str,
    method: &str,
) -> Option<zbus::Message> {
    call(conn, "org.razer", path, iface, method, &()).await
}

/// Asks the system bus about input-remapper. `hello` is only called when
/// `inputremapper.Control` already has an owner.
pub async fn collect_system_facts(facts: &mut BusFacts) {
    let conn = match tokio::time::timeout(DBUS_TIMEOUT, zbus::Connection::system()).await {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => {
            facts.system_unreachable = Some(e.to_string());
            return;
        }
        Err(_) => {
            facts.system_unreachable = Some("timed out connecting to the system bus".into());
            return;
        }
    };
    match name_has_owner(&conn, "inputremapper.Control").await {
        Some(true) => facts.remap_has_owner = true,
        Some(false) => return,
        None => {
            facts.system_unreachable = Some("NameHasOwner call failed".into());
            return;
        }
    }
    let reply = call(
        &conn,
        "inputremapper.Control",
        "/inputremapper/Control",
        "inputremapper.Control",
        "hello",
        &("tuxrazer-diag",),
    )
    .await;
    facts.remap_hello = Some(
        reply
            .and_then(|m| m.body().deserialize::<String>().ok())
            .is_some_and(|s| s == "tuxrazer-diag"),
    );
}

/// Queries the session bus. Never activates the daemon: `org.razer` methods
/// are only called after `NameHasOwner` confirms it is already running.
pub async fn collect_bus_facts() -> BusFacts {
    let conn = match tokio::time::timeout(DBUS_TIMEOUT, zbus::Connection::session()).await {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => {
            return BusFacts {
                unreachable: Some(e.to_string()),
                ..Default::default()
            };
        }
        Err(_) => {
            return BusFacts {
                unreachable: Some("timed out connecting to the session bus".into()),
                ..Default::default()
            };
        }
    };
    let mut facts = BusFacts {
        status_notifier_watcher: name_has_owner(&conn, "org.kde.StatusNotifierWatcher")
            .await
            .unwrap_or(false),
        ..Default::default()
    };
    match name_has_owner(&conn, "org.razer").await {
        Some(true) => facts.razer_has_owner = true,
        Some(false) => return facts,
        None => {
            facts.unreachable = Some("NameHasOwner call failed".into());
            return facts;
        }
    }
    if let Some(m) = razer(&conn, "/org/razer", "razer.daemon", "version").await {
        facts.daemon_version = m.body().deserialize::<String>().ok();
    }
    let serials = match razer(&conn, "/org/razer", "razer.devices", "getDevices").await {
        Some(m) => m.body().deserialize::<Vec<String>>().ok(),
        None => None,
    };
    if let Some(serials) = serials {
        let mut devices = Vec::new();
        for serial in serials {
            let path = format!("/org/razer/device/{serial}");
            let vidpid = match razer(&conn, &path, "razer.device.misc", "getVidPid").await {
                Some(m) => m.body().deserialize::<Vec<i32>>().ok(),
                None => None,
            };
            let name = match razer(&conn, &path, "razer.device.misc", "getDeviceName").await {
                Some(m) => m.body().deserialize::<String>().ok(),
                None => None,
            };
            if let Some([vid, pid]) = vidpid.as_deref() {
                devices.push(DaemonDevice {
                    serial,
                    vid: *vid as u16,
                    pid: *pid as u16,
                    name,
                });
            }
        }
        facts.daemon_devices = Some(devices);
    }
    facts
}
