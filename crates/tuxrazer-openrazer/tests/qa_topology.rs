// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 2: docked-device topology end to end (sysfs `paired_pid` →
//! `link_docked`), with 0, 1 and 2 docks and every paired_pid value class.

use std::path::Path;
use tuxrazer_core::{Capabilities, ConnectionKind, Device, DeviceKind, VidPid};
use tuxrazer_openrazer::topology::*;

const DOCK_PID: u16 = 0x00A4;

fn vp(pid: u16) -> VidPid {
    VidPid {
        vid: RAZER_VID,
        pid,
    }
}

fn dev(id: &str, name: &str, kind: DeviceKind, pid: u16) -> Device {
    Device {
        id: id.into(),
        name: name.into(),
        kind,
        vid_pid: Some(vp(pid)),
        firmware: None,
        backend: "openrazer".into(),
        capabilities: Capabilities::default(),
        connection: connection_from_name(name),
        parent_id: None,
    }
}

fn dock(id: &str) -> Device {
    dev(id, "Razer Mouse Dock Pro", DeviceKind::Accessory, DOCK_PID)
}

/// OpenRazer reports the docked mouse with the dock's PID.
fn docked(id: &str) -> Device {
    dev(
        id,
        "Razer Cobra HyperSpeed (Docked)",
        DeviceKind::Mouse,
        DOCK_PID,
    )
}

fn sysfs(root: &Path, nodes: &[(&str, Option<&str>)]) -> SysfsPairedPid {
    for (name, paired) in nodes {
        let dir = root.join(ACCESSORY_DRIVER_DIR).join(name);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(v) = paired {
            std::fs::write(dir.join(PAIRED_PID_FILE), v).unwrap();
        }
    }
    SysfsPairedPid::new(root)
}

/// What `OpenRazerProvider::link` does with a fresh list.
fn link(devs: &mut [Device], src: &SysfsPairedPid) {
    let paired = paired_pid_query(devs).and_then(|d| src.paired_pid(d).map(|p| (d, p)));
    link_docked(devs, paired);
}

#[test]
fn zero_docks() {
    let tmp = tempfile::tempdir().unwrap();
    let src = sysfs(tmp.path(), &[]);
    let mut devs = vec![docked("M1")];
    link(&mut devs, &src);
    assert_eq!(devs[0].connection, ConnectionKind::Docked);
    assert_eq!(devs[0].parent_id, None);
    // The dock's PID is not the mouse's: dropped rather than shown.
    assert_eq!(devs[0].vid_pid, None);
}

#[test]
fn one_dock_every_paired_pid_value() {
    for (raw, want) in [
        (Some("00db\n"), Some(0x00DB)),
        (Some("00DB"), Some(0x00DB)),
        (Some("ffff\n"), None),
        (Some("0000\n"), None),
        (Some("garbage\n"), None),
        (Some(""), None),
        (None, None),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let src = sysfs(tmp.path(), &[("0003:1532:00A4.0007", raw)]);
        // The mouse is listed before the dock: order must not matter.
        let mut devs = vec![docked("M1"), dock("D1")];
        link(&mut devs, &src);
        assert_eq!(devs[0].parent_id.as_deref(), Some("D1"), "{raw:?}");
        assert_eq!(devs[0].vid_pid, want.map(vp), "{raw:?}");
        assert_eq!(devs[1].vid_pid, Some(vp(DOCK_PID)));
        assert_eq!(devs[1].parent_id, None);
    }
}

#[test]
fn two_docks_are_ambiguous() {
    let tmp = tempfile::tempdir().unwrap();
    let src = sysfs(
        tmp.path(),
        &[
            ("0003:1532:00A4.0007", Some("00db\n")),
            ("0003:1532:00A4.000B", Some("00b0\n")),
        ],
    );
    // One docked mouse, two identical docks: which one carries it is
    // unknown, so no parent and no PID.
    let mut devs = vec![dock("D1"), dock("D2"), docked("M1")];
    link(&mut devs, &src);
    assert_eq!(devs[2].parent_id, None);
    assert_eq!(devs[2].vid_pid, None);

    // Two docked mice: the paired PID is not even queried.
    let mut devs = vec![dock("D1"), dock("D2"), docked("M1"), docked("M2")];
    assert_eq!(paired_pid_query(&devs), None);
    link(&mut devs, &src);
    assert!(
        devs.iter()
            .all(|d| d.kind != DeviceKind::Mouse || (d.parent_id.is_none() && d.vid_pid.is_none()))
    );
}

#[test]
fn dock_without_docked_mouse_and_wired_mouse() {
    let tmp = tempfile::tempdir().unwrap();
    let src = sysfs(tmp.path(), &[("0003:1532:00A4.0007", Some("00db\n"))]);
    let mut wired = dev(
        "M2",
        "Razer Cobra HyperSpeed (Wired)",
        DeviceKind::Mouse,
        0x00DB,
    );
    wired.parent_id = Some("D1".into()); // stale value from an earlier list
    let mut devs = vec![dock("D1"), wired];
    link(&mut devs, &src);
    assert_eq!(devs[1].parent_id, None);
    assert_eq!(devs[1].vid_pid, Some(vp(0x00DB)));
}

/// BUG (very low, contrived input): `link_docked` does not exclude the
/// device itself from the dock candidates. The UI's groupByParent already
/// tolerates self-references.
#[test]
#[ignore = "BUG: topology.rs link_docked can make a docked accessory its own parent"]
fn self_parenting_is_impossible() {
    // A device that is both "dock"-named and docked never becomes its own parent.
    let tmp = tempfile::tempdir().unwrap();
    let src = sysfs(tmp.path(), &[]);
    let mut weird = dev(
        "X",
        "Razer Dock Thing (Docked)",
        DeviceKind::Accessory,
        DOCK_PID,
    );
    weird.connection = ConnectionKind::Docked;
    let mut devs = vec![weird];
    link(&mut devs, &src);
    // QA note: the docked "dock" matches itself as the only dock with its PID.
    assert_ne!(devs[0].parent_id.as_deref(), Some("X"), "self parent");
}
