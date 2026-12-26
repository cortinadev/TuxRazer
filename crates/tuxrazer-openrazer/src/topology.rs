// SPDX-License-Identifier: GPL-3.0-or-later
//! How devices reach the host: connection kind from the OpenRazer name, the
//! dock a docked device sits on, and the docked device's real PID read from
//! the dock driver's read-only `paired_pid` sysfs attribute.
//!
//! Everything here is pure except [`SysfsPairedPid`], which only reads files.

use std::io::Read;
use std::path::{Path, PathBuf};
use tuxrazer_core::{ConnectionKind, Device, DeviceKind, VidPid};

pub const RAZER_VID: u16 = 0x1532;
/// Driver directory holding the dock's HID nodes, relative to the sysfs root.
pub const ACCESSORY_DRIVER_DIR: &str = "bus/hid/drivers/razeraccessory";
pub const PAIRED_PID_FILE: &str = "paired_pid";

/// Connection kind from the OpenRazer device name suffix, e.g.
/// "Razer Cobra HyperSpeed (Docked)". Unknown when the name says nothing.
pub fn connection_from_name(name: &str) -> ConnectionKind {
    let name = name.trim();
    if let Some(stripped) = name.strip_suffix(')')
        && let Some(open) = stripped.rfind('(')
    {
        let tag = stripped[open + 1..].trim().to_ascii_lowercase();
        return match tag.as_str() {
            "docked" => ConnectionKind::Docked,
            "wired" => ConnectionKind::Wired,
            "wireless" | "receiver" | "dongle" => ConnectionKind::Wireless,
            "bluetooth" | "bt" => ConnectionKind::Bluetooth,
            _ => ConnectionKind::Unknown,
        };
    }
    match name.rsplit(char::is_whitespace).next() {
        Some(w) if w.eq_ignore_ascii_case("bt") && w != name => ConnectionKind::Bluetooth,
        _ => ConnectionKind::Unknown,
    }
}

fn is_dock(d: &Device) -> bool {
    d.kind == DeviceKind::Accessory && d.name.to_ascii_lowercase().contains("dock")
}

/// The dock whose `paired_pid` should be read: the reported VID/PID of the
/// only docked device, if exactly one docked device reports one. `devices`
/// carry the VID/PID the daemon reported.
pub fn paired_pid_query(devices: &[Device]) -> Option<VidPid> {
    let mut docked = devices
        .iter()
        .filter(|d| d.connection == ConnectionKind::Docked);
    let only = docked.next()?;
    if docked.next().is_some() {
        return None;
    }
    only.vid_pid.filter(|vp| vp.vid == RAZER_VID)
}

/// Links docked devices to their dock and fixes their VID/PID.
///
/// `devices` must carry the VID/PID the daemon reported. For a docked device
/// that is the dock's, which would be misleading, so it is replaced by
/// `paired` (the dock's VID/PID and the PID read from its `paired_pid`) when
/// that matches, and cleared otherwise. `parent_id` is the only dock
/// (Accessory named "...Dock...") reporting the same VID/PID, else `None`;
/// a device is never its own parent.
pub fn link_docked(devices: &mut [Device], paired: Option<(VidPid, u16)>) {
    let docks: Vec<(String, Option<VidPid>)> = devices
        .iter()
        .filter(|d| is_dock(d))
        .map(|d| (d.id.clone(), d.vid_pid))
        .collect();
    let query = paired_pid_query(devices);
    for d in devices.iter_mut() {
        if d.connection != ConnectionKind::Docked {
            d.parent_id = None;
            continue;
        }
        let reported = d.vid_pid;
        let mut parents = docks
            .iter()
            .filter(|(id, vp)| *id != d.id && reported.is_some() && *vp == reported);
        d.parent_id = match (parents.next(), parents.next()) {
            (Some((id, _)), None) => Some(id.clone()),
            _ => None,
        };
        d.vid_pid = match paired {
            Some((dock, pid)) if reported == Some(dock) && query == Some(dock) => Some(VidPid {
                vid: RAZER_VID,
                pid,
            }),
            _ => None,
        };
    }
}

/// Parses a `paired_pid` value such as "00db". `ffff` (empty slot), zero and
/// anything that is not 1-4 hex digits are unknown.
pub fn parse_paired_pid(raw: &str) -> Option<u16> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 4 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match u16::from_str_radix(s, 16).ok()? {
        0 | 0xffff => None,
        pid => Some(pid),
    }
}

/// Source of a dock's paired PID. Implementations must not write anything.
pub trait PairedPidSource: Send + Sync {
    fn paired_pid(&self, dock: VidPid) -> Option<u16>;
}

/// Reads `<root>/bus/hid/drivers/razeraccessory/0003:VVVV:PPPP.*/paired_pid`
/// read-only. Requires exactly one matching node with that file; any error
/// yields `None`.
#[derive(Debug, Clone)]
pub struct SysfsPairedPid {
    root: PathBuf,
}

impl SysfsPairedPid {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl Default for SysfsPairedPid {
    fn default() -> Self {
        Self::new("/sys")
    }
}

impl PairedPidSource for SysfsPairedPid {
    fn paired_pid(&self, dock: VidPid) -> Option<u16> {
        let prefix = format!("0003:{:04X}:{:04X}.", dock.vid, dock.pid);
        let dir = std::fs::read_dir(self.root.join(ACCESSORY_DRIVER_DIR)).ok()?;
        let mut files = dir.filter_map(Result::ok).filter_map(|e| {
            let name = e.file_name();
            let name = name.to_str()?;
            if !name.to_ascii_uppercase().starts_with(&prefix) {
                return None;
            }
            let f = e.path().join(PAIRED_PID_FILE);
            f.is_file().then_some(f)
        });
        let file = files.next()?;
        if files.next().is_some() {
            return None;
        }
        let mut buf = String::new();
        std::fs::File::open(file)
            .ok()?
            .take(64)
            .read_to_string(&mut buf)
            .ok()?;
        parse_paired_pid(&buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxrazer_core::Capabilities;

    const DOCK_VP: VidPid = VidPid {
        vid: RAZER_VID,
        pid: 0x00A4,
    };

    fn dev(id: &str, name: &str, kind: DeviceKind, pid: u16) -> Device {
        Device {
            id: id.into(),
            name: name.into(),
            kind,
            vid_pid: Some(VidPid {
                vid: RAZER_VID,
                pid,
            }),
            firmware: None,
            backend: "openrazer".into(),
            capabilities: Capabilities::default(),
            connection: connection_from_name(name),
            parent_id: None,
        }
    }

    fn dock(id: &str) -> Device {
        dev(id, "Razer Mouse Dock Pro", DeviceKind::Accessory, 0x00A4)
    }

    fn docked_mouse() -> Device {
        dev(
            "MOUSE1",
            "Razer Cobra HyperSpeed (Docked)",
            DeviceKind::Mouse,
            0x00A4,
        )
    }

    fn keyboard() -> Device {
        dev(
            "KBD1",
            "Razer Huntsman V2 Tenkeyless",
            DeviceKind::Keyboard,
            0x026B,
        )
    }

    #[test]
    fn name_to_connection() {
        use ConnectionKind::*;
        let cases = [
            ("Razer Cobra HyperSpeed (Docked)", Docked),
            ("Razer Cobra HyperSpeed (Wired)", Wired),
            ("Razer Basilisk V3 Pro (Wireless)", Wireless),
            ("Razer Viper Ultimate (Receiver)", Wireless),
            ("Razer Something (Dongle)", Wireless),
            ("Razer Basilisk X HyperSpeed (Bluetooth)", Bluetooth),
            ("Razer Orochi V2 (BT)", Bluetooth),
            ("Razer Orochi V2 BT", Bluetooth),
            ("razer naga pro (wired)  ", Wired),
            ("Razer Naga Pro ( WIRELESS )", Wireless),
            ("Razer Huntsman V2 Tenkeyless", Unknown),
            ("Razer Mouse Dock Pro", Unknown),
            ("Razer Blade 15 (2021)", Unknown),
            ("Razer BTX", Unknown),
            ("BT", Unknown),
            ("", Unknown),
            ("(", Unknown),
            (")", Unknown),
        ];
        for (name, want) in cases {
            assert_eq!(connection_from_name(name), want, "{name:?}");
        }
    }

    #[test]
    fn parent_with_one_dock_and_paired_pid() {
        let mut devs = vec![keyboard(), dock("DOCK1"), docked_mouse()];
        link_docked(&mut devs, Some((DOCK_VP, 0x00DB)));
        assert_eq!(devs[2].parent_id.as_deref(), Some("DOCK1"));
        assert_eq!(
            devs[2].vid_pid,
            Some(VidPid {
                vid: RAZER_VID,
                pid: 0x00DB
            })
        );
        // Others untouched.
        assert_eq!(devs[0].parent_id, None);
        assert_eq!(devs[0].vid_pid.unwrap().pid, 0x026B);
        assert_eq!(devs[1].parent_id, None);
        assert_eq!(devs[1].vid_pid, Some(DOCK_VP));
    }

    #[test]
    fn unknown_paired_pid_clears_the_misleading_dock_pid() {
        let mut devs = vec![dock("DOCK1"), docked_mouse()];
        link_docked(&mut devs, None);
        assert_eq!(devs[1].parent_id.as_deref(), Some("DOCK1"));
        assert_eq!(devs[1].vid_pid, None);
        // A paired PID for another dock is ignored.
        let mut devs = vec![dock("DOCK1"), docked_mouse()];
        let other = VidPid {
            vid: RAZER_VID,
            pid: 0x0099,
        };
        link_docked(&mut devs, Some((other, 0x00DB)));
        assert_eq!(devs[1].vid_pid, None);
    }

    #[test]
    fn no_dock_means_no_parent() {
        let mut devs = vec![keyboard(), docked_mouse()];
        link_docked(&mut devs, None);
        assert_eq!(devs[1].parent_id, None);
        // A dock with another PID does not match.
        let mut other = dock("DOCK2");
        other.vid_pid = Some(VidPid {
            vid: RAZER_VID,
            pid: 0x0099,
        });
        let mut devs = vec![other, docked_mouse()];
        link_docked(&mut devs, None);
        assert_eq!(devs[1].parent_id, None);
        // An accessory not named "Dock" is not a dock.
        let mut stand = dock("STAND");
        stand.name = "Razer Base Station V2 Chroma".into();
        let mut devs = vec![stand, docked_mouse()];
        link_docked(&mut devs, None);
        assert_eq!(devs[1].parent_id, None);
    }

    #[test]
    fn two_docks_are_ambiguous() {
        let mut devs = vec![dock("DOCK1"), dock("DOCK2"), docked_mouse()];
        link_docked(&mut devs, Some((DOCK_VP, 0x00DB)));
        assert_eq!(devs[2].parent_id, None);
        // The node match is done by the sysfs reader; one docked child is
        // enough here, so the PID is still taken.
        assert_eq!(devs[2].vid_pid.unwrap().pid, 0x00DB);
    }

    #[test]
    fn two_docked_children_get_no_pid() {
        let mut second = docked_mouse();
        second.id = "MOUSE2".into();
        let mut devs = vec![dock("DOCK1"), docked_mouse(), second];
        assert_eq!(paired_pid_query(&devs), None);
        link_docked(&mut devs, Some((DOCK_VP, 0x00DB)));
        for d in &devs[1..] {
            assert_eq!(d.parent_id.as_deref(), Some("DOCK1"));
            assert_eq!(d.vid_pid, None);
        }
    }

    #[test]
    fn query_needs_exactly_one_docked_device() {
        assert_eq!(paired_pid_query(&[keyboard(), dock("D")]), None);
        assert_eq!(
            paired_pid_query(&[dock("D"), docked_mouse()]),
            Some(DOCK_VP)
        );
        let mut no_vp = docked_mouse();
        no_vp.vid_pid = None;
        assert_eq!(paired_pid_query(&[no_vp]), None);
    }

    #[test]
    fn link_is_idempotent_on_reported_values() {
        let mut devs = vec![dock("DOCK1"), docked_mouse()];
        devs[1].parent_id = Some("STALE".into());
        devs[0].parent_id = Some("STALE".into());
        link_docked(&mut devs, Some((DOCK_VP, 0x00DB)));
        assert_eq!(devs[0].parent_id, None);
        assert_eq!(devs[1].parent_id.as_deref(), Some("DOCK1"));
    }

    #[test]
    fn paired_pid_parsing() {
        assert_eq!(parse_paired_pid("00db\n"), Some(0x00DB));
        assert_eq!(parse_paired_pid("00DB"), Some(0x00DB));
        assert_eq!(parse_paired_pid(" db "), Some(0x00DB));
        assert_eq!(parse_paired_pid("ffff\n"), None);
        assert_eq!(parse_paired_pid("FFFF"), None);
        assert_eq!(parse_paired_pid("0000"), None);
        assert_eq!(parse_paired_pid(""), None);
        assert_eq!(parse_paired_pid("garbage"), None);
        assert_eq!(parse_paired_pid("0x00db"), None);
        assert_eq!(parse_paired_pid("100db"), None);
        assert_eq!(parse_paired_pid("-1"), None);
        assert_eq!(parse_paired_pid("1:1:00db 2:0:ffff"), None);
    }

    fn node(root: &Path, name: &str, paired: Option<&str>) {
        let dir = root.join(ACCESSORY_DRIVER_DIR).join(name);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(v) = paired {
            std::fs::write(dir.join(PAIRED_PID_FILE), v).unwrap();
        }
    }

    #[test]
    fn sysfs_reader() {
        let tmp = tempfile::tempdir().unwrap();
        let src = SysfsPairedPid::new(tmp.path());
        // Missing driver dir.
        assert_eq!(src.paired_pid(DOCK_VP), None);
        // Only the interface-0 node has the attribute; others are ignored.
        node(tmp.path(), "0003:1532:00A4.0007", Some("00db\n"));
        node(tmp.path(), "0003:1532:00A4.0008", None);
        node(tmp.path(), "0003:1532:026B.0001", Some("0001\n"));
        std::fs::write(
            tmp.path().join(ACCESSORY_DRIVER_DIR).join("paired_slots"),
            "x",
        )
        .unwrap();
        assert_eq!(src.paired_pid(DOCK_VP), Some(0x00DB));
        // Another dock's PID does not match.
        let other = VidPid {
            vid: RAZER_VID,
            pid: 0x00A5,
        };
        assert_eq!(src.paired_pid(other), None);
        // Two docks with the attribute: ambiguous.
        node(tmp.path(), "0003:1532:00A4.0009", Some("00db\n"));
        assert_eq!(src.paired_pid(DOCK_VP), None);
    }

    #[test]
    fn sysfs_reader_unknown_values() {
        for v in ["ffff\n", "garbage", ""] {
            let tmp = tempfile::tempdir().unwrap();
            node(tmp.path(), "0003:1532:00A4.0007", Some(v));
            assert_eq!(SysfsPairedPid::new(tmp.path()).paired_pid(DOCK_VP), None);
        }
        let tmp = tempfile::tempdir().unwrap();
        node(tmp.path(), "0003:1532:00A4.0007", Some(&"0".repeat(10_000)));
        assert_eq!(SysfsPairedPid::new(tmp.path()).paired_pid(DOCK_VP), None);
    }
}
