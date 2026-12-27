// SPDX-License-Identifier: GPL-3.0-or-later
//! The individual checks. Each has a stable id; see [`all`] for the order.

use std::path::{Path, PathBuf};

use tuxrazer_core::{CheckStatus, DiagnosticCheck, Distro, FixHint};

use crate::hints::{self, advice, hint};
use crate::probe::{CmdOutcome, SystemProbe};

pub const RAZER_VID: u16 = 0x1532;
/// Kernel modules shipped by openrazer-driver; also their HID driver names.
pub const OPENRAZER_MODULES: [&str; 4] =
    ["razerkbd", "razermouse", "razeraccessory", "razerkraken"];
/// Sysfs driver name of the in-kernel `hid-razer` module.
pub const HID_RAZER_DRIVER: &str = "razer";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbDevice {
    pub sysfs_name: String,
    pub pid: u16,
    pub product: Option<String>,
}

impl UsbDevice {
    fn label(&self) -> String {
        match &self.product {
            Some(p) => format!("1532:{:04X} {p}", self.pid),
            None => format!("1532:{:04X}", self.pid),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidDevice {
    /// e.g. `0003:1532:026B.0001`.
    pub sysfs_name: String,
    pub pid: u16,
    pub driver: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub gid: u32,
    pub members: Vec<String>,
}

/// Facts shared by several checks, gathered once.
pub struct Ctx {
    pub distro: Distro,
    pub pretty_name: Option<String>,
    pub kernel: Option<String>,
    pub usb: Vec<UsbDevice>,
    pub hid: Vec<HidDevice>,
    pub loaded_modules: Vec<String>,
    pub groups: Vec<Group>,
    pub daemon_installed: bool,
}

impl Ctx {
    pub fn gather(p: &dyn SystemProbe) -> Self {
        let (distro, pretty_name) = match p.read_to_string(Path::new("/etc/os-release")) {
            Some(text) => parse_os_release(&text),
            None => (Distro::Other, None),
        };
        Self {
            distro,
            pretty_name,
            kernel: p
                .read_to_string(Path::new("/proc/sys/kernel/osrelease"))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            usb: usb_devices(p),
            hid: hid_devices(p),
            loaded_modules: loaded_modules(p),
            groups: p
                .read_to_string(Path::new("/etc/group"))
                .map(|t| parse_groups(&t))
                .unwrap_or_default(),
            daemon_installed: daemon_installed(p).is_some(),
        }
    }

    /// The group OpenRazer uses: `openrazer` if it exists, else `plugdev`.
    pub fn razer_group(&self) -> Option<&Group> {
        self.group("openrazer").or_else(|| self.group("plugdev"))
    }

    fn group(&self, name: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.name == name)
    }

    fn group_name(&self, gid: u32) -> String {
        self.groups
            .iter()
            .find(|g| g.gid == gid)
            .map(|g| g.name.clone())
            .unwrap_or_else(|| gid.to_string())
    }

    fn bound_hid(&self) -> impl Iterator<Item = &HidDevice> {
        self.hid.iter().filter(|h| {
            h.driver
                .as_deref()
                .is_some_and(|d| OPENRAZER_MODULES.contains(&d))
        })
    }
}

pub fn all(p: &dyn SystemProbe, ctx: &Ctx) -> Vec<DiagnosticCheck> {
    vec![
        distro(ctx),
        daemon_installed_check(p, ctx),
        daemon_service(p, ctx),
        daemon_running(p, ctx),
        user_group(p, ctx),
        driver_dkms(p, ctx),
        modules_loaded(ctx),
        secure_boot(p, ctx),
        devices_usb(ctx),
        sysfs_permissions(p, ctx),
        devices_supported(p, ctx),
        hid_razer(ctx),
        conflict_openrgb(p),
        conflict_clients(p),
        session_tray(p),
        crate::remap_checks::installed(p, ctx),
        crate::remap_checks::daemon(p, ctx),
        crate::remap_checks::dbus(p, ctx),
        crate::remap_checks::gestures(p, ctx),
        crate::remap_checks::security(p, ctx),
    ]
}

pub(crate) fn check(
    id: &str,
    title: &str,
    status: CheckStatus,
    detail: impl Into<String>,
    fix: Option<FixHint>,
) -> DiagnosticCheck {
    DiagnosticCheck {
        id: id.to_string(),
        title: title.to_string(),
        status,
        detail: detail.into(),
        fix,
    }
}

// ---------- parsing helpers ----------

pub fn parse_os_release(text: &str) -> (Distro, Option<String>) {
    let mut id = String::new();
    let mut like = String::new();
    let mut pretty = None;
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim().trim_matches('"').trim_matches('\'').to_string();
        match k.trim() {
            "ID" => id = v.to_lowercase(),
            "ID_LIKE" => like = v.to_lowercase(),
            "PRETTY_NAME" => pretty = Some(v),
            _ => {}
        }
    }
    let ids: Vec<&str> = std::iter::once(id.as_str())
        .chain(like.split_whitespace())
        .collect();
    let distro = ids
        .iter()
        .find_map(|i| match *i {
            "arch" | "cachyos" | "manjaro" | "endeavouros" | "garuda" | "artix" => {
                Some(Distro::Arch)
            }
            "debian" | "ubuntu" | "linuxmint" | "pop" | "elementary" | "zorin" | "neon" => {
                Some(Distro::Debian)
            }
            "fedora" | "rhel" | "centos" | "nobara" | "ultramarine" => Some(Distro::Fedora),
            s if s.starts_with("opensuse") || s == "suse" || s == "sles" => Some(Distro::OpenSuse),
            _ => None,
        })
        .unwrap_or(Distro::Other);
    (distro, pretty)
}

pub fn parse_groups(text: &str) -> Vec<Group> {
    text.lines()
        .filter_map(|line| {
            let mut f = line.split(':');
            let name = f.next()?.to_string();
            let _pw = f.next()?;
            let gid = f.next()?.parse().ok()?;
            let members = f
                .next()
                .unwrap_or("")
                .split(',')
                .filter(|m| !m.is_empty())
                .map(str::to_string)
                .collect();
            Some(Group { name, gid, members })
        })
        .collect()
}

fn read_trim(p: &dyn SystemProbe, path: &Path) -> Option<String> {
    p.read_to_string(path)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn usb_devices(p: &dyn SystemProbe) -> Vec<UsbDevice> {
    let base = Path::new("/sys/bus/usb/devices");
    let mut out = Vec::new();
    for name in p.list_dir(base).unwrap_or_default() {
        let dir = base.join(&name);
        let Some(vid) = read_trim(p, &dir.join("idVendor")) else {
            continue;
        };
        if u16::from_str_radix(&vid, 16).ok() != Some(RAZER_VID) {
            continue;
        }
        let Some(pid) =
            read_trim(p, &dir.join("idProduct")).and_then(|s| u16::from_str_radix(&s, 16).ok())
        else {
            continue;
        };
        out.push(UsbDevice {
            sysfs_name: name,
            pid,
            product: read_trim(p, &dir.join("product")),
        });
    }
    out
}

/// Parses `0003:1532:026B.0001` into the PID if the vendor is Razer.
fn razer_hid_pid(name: &str) -> Option<u16> {
    let mut parts = name.split(':');
    let _bus = parts.next()?;
    let vid = u16::from_str_radix(parts.next()?, 16).ok()?;
    let pid = u16::from_str_radix(parts.next()?.split('.').next()?, 16).ok()?;
    (vid == RAZER_VID).then_some(pid)
}

fn hid_devices(p: &dyn SystemProbe) -> Vec<HidDevice> {
    let base = Path::new("/sys/bus/hid/devices");
    let mut out = Vec::new();
    for name in p.list_dir(base).unwrap_or_default() {
        let Some(pid) = razer_hid_pid(&name) else {
            continue;
        };
        let driver = p
            .read_link(&base.join(&name).join("driver"))
            .and_then(|t| t.file_name().map(|n| n.to_string_lossy().into_owned()));
        out.push(HidDevice {
            sysfs_name: name,
            pid,
            driver,
        });
    }
    out
}

fn loaded_modules(p: &dyn SystemProbe) -> Vec<String> {
    p.read_to_string(Path::new("/proc/modules"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|m| OPENRAZER_MODULES.contains(m))
        .map(str::to_string)
        .collect()
}

fn daemon_installed(p: &dyn SystemProbe) -> Option<String> {
    if let Some(path) = p.which("openrazer-daemon") {
        return Some(path.display().to_string());
    }
    [
        "/usr/share/dbus-1/services/org.razer.service",
        "/usr/lib/systemd/user/openrazer-daemon.service",
        "/usr/local/share/dbus-1/services/org.razer.service",
    ]
    .into_iter()
    .find(|f| p.exists(Path::new(f)))
    .map(str::to_string)
}

fn processes(p: &dyn SystemProbe) -> Vec<(String, Vec<String>)> {
    let proc_dir = Path::new("/proc");
    let mut out = Vec::new();
    for name in p.list_dir(proc_dir).unwrap_or_default() {
        if !name.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let dir = proc_dir.join(&name);
        let comm = read_trim(p, &dir.join("comm")).unwrap_or_default();
        let argv = p
            .read_bytes(&dir.join("cmdline"))
            .map(|b| {
                b.split(|c| *c == 0)
                    .filter(|a| !a.is_empty())
                    .take(2)
                    .map(|a| {
                        let s = String::from_utf8_lossy(a);
                        s.rsplit('/').next().unwrap_or_default().to_string()
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push((comm, argv));
    }
    out
}

fn list_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "none".into()
    } else {
        items.join(", ")
    }
}

// ---------- checks ----------

fn distro(ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "distro.detected";
    const TITLE: &str = "Linux distribution";
    let family = match ctx.distro {
        Distro::Arch => "Arch family",
        Distro::Debian => "Debian/Ubuntu family",
        Distro::Fedora => "Fedora family",
        Distro::OpenSuse => "openSUSE family",
        Distro::Other => "unrecognised",
    };
    match (&ctx.pretty_name, ctx.distro) {
        (None, _) => check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            "/etc/os-release is missing; generic fix hints are shown.",
            None,
        ),
        (Some(name), Distro::Other) => check(
            ID,
            TITLE,
            CheckStatus::Warn,
            format!("{name} ({family}); generic fix hints are shown."),
            None,
        ),
        (Some(name), _) => check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("{name} ({family})."),
            None,
        ),
    }
}

fn daemon_installed_check(p: &dyn SystemProbe, ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "daemon.installed";
    const TITLE: &str = "OpenRazer daemon installed";
    match daemon_installed(p) {
        Some(found) => check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("Found {found}."),
            None,
        ),
        None => check(
            ID,
            TITLE,
            CheckStatus::Fail,
            "openrazer-daemon was not found in PATH and no D-Bus service or systemd unit file is installed.",
            Some(hints::install_daemon(ctx.distro)),
        ),
    }
}

fn daemon_service(p: &dyn SystemProbe, ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "daemon.service";
    const TITLE: &str = "openrazer-daemon user service";
    const UNIT: &str = "openrazer-daemon.service";
    if !ctx.daemon_installed {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            "The daemon is not installed.",
            None,
        );
    }
    let state = |verb: &str| match p.run("systemctl", &["--user", verb, UNIT]) {
        CmdOutcome::Finished { stdout, .. } => Ok(stdout.trim().to_string()),
        CmdOutcome::NotFound => {
            Err("systemctl is not available (not a systemd system?)".to_string())
        }
        CmdOutcome::TimedOut => Err("systemctl timed out".to_string()),
        CmdOutcome::Error(e) => Err(format!("systemctl failed: {e}")),
    };
    let active = match state("is-active") {
        Ok(s) => s,
        Err(e) => return check(ID, TITLE, CheckStatus::Skipped, e, None),
    };
    if active == "active" {
        return check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("{UNIT} is active."),
            None,
        );
    }
    let enabled = state("is-enabled").unwrap_or_else(|_| "unknown".into());
    if enabled == "enabled" {
        check(
            ID,
            TITLE,
            CheckStatus::Warn,
            format!("{UNIT} is enabled but {active}. It may have failed to start."),
            Some(hint(
                "Start the service and read its log.",
                &[
                    "systemctl --user start openrazer-daemon.service",
                    "journalctl --user -u openrazer-daemon.service -b",
                ],
                false,
            )),
        )
    } else {
        check(
            ID,
            TITLE,
            CheckStatus::Warn,
            format!(
                "{UNIT} is {active} and {enabled}. D-Bus can still start it on demand, but enabling it is more reliable."
            ),
            Some(hint(
                "Enable and start the user service.",
                &["systemctl --user enable --now openrazer-daemon.service"],
                false,
            )),
        )
    }
}

fn daemon_running(p: &dyn SystemProbe, ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "daemon.running";
    const TITLE: &str = "OpenRazer daemon on the session bus";
    let bus = p.bus();
    if let Some(reason) = &bus.unreachable {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            format!("Session bus unavailable: {reason}"),
            None,
        );
    }
    if bus.razer_has_owner {
        let version = bus.daemon_version.as_deref().unwrap_or("unknown");
        return check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("org.razer is owned; daemon version {version}."),
            None,
        );
    }
    let fix = if ctx.daemon_installed {
        hint(
            "Start the daemon. If it exits, run it in the foreground (openrazer-daemon -Fv) to see why.",
            &["systemctl --user start openrazer-daemon.service"],
            false,
        )
    } else {
        hints::install_daemon(ctx.distro)
    };
    check(
        ID,
        TITLE,
        CheckStatus::Fail,
        "Nothing owns org.razer on the session bus, so the daemon is not running.",
        Some(fix),
    )
}

fn user_group(p: &dyn SystemProbe, ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "user.group";
    const TITLE: &str = "User in the OpenRazer group";
    let Some(group) = ctx.razer_group() else {
        return check(
            ID,
            TITLE,
            CheckStatus::Fail,
            "Neither an 'openrazer' nor a 'plugdev' group exists. The OpenRazer packages normally create one.",
            Some(hints::install_daemon(ctx.distro)),
        );
    };
    let run_id = |args: &[&str]| match p.run("id", args) {
        CmdOutcome::Finished {
            success: true,
            stdout,
        } => Some(stdout.trim().to_string()),
        _ => None,
    };
    let Some(user) = run_id(&["-un"]) else {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            "Could not run 'id' to identify the user.",
            None,
        );
    };
    let session: Vec<String> = run_id(&["-nG"])
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let in_session = session.contains(&group.name);
    let configured = group.members.contains(&user);
    match (configured || in_session, in_session) {
        (_, true) => check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!(
                "{user} is in '{}' and the current session has it.",
                group.name
            ),
            None,
        ),
        (true, false) => check(
            ID,
            TITLE,
            CheckStatus::Warn,
            format!(
                "{user} was added to '{}', but this session does not have the group yet.",
                group.name
            ),
            Some(advice(
                "Log out and back in (or reboot) so the new group applies.",
            )),
        ),
        (false, _) => check(
            ID,
            TITLE,
            CheckStatus::Fail,
            format!("{user} is not in the '{}' group.", group.name),
            Some(hints::join_group(&group.name)),
        ),
    }
}

fn module_files(p: &dyn SystemProbe, kernel: &str) -> Vec<String> {
    let mut found = Vec::new();
    for root in ["/lib/modules", "/usr/lib/modules"] {
        for sub in ["updates/dkms", "updates", "extra", "kernel/drivers/hid"] {
            let dir = PathBuf::from(root).join(kernel).join(sub);
            for f in p.list_dir(&dir).unwrap_or_default() {
                if f.starts_with("razer") && f.contains(".ko") && !found.contains(&f) {
                    found.push(f);
                }
            }
        }
    }
    found
}

fn driver_dkms(p: &dyn SystemProbe, ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "driver.dkms";
    const TITLE: &str = "OpenRazer driver built for the running kernel";
    let Some(kernel) = ctx.kernel.as_deref() else {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            "Could not read the running kernel release.",
            None,
        );
    };
    let mut other_kernels = Vec::new();
    if let CmdOutcome::Finished { stdout, .. } = p.run("dkms", &["status"]) {
        for line in stdout.lines().filter(|l| l.starts_with("openrazer-driver")) {
            let fields: Vec<&str> = line.split([',', ':']).map(str::trim).collect();
            let installed = line.trim_end().ends_with("installed");
            if fields.contains(&kernel) && installed {
                return check(
                    ID,
                    TITLE,
                    CheckStatus::Pass,
                    format!("dkms: {}", line.trim()),
                    None,
                );
            }
            other_kernels.push(line.trim().to_string());
        }
    }
    let files = module_files(p, kernel);
    if !files.is_empty() {
        return check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("Module files for {kernel}: {}.", files.join(", ")),
            None,
        );
    }
    if !ctx.loaded_modules.is_empty() {
        return check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!(
                "No module files found, but {} is loaded.",
                ctx.loaded_modules.join(", ")
            ),
            None,
        );
    }
    let detail = if other_kernels.is_empty() {
        format!("No OpenRazer modules found for kernel {kernel}.")
    } else {
        format!(
            "Built for other kernels only, not {kernel}: {}",
            other_kernels.join("; ")
        )
    };
    check(
        ID,
        TITLE,
        CheckStatus::Fail,
        detail,
        Some(hints::build_driver(ctx.distro)),
    )
}

fn modules_loaded(ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "modules.loaded";
    const TITLE: &str = "OpenRazer kernel modules loaded";
    if !ctx.loaded_modules.is_empty() {
        return check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("Loaded: {}.", ctx.loaded_modules.join(", ")),
            None,
        );
    }
    let status = if ctx.usb.is_empty() {
        CheckStatus::Warn
    } else {
        CheckStatus::Fail
    };
    check(
        ID,
        TITLE,
        status,
        "None of razerkbd, razermouse, razeraccessory or razerkraken is loaded.",
        Some(hints::load_modules()),
    )
}

/// `Some(true)` if Secure Boot is on, `None` if unknown or not EFI.
fn secure_boot_state(p: &dyn SystemProbe) -> Result<bool, String> {
    if let CmdOutcome::Finished { stdout, .. } = p.run("mokutil", &["--sb-state"]) {
        let s = stdout.to_lowercase();
        if s.contains("secureboot enabled") {
            return Ok(true);
        }
        if s.contains("secureboot disabled") || s.contains("not support") {
            return Ok(false);
        }
    }
    if !p.exists(Path::new("/sys/firmware/efi")) {
        return Err("Not booted in EFI mode; Secure Boot does not apply.".into());
    }
    let dir = Path::new("/sys/firmware/efi/efivars");
    let var = p
        .list_dir(dir)
        .unwrap_or_default()
        .into_iter()
        .find(|n| n.starts_with("SecureBoot-"));
    match var.and_then(|v| p.read_bytes(&dir.join(v))) {
        // 4 attribute bytes, then the value.
        Some(bytes) if bytes.len() >= 5 => Ok(bytes[4] == 1),
        _ => Err("Could not read the SecureBoot EFI variable.".into()),
    }
}

fn secure_boot(p: &dyn SystemProbe, ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "secureboot.state";
    const TITLE: &str = "Secure Boot";
    match secure_boot_state(p) {
        Err(reason) => check(ID, TITLE, CheckStatus::Skipped, reason, None),
        Ok(false) => check(
            ID,
            TITLE,
            CheckStatus::Pass,
            "Secure Boot is disabled.",
            None,
        ),
        Ok(true) if !ctx.loaded_modules.is_empty() => check(
            ID,
            TITLE,
            CheckStatus::Pass,
            "Secure Boot is enabled and the OpenRazer modules are loaded, so they are signed.",
            None,
        ),
        Ok(true) => check(
            ID,
            TITLE,
            CheckStatus::Warn,
            "Secure Boot is enabled and no OpenRazer module is loaded. Unsigned DKMS modules are refused by the kernel.",
            Some(hint(
                "Enroll the DKMS signing key (you will be asked to confirm it at the next boot), or disable Secure Boot in the firmware settings.",
                &["sudo mokutil --import /var/lib/dkms/mok.pub"],
                true,
            )),
        ),
    }
}

fn devices_usb(ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "devices.usb";
    const TITLE: &str = "Razer USB devices connected";
    if ctx.usb.is_empty() {
        return check(
            ID,
            TITLE,
            CheckStatus::Warn,
            "No USB device with vendor id 1532 is connected.",
            Some(advice(
                "Connect the device directly or try another USB port.",
            )),
        );
    }
    let list: Vec<String> = ctx.usb.iter().map(UsbDevice::label).collect();
    check(
        ID,
        TITLE,
        CheckStatus::Pass,
        format!("{} found: {}.", list.len(), list.join("; ")),
        None,
    )
}

fn sysfs_permissions(p: &dyn SystemProbe, ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "sysfs.permissions";
    const TITLE: &str = "Driver sysfs file permissions";
    let bound: Vec<&HidDevice> = ctx.bound_hid().collect();
    if bound.is_empty() {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            "No Razer device is bound to an OpenRazer driver.",
            None,
        );
    }
    // OpenRazer's own udev helper (razer_mount) hands the files to `plugdev`,
    // while some packages use `openrazer`; either is fine for the daemon.
    let accepted: Vec<&Group> = ["openrazer", "plugdev"]
        .iter()
        .filter_map(|n| ctx.group(n))
        .collect();
    let base = Path::new("/sys/bus/hid/devices");
    let mut good = Vec::new();
    let mut bad = Vec::new();
    for dev in bound {
        for attr in ["device_type", "device_serial"] {
            let path = base.join(&dev.sysfs_name).join(attr);
            let Some(meta) = p.file_meta(&path) else {
                continue;
            };
            let group = ctx.group_name(meta.gid);
            let right_group = accepted.iter().any(|g| g.gid == meta.gid) && meta.mode & 0o040 != 0;
            let desc = format!(
                "{}/{attr} ({}:{group} {:o}{})",
                dev.sysfs_name,
                if meta.uid == 0 {
                    "root".to_string()
                } else {
                    meta.uid.to_string()
                },
                meta.mode,
                if meta.readable { "" } else { ", not readable" }
            );
            if meta.readable && (right_group || meta.mode & 0o004 != 0) {
                good.push(desc);
            } else {
                bad.push(desc);
            }
        }
    }
    let expected_name = if accepted.is_empty() {
        "openrazer/plugdev".to_string()
    } else {
        accepted
            .iter()
            .map(|g| g.name.as_str())
            .collect::<Vec<_>>()
            .join("' or '")
    };
    if !bad.is_empty() {
        return check(
            ID,
            TITLE,
            CheckStatus::Fail,
            format!(
                "Driver files are not readable by the '{expected_name}' group, so the daemon cannot use these devices: {}.",
                bad.join("; ")
            ),
            Some(hints::fix_permissions()),
        );
    }
    if good.is_empty() {
        return check(
            ID,
            TITLE,
            CheckStatus::Warn,
            "Devices are bound to an OpenRazer driver but expose no device_type or device_serial file.",
            Some(hints::fix_permissions()),
        );
    }
    check(
        ID,
        TITLE,
        CheckStatus::Pass,
        format!("Readable via group '{expected_name}': {}.", good.join("; ")),
        None,
    )
}

fn is_webcam_pid(pid: u16) -> bool {
    (0x0E00..=0x0EFF).contains(&pid)
}

fn devices_supported(p: &dyn SystemProbe, ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "devices.supported";
    const TITLE: &str = "Connected devices exposed by OpenRazer";
    if ctx.usb.is_empty() {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            "No Razer device connected.",
            None,
        );
    }
    let Some(exposed) = p.bus().daemon_devices.as_ref() else {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            "The daemon is not running, so its device list is unavailable.",
            None,
        );
    };
    let mut ok = Vec::new();
    let mut bound_missing = Vec::new();
    let mut unsupported = Vec::new();
    for dev in &ctx.usb {
        if exposed
            .iter()
            .any(|d| d.vid == RAZER_VID && d.pid == dev.pid)
        {
            ok.push(dev.label());
            continue;
        }
        let bound = ctx.bound_hid().any(|h| h.pid == dev.pid);
        if bound {
            bound_missing.push(dev.label());
        } else if is_webcam_pid(dev.pid) {
            unsupported.push(format!(
                "{} (webcam: OpenRazer does not manage webcams; use V4L2 tools such as v4l2-ctl)",
                dev.label()
            ));
        } else {
            unsupported.push(format!(
                "{} (not supported by your OpenRazer version)",
                dev.label()
            ));
        }
    }
    let mut parts = Vec::new();
    if !ok.is_empty() {
        parts.push(format!("Exposed: {}.", ok.join("; ")));
    }
    if !bound_missing.is_empty() {
        parts.push(format!(
            "Bound to an OpenRazer driver but not exposed by the daemon: {}. See the sysfs.permissions check, then restart the daemon.",
            bound_missing.join("; ")
        ));
    }
    if !unsupported.is_empty() {
        parts.push(format!("Not exposed: {}.", unsupported.join("; ")));
    }
    let detail = parts.join(" ");
    if !bound_missing.is_empty() {
        check(
            ID,
            TITLE,
            CheckStatus::Fail,
            detail,
            Some(hints::fix_permissions()),
        )
    } else if !unsupported.is_empty() {
        check(
            ID,
            TITLE,
            CheckStatus::Warn,
            detail,
            Some(advice(format!(
                "Check whether a newer OpenRazer release supports these devices: {}",
                hints::DEVICES_URL
            ))),
        )
    } else {
        check(ID, TITLE, CheckStatus::Pass, detail, None)
    }
}

fn hid_razer(ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "driver.hid_razer";
    const TITLE: &str = "In-kernel hid-razer driver";
    let bindings: Vec<String> = ctx
        .hid
        .iter()
        .map(|h| {
            format!(
                "{}: {}",
                h.sysfs_name,
                h.driver.as_deref().unwrap_or("unbound")
            )
        })
        .collect();
    let conflicts: Vec<String> = ctx
        .hid
        .iter()
        .filter(|h| h.driver.as_deref() == Some(HID_RAZER_DRIVER))
        .map(|h| h.sysfs_name.clone())
        .collect();
    if conflicts.is_empty() {
        return check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!(
                "No Razer device is bound to hid-razer. Bindings: {}.",
                list_or_none(&bindings)
            ),
            None,
        );
    }
    check(
        ID,
        TITLE,
        CheckStatus::Warn,
        format!(
            "The in-kernel hid-razer driver holds {}; OpenRazer cannot use those devices.",
            conflicts.join(", ")
        ),
        Some(hint(
            "Blacklist hid_razer so razerkbd binds instead, then replug the device or reboot.",
            &["echo 'blacklist hid_razer' | sudo tee /etc/modprobe.d/blacklist-hid-razer.conf"],
            true,
        )),
    )
}

fn conflict_openrgb(p: &dyn SystemProbe) -> DiagnosticCheck {
    const ID: &str = "conflict.openrgb";
    const TITLE: &str = "OpenRGB not running";
    let running = processes(p).iter().any(|(comm, argv)| {
        comm.to_lowercase().contains("openrgb")
            || argv
                .first()
                .is_some_and(|a| a.to_lowercase().contains("openrgb"))
    });
    if running {
        check(
            ID,
            TITLE,
            CheckStatus::Warn,
            "OpenRGB is running. It talks to Razer devices directly, and on Linux nothing serialises that with OpenRazer, so lighting can flicker or commands can fail.",
            Some(advice(
                "Close OpenRGB, or disable its Razer controllers, while using TuxRazer.",
            )),
        )
    } else {
        check(
            ID,
            TITLE,
            CheckStatus::Pass,
            "OpenRGB is not running.",
            None,
        )
    }
}

fn conflict_clients(p: &dyn SystemProbe) -> DiagnosticCheck {
    const ID: &str = "conflict.clients";
    const TITLE: &str = "Other OpenRazer front-ends";
    let mut found = Vec::new();
    for (comm, argv) in processes(p) {
        let names = std::iter::once(comm.as_str()).chain(argv.iter().map(String::as_str));
        for n in names {
            let n = n.to_lowercase();
            let label = if n.starts_with("polychromatic") {
                "Polychromatic"
            } else if n == "razergenie" {
                "RazerGenie"
            } else {
                continue;
            };
            if !found.iter().any(|f: &String| f == label) {
                found.push(label.to_string());
            }
        }
    }
    let detail = if found.is_empty() {
        "Neither Polychromatic nor RazerGenie is running.".to_string()
    } else {
        format!(
            "Running: {}. They share the same daemon; settings changed there also show up here.",
            found.join(", ")
        )
    };
    check(ID, TITLE, CheckStatus::Pass, detail, None)
}

fn session_tray(p: &dyn SystemProbe) -> DiagnosticCheck {
    const ID: &str = "session.tray";
    const TITLE: &str = "Session type and tray support";
    let session = p
        .env_var("XDG_SESSION_TYPE")
        .or_else(|| p.env_var("WAYLAND_DISPLAY").map(|_| "wayland".into()))
        .or_else(|| p.env_var("DISPLAY").map(|_| "x11".into()))
        .unwrap_or_else(|| "unknown".into());
    let desktop = p
        .env_var("XDG_CURRENT_DESKTOP")
        .unwrap_or_else(|| "unknown desktop".into());
    let bus = p.bus();
    if let Some(reason) = &bus.unreachable {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            format!("{session} session on {desktop}; session bus unavailable: {reason}"),
            None,
        );
    }
    if bus.status_notifier_watcher {
        check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("{session} session on {desktop}; a StatusNotifier tray host is available."),
            None,
        )
    } else {
        check(
            ID,
            TITLE,
            CheckStatus::Warn,
            format!(
                "{session} session on {desktop}; no StatusNotifier host (org.kde.StatusNotifierWatcher), so the tray icon will not appear."
            ),
            Some(advice(
                "On Hyprland or Sway, run a bar with a tray module (for example Waybar's 'tray'). On GNOME, enable the AppIndicator extension.",
            )),
        )
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
