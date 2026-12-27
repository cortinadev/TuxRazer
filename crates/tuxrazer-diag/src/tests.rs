// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests for every check, driven by an in-memory fake system.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tuxrazer_core::{CheckStatus, DiagnosticCheck, DiagnosticReport, Distro};

use crate::probe::{BusFacts, CmdOutcome, DaemonDevice, FileMeta, SystemProbe};

const KERNEL: &str = "6.12.1-arch1-1";
const IR_PKG: &str = "/usr/lib/python3.14/site-packages/inputremapper";
const OPENRAZER_GID: u32 = 949;

#[derive(Default)]
struct FakeProbe {
    files: BTreeMap<PathBuf, Vec<u8>>,
    links: BTreeMap<PathBuf, PathBuf>,
    metas: BTreeMap<PathBuf, FileMeta>,
    extra_paths: BTreeSet<PathBuf>,
    programs: BTreeSet<String>,
    commands: BTreeMap<String, CmdOutcome>,
    env: BTreeMap<String, String>,
    bus: BusFacts,
}

impl FakeProbe {
    fn file(&mut self, path: &str, content: &str) -> &mut Self {
        self.files.insert(path.into(), content.as_bytes().to_vec());
        self
    }
    fn remove_prefix(&mut self, prefix: &str) {
        self.files.retain(|p, _| !p.starts_with(prefix));
        self.links.retain(|p, _| !p.starts_with(prefix));
        self.metas.retain(|p, _| !p.starts_with(prefix));
        self.extra_paths.retain(|p| !p.starts_with(prefix));
    }
    fn cmd(&mut self, line: &str, success: bool, stdout: &str) -> &mut Self {
        self.commands.insert(
            line.into(),
            CmdOutcome::Finished {
                success,
                stdout: stdout.into(),
            },
        );
        self
    }
    fn all_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.files
            .keys()
            .chain(self.links.keys())
            .chain(self.metas.keys())
            .chain(self.extra_paths.iter())
    }
    fn usb(&mut self, port: &str, pid: &str, product: &str) {
        let d = format!("/sys/bus/usb/devices/{port}");
        self.file(&format!("{d}/idVendor"), "1532\n");
        self.file(&format!("{d}/idProduct"), &format!("{pid}\n"));
        self.file(&format!("{d}/product"), &format!("{product}\n"));
    }
    fn hid(&mut self, name: &str, driver: Option<&str>, readable: bool, gid: u32) {
        let d = PathBuf::from(format!("/sys/bus/hid/devices/{name}"));
        self.extra_paths.insert(d.clone());
        if let Some(drv) = driver {
            self.links.insert(
                d.join("driver"),
                format!("../../../../bus/hid/drivers/{drv}").into(),
            );
            if drv.starts_with("razer") && drv != "razer" {
                for attr in ["device_type", "device_serial"] {
                    self.metas.insert(
                        d.join(attr),
                        FileMeta {
                            uid: 0,
                            gid,
                            mode: 0o660,
                            readable,
                        },
                    );
                }
            }
        }
    }
    fn set_modules(&mut self, mods: &[&str]) {
        let text: String = mods
            .iter()
            .map(|m| format!("{m} 163840 0 - Live 0x0000000000000000 (OE)\n"))
            .collect();
        self.file("/proc/modules", &format!("{text}snd 1 0 - Live 0x0\n"));
    }
    fn process(&mut self, pid: u32, comm: &str, cmdline: &[&str]) {
        self.file(&format!("/proc/{pid}/comm"), &format!("{comm}\n"));
        self.files.insert(
            format!("/proc/{pid}/cmdline").into(),
            cmdline.join("\0").into_bytes(),
        );
    }

    /// A fully working Arch system with a Huntsman V2 TKL and a Mouse Dock Pro.
    fn healthy() -> Self {
        let mut p = FakeProbe::default();
        p.file(
            "/etc/os-release",
            "NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nID=arch\n",
        )
        .file("/proc/sys/kernel/osrelease", &format!("{KERNEL}\n"))
        .file(
            "/etc/group",
            &format!("root:x:0:\nwheel:x:998:alice\nopenrazer:x:{OPENRAZER_GID}:alice\n"),
        );
        p.programs
            .extend(["openrazer-daemon", "systemctl", "id", "dkms"].map(String::from));
        p.cmd(
            "systemctl --user is-active openrazer-daemon.service",
            true,
            "active\n",
        )
        .cmd("id -un", true, "alice\n")
        .cmd("id -nG", true, "alice wheel openrazer\n")
        .cmd(
            "dkms status",
            true,
            &format!(
                "openrazer-driver/3.12.5, 6.6.1-lts, x86_64: installed\nopenrazer-driver/3.12.5, {KERNEL}, x86_64: installed\n"
            ),
        );
        p.set_modules(&["razerkbd", "razeraccessory"]);
        p.extra_paths.insert("/sys/firmware/efi".into());
        p.files.insert(
            "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c".into(),
            vec![6, 0, 0, 0, 0],
        );
        p.usb("1-1", "026b", "Razer Huntsman V2 Tenkeyless");
        p.usb("1-2", "00a4", "Razer Mouse Dock Pro");
        p.file("/sys/bus/usb/devices/1-1:1.0/bInterfaceNumber", "00\n");
        p.hid("0003:1532:026B.0001", Some("razerkbd"), true, OPENRAZER_GID);
        p.hid(
            "0003:1532:00A4.0007",
            Some("razeraccessory"),
            true,
            OPENRAZER_GID,
        );
        p.process(1, "systemd", &["/sbin/init"]);
        p.process(
            4242,
            "python3",
            &["/usr/bin/python3", "/usr/bin/openrazer-daemon"],
        );
        p.env.insert("XDG_SESSION_TYPE".into(), "wayland".into());
        p.env
            .insert("XDG_CURRENT_DESKTOP".into(), "Hyprland".into());
        p.bus = BusFacts {
            unreachable: None,
            razer_has_owner: true,
            daemon_version: Some("3.12.5".into()),
            daemon_devices: Some(vec![
                DaemonDevice {
                    serial: "XX1".into(),
                    vid: 0x1532,
                    pid: 0x026B,
                    name: Some("Razer Huntsman V2 Tenkeyless".into()),
                },
                DaemonDevice {
                    serial: "XX2".into(),
                    vid: 0x1532,
                    pid: 0x00A4,
                    name: Some("Razer Mouse Dock Pro".into()),
                },
            ]),
            status_notifier_watcher: true,
            system_unreachable: None,
            remap_has_owner: true,
            remap_hello: Some(true),
        };
        // input-remapper with gestures, running, D-Bus access hardened.
        p.file(
            &format!("{IR_PKG}/installation_info.py"),
            "VERSION = \"2.2.1\"\n",
        )
        .file(&format!("{IR_PKG}/injection/macros/tasks/gesture.py"), "")
        .file(
            crate::remap_checks::DROP_IN,
            &crate::remap_checks::hardening_policy("alice"),
        )
        .file(
            "/usr/share/dbus-1/system.d/inputremapper.Control.conf",
            "<busconfig/>",
        )
        .cmd("systemctl is-active input-remapper", true, "active\n");
        p.programs.insert("input-remapper-service".into());
        p
    }

    fn without_input_remapper(&mut self) {
        self.remove_prefix("/usr/lib/python3.14");
        self.programs.remove("input-remapper-service");
    }
}

impl SystemProbe for FakeProbe {
    fn read_bytes(&self, path: &Path) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }
    fn list_dir(&self, path: &Path) -> Option<Vec<String>> {
        let mut names = BTreeSet::new();
        for p in self.all_paths() {
            if let Ok(rest) = p.strip_prefix(path)
                && let Some(first) = rest.components().next()
            {
                names.insert(first.as_os_str().to_string_lossy().into_owned());
            }
        }
        (!names.is_empty()).then(|| names.into_iter().collect())
    }
    fn read_link(&self, path: &Path) -> Option<PathBuf> {
        self.links.get(path).cloned()
    }
    fn exists(&self, path: &Path) -> bool {
        self.all_paths().any(|p| p.starts_with(path))
    }
    fn file_meta(&self, path: &Path) -> Option<FileMeta> {
        self.metas.get(path).copied()
    }
    fn which(&self, program: &str) -> Option<PathBuf> {
        self.programs
            .contains(program)
            .then(|| PathBuf::from("/usr/bin").join(program))
    }
    fn run(&self, program: &str, args: &[&str]) -> CmdOutcome {
        if !self.programs.contains(program) {
            return CmdOutcome::NotFound;
        }
        let line = std::iter::once(program)
            .chain(args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ");
        self.commands
            .get(&line)
            .cloned()
            .unwrap_or(CmdOutcome::Finished {
                success: false,
                stdout: String::new(),
            })
    }
    fn env_var(&self, key: &str) -> Option<String> {
        self.env.get(key).cloned()
    }
    fn bus(&self) -> &BusFacts {
        &self.bus
    }
}

fn report(p: &FakeProbe) -> DiagnosticReport {
    crate::run_with(p)
}

fn get<'a>(r: &'a DiagnosticReport, id: &str) -> &'a DiagnosticCheck {
    r.checks
        .iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("missing check {id}"))
}

fn status(p: &FakeProbe, id: &str) -> CheckStatus {
    get(&report(p), id).status
}

const ALL_IDS: [&str; 20] = [
    "distro.detected",
    "daemon.installed",
    "daemon.service",
    "daemon.running",
    "user.group",
    "driver.dkms",
    "modules.loaded",
    "secureboot.state",
    "devices.usb",
    "sysfs.permissions",
    "devices.supported",
    "driver.hid_razer",
    "conflict.openrgb",
    "conflict.clients",
    "session.tray",
    "remap.installed",
    "remap.daemon",
    "remap.dbus",
    "remap.gestures",
    "remap.security",
];

#[test]
fn healthy_system_passes_everything() {
    let r = report(&FakeProbe::healthy());
    assert_eq!(r.distro, Distro::Arch);
    let ids: Vec<&str> = r.checks.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ALL_IDS);
    for c in &r.checks {
        assert_eq!(c.status, CheckStatus::Pass, "{}: {}", c.id, c.detail);
        assert!(c.fix.is_none(), "{} has a fix", c.id);
    }
    assert!(get(&r, "daemon.running").detail.contains("3.12.5"));
    assert!(r.generated_at.ends_with('Z'));
}

#[test]
fn report_serialises_to_json() {
    let json = serde_json::to_value(report(&FakeProbe::healthy())).unwrap();
    assert_eq!(json["distro"], "arch");
    assert_eq!(json["checks"][0]["id"], "distro.detected");
    assert!(json["generatedAt"].is_string());
}

#[test]
fn empty_system_does_not_panic() {
    let r = report(&FakeProbe::default());
    assert_eq!(r.checks.len(), ALL_IDS.len());
    assert_eq!(r.distro, Distro::Other);
    assert_eq!(get(&r, "distro.detected").status, CheckStatus::Skipped);
    assert_eq!(get(&r, "daemon.installed").status, CheckStatus::Fail);
    assert_eq!(get(&r, "daemon.service").status, CheckStatus::Skipped);
    assert_eq!(get(&r, "user.group").status, CheckStatus::Fail);
    assert_eq!(get(&r, "driver.dkms").status, CheckStatus::Skipped);
    assert_eq!(get(&r, "modules.loaded").status, CheckStatus::Warn);
    assert_eq!(get(&r, "secureboot.state").status, CheckStatus::Skipped);
    assert_eq!(get(&r, "devices.usb").status, CheckStatus::Warn);
    assert_eq!(get(&r, "sysfs.permissions").status, CheckStatus::Skipped);
    assert_eq!(get(&r, "devices.supported").status, CheckStatus::Skipped);
}

#[test]
fn distro_families_are_detected() {
    use crate::checks::parse_os_release;
    let cases = [
        ("ID=cachyos\nID_LIKE=arch\n", Distro::Arch),
        ("ID=ubuntu\nID_LIKE=debian\n", Distro::Debian),
        ("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n", Distro::Debian),
        ("ID=fedora\n", Distro::Fedora),
        (
            "ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n",
            Distro::OpenSuse,
        ),
        ("ID=nixos\n", Distro::Other),
    ];
    for (text, want) in cases {
        assert_eq!(parse_os_release(text).0, want, "{text}");
    }
}

#[test]
fn unknown_distro_warns_and_gets_generic_hints() {
    let mut p = FakeProbe::healthy();
    p.file("/etc/os-release", "PRETTY_NAME=\"NixOS\"\nID=nixos\n");
    p.programs.remove("openrazer-daemon");
    let r = report(&p);
    assert_eq!(get(&r, "distro.detected").status, CheckStatus::Warn);
    let fix = get(&r, "daemon.installed").fix.clone().unwrap();
    assert!(fix.commands.is_empty());
    assert!(fix.summary.contains("openrazer.github.io"));
}

#[test]
fn missing_daemon_fails_with_distro_install_hint() {
    let mut p = FakeProbe::healthy();
    p.programs.remove("openrazer-daemon");
    p.bus.razer_has_owner = false;
    p.bus.daemon_version = None;
    p.bus.daemon_devices = None;
    let r = report(&p);
    let installed = get(&r, "daemon.installed");
    assert_eq!(installed.status, CheckStatus::Fail);
    let fix = installed.fix.as_ref().unwrap();
    assert!(fix.requires_root);
    assert!(fix.commands[0].contains("pacman"));
    assert_eq!(get(&r, "daemon.service").status, CheckStatus::Skipped);
    assert_eq!(get(&r, "daemon.running").status, CheckStatus::Fail);
    assert_eq!(get(&r, "devices.supported").status, CheckStatus::Skipped);
}

#[test]
fn install_hints_differ_per_distro() {
    for (os, needle) in [
        ("ID=ubuntu\nID_LIKE=debian\n", "apt"),
        ("ID=fedora\n", "dnf"),
        ("ID=opensuse-tumbleweed\n", "zypper"),
    ] {
        let mut p = FakeProbe::healthy();
        p.file("/etc/os-release", os);
        p.programs.remove("openrazer-daemon");
        let r = report(&p);
        let fix = get(&r, "daemon.installed").fix.clone().unwrap();
        assert!(fix.commands.iter().any(|c| c.contains(needle)), "{os}");
    }
}

#[test]
fn daemon_detected_from_dbus_service_file() {
    let mut p = FakeProbe::healthy();
    p.programs.remove("openrazer-daemon");
    p.file(
        "/usr/share/dbus-1/services/org.razer.service",
        "[D-BUS Service]\n",
    );
    assert_eq!(status(&p, "daemon.installed"), CheckStatus::Pass);
}

#[test]
fn service_inactive_and_disabled_warns_without_root() {
    let mut p = FakeProbe::healthy();
    p.cmd(
        "systemctl --user is-active openrazer-daemon.service",
        false,
        "inactive\n",
    )
    .cmd(
        "systemctl --user is-enabled openrazer-daemon.service",
        false,
        "disabled\n",
    );
    let r = report(&p);
    let c = get(&r, "daemon.service");
    assert_eq!(c.status, CheckStatus::Warn);
    let fix = c.fix.as_ref().unwrap();
    assert!(!fix.requires_root);
    assert!(fix.commands[0].contains("enable --now"));
}

#[test]
fn service_enabled_but_failed_warns() {
    let mut p = FakeProbe::healthy();
    p.cmd(
        "systemctl --user is-active openrazer-daemon.service",
        false,
        "failed\n",
    )
    .cmd(
        "systemctl --user is-enabled openrazer-daemon.service",
        true,
        "enabled\n",
    );
    let r = report(&p);
    let c = get(&r, "daemon.service");
    assert_eq!(c.status, CheckStatus::Warn);
    assert!(c.detail.contains("failed"));
}

#[test]
fn missing_tools_are_skipped_not_errors() {
    let mut p = FakeProbe::healthy();
    p.programs.retain(|x| x == "openrazer-daemon");
    let r = report(&p);
    assert_eq!(get(&r, "daemon.service").status, CheckStatus::Skipped);
    assert_eq!(get(&r, "user.group").status, CheckStatus::Skipped);
    // dkms missing: falls back to module files, then loaded modules.
    assert_eq!(get(&r, "driver.dkms").status, CheckStatus::Pass);
}

#[test]
fn timed_out_command_is_skipped() {
    let mut p = FakeProbe::healthy();
    p.commands.insert(
        "systemctl --user is-active openrazer-daemon.service".into(),
        CmdOutcome::TimedOut,
    );
    let r = report(&p);
    let c = get(&r, "daemon.service");
    assert_eq!(c.status, CheckStatus::Skipped);
    assert!(c.detail.contains("timed out"));
}

#[test]
fn daemon_not_on_bus_fails() {
    let mut p = FakeProbe::healthy();
    p.bus.razer_has_owner = false;
    p.bus.daemon_version = None;
    p.bus.daemon_devices = None;
    let r = report(&p);
    let c = get(&r, "daemon.running");
    assert_eq!(c.status, CheckStatus::Fail);
    assert!(!c.fix.as_ref().unwrap().requires_root);
}

#[test]
fn unreachable_bus_skips_bus_checks() {
    let mut p = FakeProbe::healthy();
    p.bus = BusFacts {
        unreachable: Some("no DBUS_SESSION_BUS_ADDRESS".into()),
        ..Default::default()
    };
    let r = report(&p);
    assert_eq!(get(&r, "daemon.running").status, CheckStatus::Skipped);
    assert_eq!(get(&r, "devices.supported").status, CheckStatus::Skipped);
    assert_eq!(get(&r, "session.tray").status, CheckStatus::Skipped);
}

#[test]
fn user_not_in_group_fails_with_gpasswd() {
    let mut p = FakeProbe::healthy();
    p.file("/etc/group", &format!("openrazer:x:{OPENRAZER_GID}:\n"));
    p.cmd("id -nG", true, "alice wheel\n");
    let r = report(&p);
    let c = get(&r, "user.group");
    assert_eq!(c.status, CheckStatus::Fail);
    let fix = c.fix.as_ref().unwrap();
    assert!(fix.requires_root);
    assert_eq!(fix.commands, vec!["sudo gpasswd -a $USER openrazer"]);
}

#[test]
fn user_added_but_session_stale_needs_relogin() {
    let mut p = FakeProbe::healthy();
    p.cmd("id -nG", true, "alice wheel\n");
    let r = report(&p);
    let c = get(&r, "user.group");
    assert_eq!(c.status, CheckStatus::Warn);
    assert!(c.fix.as_ref().unwrap().summary.contains("Log out"));
}

#[test]
fn plugdev_used_when_openrazer_group_missing() {
    let mut p = FakeProbe::healthy();
    p.file("/etc/group", "plugdev:x:46:\n");
    p.cmd("id -nG", true, "alice\n");
    let r = report(&p);
    let c = get(&r, "user.group");
    assert_eq!(c.status, CheckStatus::Fail);
    assert!(c.detail.contains("plugdev"));
}

#[test]
fn dkms_built_only_for_other_kernel_fails() {
    let mut p = FakeProbe::healthy();
    p.cmd(
        "dkms status",
        true,
        "openrazer-driver/3.12.5, 6.6.1-lts, x86_64: installed\n",
    );
    p.set_modules(&[]);
    let r = report(&p);
    let c = get(&r, "driver.dkms");
    assert_eq!(c.status, CheckStatus::Fail);
    assert!(c.detail.contains("6.6.1-lts"));
    assert!(c.fix.as_ref().unwrap().requires_root);
}

#[test]
fn dkms_missing_falls_back_to_module_files() {
    let mut p = FakeProbe::healthy();
    p.programs.remove("dkms");
    p.set_modules(&[]);
    p.file(
        &format!("/lib/modules/{KERNEL}/updates/dkms/razerkbd.ko.zst"),
        "",
    );
    let r = report(&p);
    let c = get(&r, "driver.dkms");
    assert_eq!(c.status, CheckStatus::Pass);
    assert!(c.detail.contains("razerkbd.ko.zst"));
}

#[test]
fn modules_not_loaded_fails_when_devices_present() {
    let mut p = FakeProbe::healthy();
    p.set_modules(&[]);
    let r = report(&p);
    let c = get(&r, "modules.loaded");
    assert_eq!(c.status, CheckStatus::Fail);
    let fix = c.fix.as_ref().unwrap();
    assert!(fix.requires_root);
    assert!(fix.commands.iter().any(|c| c.contains("modprobe")));
    assert!(fix.commands.iter().any(|c| c.contains("udevadm trigger")));
}

#[test]
fn secure_boot_enabled_without_modules_warns() {
    let mut p = FakeProbe::healthy();
    p.set_modules(&[]);
    p.files.insert(
        "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c".into(),
        vec![6, 0, 0, 0, 1],
    );
    assert_eq!(status(&p, "secureboot.state"), CheckStatus::Warn);
    // With modules loaded, Secure Boot is fine.
    p.set_modules(&["razerkbd"]);
    assert_eq!(status(&p, "secureboot.state"), CheckStatus::Pass);
}

#[test]
fn secure_boot_prefers_mokutil_and_skips_on_bios() {
    let mut p = FakeProbe::healthy();
    p.programs.insert("mokutil".into());
    p.set_modules(&[]);
    p.cmd("mokutil --sb-state", true, "SecureBoot enabled\n");
    assert_eq!(status(&p, "secureboot.state"), CheckStatus::Warn);

    let mut bios = FakeProbe::healthy();
    bios.remove_prefix("/sys/firmware");
    assert_eq!(status(&bios, "secureboot.state"), CheckStatus::Skipped);
}

#[test]
fn usb_devices_are_listed_with_pids() {
    let r = report(&FakeProbe::healthy());
    let c = get(&r, "devices.usb");
    assert!(c.detail.contains("1532:026B Razer Huntsman V2 Tenkeyless"));
    assert!(c.detail.contains("1532:00A4"));
    assert!(c.detail.starts_with("2 found"));
}

#[test]
fn root_owned_sysfs_files_fail_permissions_and_cross_check() {
    let mut p = FakeProbe::healthy();
    p.hid("0003:1532:026B.0001", Some("razerkbd"), false, 0);
    p.hid("0003:1532:00A4.0007", Some("razeraccessory"), false, 0);
    p.bus.daemon_devices = Some(vec![]);
    let r = report(&p);
    let perm = get(&r, "sysfs.permissions");
    assert_eq!(perm.status, CheckStatus::Fail);
    assert!(perm.detail.contains("root:root"));
    let fix = perm.fix.as_ref().unwrap();
    assert!(fix.requires_root);
    assert!(fix.commands[0].contains("udevadm trigger --action=add --subsystem-match=hid"));

    let sup = get(&r, "devices.supported");
    assert_eq!(sup.status, CheckStatus::Fail);
    assert!(sup.detail.contains("sysfs.permissions"));
    assert!(!sup.detail.contains("not supported"));
}

#[test]
fn plugdev_owned_sysfs_files_pass_when_openrazer_group_also_exists() {
    // OpenRazer's razer_mount chgrps the files to plugdev even on systems that
    // also have an openrazer group (seen on CachyOS: root:plugdev 440).
    let mut p = FakeProbe::healthy();
    p.file(
        "/etc/group",
        &format!("root:x:0:\nplugdev:x:948:alice\nopenrazer:x:{OPENRAZER_GID}:alice\n"),
    );
    p.hid("0003:1532:026B.0004", Some("razerkbd"), true, 948);
    p.hid("0003:1532:00A4.0007", Some("razeraccessory"), true, 948);
    let r = report(&p);
    let perm = get(&r, "sysfs.permissions");
    assert_eq!(perm.status, CheckStatus::Pass, "{}", perm.detail);
    assert!(perm.detail.contains("root:plugdev"));
}

#[test]
fn unsupported_devices_get_an_honest_message() {
    let mut p = FakeProbe::healthy();
    p.usb("5-3.2", "0528", "Razer BlackShark V2 Pro");
    p.usb("5-4.2", "0e06", "Razer Kiyo X");
    p.hid("0003:1532:0528.000A", Some("hid-generic"), true, 0);
    let r = report(&p);
    let c = get(&r, "devices.supported");
    assert_eq!(c.status, CheckStatus::Warn);
    assert!(
        c.detail.contains(
            "1532:0528 Razer BlackShark V2 Pro (not supported by your OpenRazer version)"
        )
    );
    assert!(c.detail.contains("webcam"));
    assert!(c.detail.contains("Exposed: 1532:026B"));
    assert!(
        c.fix
            .as_ref()
            .unwrap()
            .summary
            .contains("openrazer.github.io")
    );
    // Unbound devices do not affect the permission check.
    assert_eq!(get(&r, "sysfs.permissions").status, CheckStatus::Pass);
}

#[test]
fn hid_razer_binding_warns() {
    let mut p = FakeProbe::healthy();
    p.hid("0003:1532:010D.0002", Some("razer"), true, 0);
    let r = report(&p);
    let c = get(&r, "driver.hid_razer");
    assert_eq!(c.status, CheckStatus::Warn);
    assert!(c.detail.contains("0003:1532:010D.0002"));
    assert!(c.fix.as_ref().unwrap().requires_root);
}

#[test]
fn openrgb_running_warns() {
    let mut p = FakeProbe::healthy();
    p.process(777, "openrgb", &["/usr/bin/openrgb", "--server"]);
    let r = report(&p);
    let c = get(&r, "conflict.openrgb");
    assert_eq!(c.status, CheckStatus::Warn);
    assert!(c.fix.as_ref().unwrap().commands.is_empty());
}

#[test]
fn other_clients_are_info_only() {
    let mut p = FakeProbe::healthy();
    p.process(
        800,
        "python3",
        &["/usr/bin/python3", "/usr/bin/polychromatic-tray-applet"],
    );
    p.process(801, "razergenie", &["/usr/bin/razergenie"]);
    let r = report(&p);
    let c = get(&r, "conflict.clients");
    assert_eq!(c.status, CheckStatus::Pass);
    assert!(c.detail.contains("Polychromatic"));
    assert!(c.detail.contains("RazerGenie"));
}

#[test]
fn missing_tray_host_warns() {
    let mut p = FakeProbe::healthy();
    p.bus.status_notifier_watcher = false;
    p.env.clear();
    p.env.insert("WAYLAND_DISPLAY".into(), "wayland-1".into());
    let r = report(&p);
    let c = get(&r, "session.tray");
    assert_eq!(c.status, CheckStatus::Warn);
    assert!(c.detail.starts_with("wayland session"));
}

#[test]
fn fix_commands_needing_root_are_flagged() {
    // Every hint that contains sudo must say so, and vice versa.
    let mut p = FakeProbe::default();
    p.usb("1-1", "026b", "Kbd");
    p.hid("0003:1532:026B.0001", Some("razerkbd"), false, 0);
    for distro in [
        "ID=arch",
        "ID=debian",
        "ID=fedora",
        "ID=opensuse-leap",
        "ID=gentoo",
    ] {
        p.file("/etc/os-release", &format!("PRETTY_NAME=x\n{distro}\n"));
        for c in report(&p).checks {
            if let Some(f) = c.fix {
                let has_sudo = f.commands.iter().any(|x| x.contains("sudo"));
                assert_eq!(has_sudo, f.requires_root, "{distro} {}: {:?}", c.id, f);
            }
        }
    }
}

// ---------- input-remapper ----------

const REMAP_IDS: [&str; 5] = [
    "remap.installed",
    "remap.daemon",
    "remap.dbus",
    "remap.gestures",
    "remap.security",
];

#[test]
fn remap_checks_are_skipped_without_input_remapper() {
    let mut p = FakeProbe::healthy();
    p.without_input_remapper();
    let r = report(&p);
    for id in REMAP_IDS {
        assert_eq!(get(&r, id).status, CheckStatus::Skipped, "{id}");
    }
    let fix = get(&r, "remap.installed").fix.clone().unwrap();
    assert_eq!(
        fix.commands,
        [
            "paru -S input-remapper",
            crate::hints::ENABLE_INPUT_REMAPPER
        ]
    );
    assert!(fix.summary.contains("packaging/input-remapper"));
    assert!(fix.requires_root);
    // Other distros get their package manager.
    p.file("/etc/os-release", "ID=fedora\n");
    let fix = get(&report(&p), "remap.installed").fix.clone().unwrap();
    assert!(fix.commands[0].starts_with("sudo dnf install input-remapper"));
    assert!(fix.requires_root);
    // An empty system too.
    let r = report(&FakeProbe::default());
    for id in REMAP_IDS {
        assert_eq!(get(&r, id).status, CheckStatus::Skipped, "{id}");
    }
}

#[test]
fn remap_installed_reports_version() {
    let r = report(&FakeProbe::healthy());
    assert!(get(&r, "remap.installed").detail.contains("2.2.1"));
    // Binary only (no readable package): still installed.
    let mut p = FakeProbe::healthy();
    p.remove_prefix("/usr/lib/python3.14");
    let c = get(&report(&p), "remap.installed").clone();
    assert_eq!(c.status, CheckStatus::Pass);
    assert!(c.detail.contains("version unknown"));
    assert_eq!(status(&p, "remap.gestures"), CheckStatus::Warn);
}

#[test]
fn remap_service_inactive_warns_with_enable() {
    let mut p = FakeProbe::healthy();
    p.cmd("systemctl is-active input-remapper", false, "inactive\n")
        .cmd("systemctl is-enabled input-remapper", false, "disabled\n");
    let c = get(&report(&p), "remap.daemon").clone();
    assert_eq!(c.status, CheckStatus::Warn);
    let fix = c.fix.unwrap();
    assert_eq!(fix.commands, ["sudo systemctl enable --now input-remapper"]);
    assert!(fix.requires_root);
    p.cmd("systemctl is-enabled input-remapper", true, "enabled\n");
    let fix = get(&report(&p), "remap.daemon").fix.clone().unwrap();
    assert!(fix.commands[0].contains("systemctl start input-remapper"));
}

#[test]
fn remap_bus_states() {
    let mut p = FakeProbe::healthy();
    p.bus.remap_hello = Some(false);
    assert_eq!(status(&p, "remap.dbus"), CheckStatus::Fail);
    p.bus.remap_has_owner = false;
    p.bus.remap_hello = None;
    assert_eq!(status(&p, "remap.dbus"), CheckStatus::Warn);
    p.bus.system_unreachable = Some("no bus".into());
    assert_eq!(status(&p, "remap.dbus"), CheckStatus::Skipped);
}

#[test]
fn remap_gestures_need_the_patched_build() {
    let mut p = FakeProbe::healthy();
    p.files.remove(&PathBuf::from(format!(
        "{IR_PKG}/injection/macros/tasks/gesture.py"
    )));
    let c = get(&report(&p), "remap.gestures").clone();
    assert_eq!(c.status, CheckStatus::Warn);
    assert!(c.fix.unwrap().commands.is_empty());
}

#[test]
fn remap_security_warns_until_hardened() {
    let mut p = FakeProbe::healthy();
    p.files.remove(&PathBuf::from(crate::remap_checks::DROP_IN));
    let c = get(&report(&p), "remap.security").clone();
    assert_eq!(c.status, CheckStatus::Warn);
    assert!(c.detail.contains("any local user"));
    assert!(c.detail.contains("inputremapper.Control.conf"));
    let fix = c.fix.unwrap();
    assert!(fix.requires_root);
    assert!(fix.commands[0].contains("sudo tee /etc/dbus-1/system.d/"));
    assert!(fix.commands[0].contains("policy user=\"alice\""));
    assert!(fix.commands[0].contains("deny send_destination=\"inputremapper.Control\""));
    assert_eq!(fix.commands[1], "sudo systemctl reload dbus");
}

#[test]
fn hardening_policy_has_one_source() {
    use crate::remap_checks::{
        BUS_NAME, HARDENING_POLICY_TEMPLATE, POLICY_USER_PLACEHOLDER, hardening_policy,
    };
    assert_eq!(HARDENING_POLICY_TEMPLATE.matches(BUS_NAME).count(), 3);
    assert_eq!(
        HARDENING_POLICY_TEMPLATE
            .matches(POLICY_USER_PLACEHOLDER)
            .count(),
        1
    );
    let p = hardening_policy("alice");
    assert!(p.starts_with("<busconfig><policy context=\"default\"><deny"));
    assert!(p.contains("<policy user=\"root\">"));
    assert!(
        p.contains("<policy user=\"alice\"><allow send_destination=\"inputremapper.Control\"/>")
    );
    assert!(!p.contains('\n'), "printed inside a one-line printf");
}
