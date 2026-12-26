// SPDX-License-Identifier: GPL-3.0-or-later
//! Sysfs enumeration, input-remapper grouping and per-node hashes on a fake
//! sysfs root.
//!
//! The hashes are golden values computed from the captured bitmaps with an
//! independent Python reimplementation of python-evdev's capabilities dict
//! (`md5(str(caps) + name)`). [U] They still need confirming against the
//! real input-remapper daemon log on hardware.

mod support;

use support::sysfs::*;
use tuxrazer_core::remap::InputKind;
use tuxrazer_core::{ConnectionKind, DeviceKind};
use tuxrazer_remap::devices::{match_device, remap_inputs};
use tuxrazer_remap::sysfs::{NodeType, Sysfs, groups};

#[test]
fn nodes_and_hashes() {
    let fake = FakeSys::desk();
    let nodes = Sysfs::new(fake.root()).read_nodes();
    let events: Vec<&str> = nodes.iter().map(|n| n.event.as_str()).collect();
    // Sorted by /dev/input path, as input-remapper discovers them.
    assert_eq!(
        events,
        [
            "event0", "event11", "event17", "event2", "event21", "event5", "event6", "event7"
        ]
    );
    let get = |e: &str| nodes.iter().find(|n| n.event == e).unwrap();
    let golden = [
        (
            "event2",
            "cbb4f6ae5dc1d4fe0b0ddcdeba4af92d",
            NodeType::Mouse,
        ),
        (
            "event21",
            "1bf455d433c1ed61829a0a93fda14fbc",
            NodeType::Mouse,
        ),
        (
            "event6",
            "6c20fc3779c40c8061a7ee17f4416144",
            NodeType::Keyboard,
        ),
        (
            "event7",
            "e69de12eb433872ddba50ee805f003e8",
            NodeType::Keyboard,
        ),
        (
            "event17",
            "653e0223687d427e268fc715b695ee61",
            NodeType::Keyboard,
        ),
        (
            "event5",
            "910f9141d5ec0692e851153cbc43d31d",
            NodeType::Mouse,
        ),
        (
            "event11",
            "0137de46f2c93e45756de16fa139e863",
            NodeType::Unknown,
        ),
    ];
    for (e, hash, ty) in golden {
        assert_eq!(get(e).device_hash(), hash, "{e}");
        assert_eq!(get(e).classify(), ty, "{e}");
    }
    let e2 = get("event2");
    assert_eq!(
        e2.caps_repr(),
        "{0: [0, 1, 2, 4], 1: [148, 272, 273, 274, 275, 276], 2: [0, 1, 6, 8, 11, 12], 4: [4]}"
    );
    assert_eq!(e2.unique_key(), "3_5426_164__usb-0000:06:00.1-2");
    // EV_REP (20) is listed as a type but has no codes, so it is dropped.
    assert!(get("event21").codes(0).contains(&20));
    assert!(!get("event21").caps.contains_key(&20));
}

#[test]
fn grouping_like_input_remapper() {
    let fake = FakeSys::desk();
    let g = groups(&Sysfs::new(fake.root()).read_nodes());
    let keys: Vec<&str> = g.iter().map(|g| g.key.as_str()).collect();
    // Power Button skipped; Huntsman first (event11 sorts before event2).
    assert_eq!(keys, [KBD, DOCK]);
    let dock: Vec<&str> = g[1].nodes.iter().map(|n| n.event.as_str()).collect();
    assert_eq!(dock, ["event2", "event21", "event6"]);
}

#[test]
fn identical_devices_get_numbered_keys() {
    let mut fake = FakeSys::new();
    fake.add_usb("1-2", ("1532", "00a4"), &dock_nodes("2"), Some("SER-A"));
    // Second dock on another port; its nodes renamed so paths differ.
    let mut second = dock_nodes("3");
    for (n, _) in second.iter_mut() {
        n.event = match n.event {
            "event2" => "event3",
            "event21" => "event30",
            _ => "event31",
        };
        n.input = match n.input {
            "input16" => "input40",
            "input28" => "input41",
            _ => "input42",
        };
    }
    fake.add_usb("1-3", ("1532", "00a4"), &second, Some("SER-B"));
    let sysfs = Sysfs::new(fake.root());
    let g = groups(&sysfs.read_nodes());
    let keys: Vec<&str> = g.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(keys, [DOCK.to_string(), format!("{DOCK} 2")]);
    assert!(g.iter().all(|g| g.name == DOCK));

    // Two docks with the same VID:PID: the serial decides.
    let mut devs = devices();
    devs[0].id = "SER-B".into();
    devs[1].parent_id = Some("SER-B".into());
    let cobra = devs[1].clone();
    let n = match_device(&sysfs, &cobra, &devs).unwrap().unwrap();
    assert_eq!(n.group.key, format!("{DOCK} 2"));
    assert_eq!(n.nodes[0].event, "event3");
    devs[0].id = "SER-X".into();
    devs[1].parent_id = Some("SER-X".into());
    let cobra = devs[1].clone();
    assert!(match_device(&sysfs, &cobra, &devs).unwrap().is_none());
}

#[test]
fn docked_cobra_uses_the_dock_nodes() {
    let fake = FakeSys::desk();
    let sysfs = Sysfs::new(fake.root());
    let devs = devices();
    let n = match_device(&sysfs, find(&devs, COBRA_ID), &devs)
        .unwrap()
        .unwrap();
    assert_eq!(n.group.key, DOCK);
    let codes: Vec<&str> = n.inputs.iter().map(|i| i.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "BTN_LEFT",
            "BTN_RIGHT",
            "BTN_MIDDLE",
            "BTN_SIDE",
            "BTN_EXTRA"
        ]
    );
    assert!(n.inputs.iter().all(|i| i.kind == InputKind::MouseButton));
    let gesture: Vec<bool> = n.inputs.iter().map(|i| i.gesture_capable).collect();
    assert_eq!(gesture, [false, false, true, true, true]);
    assert_eq!(n.input("BTN_SIDE").unwrap().label, "Side button (back)");
    // BTN_SIDE is on two nodes: event2 and event21.
    let with: Vec<&str> = n.nodes_with(0x113).map(|n| n.event.as_str()).collect();
    assert_eq!(with, ["event2", "event21"]);

    // A docked device without its dock cannot be matched.
    let mut orphan = find(&devs, COBRA_ID).clone();
    orphan.parent_id = None;
    assert!(match_device(&sysfs, &orphan, &devs).is_err());
    // Not docked: its own (unknown) VID:PID finds nothing.
    orphan.connection = ConnectionKind::Wired;
    assert!(match_device(&sysfs, &orphan, &devs).unwrap().is_none());
}

#[test]
fn keyboard_exposes_standard_keys_only() {
    let fake = FakeSys::desk();
    let sysfs = Sysfs::new(fake.root());
    let devs = devices();
    let n = match_device(&sysfs, find(&devs, HUNTSMAN_ID), &devs)
        .unwrap()
        .unwrap();
    assert_eq!(n.group.key, KBD);
    assert_eq!(n.nodes.len(), 4);
    assert!(n.inputs.iter().all(|i| i.kind == InputKind::Key));
    assert!(n.inputs.iter().all(|i| !i.gesture_capable));
    let has = |c: &str| n.inputs.iter().any(|i| i.code == c);
    for k in [
        "KEY_ESC",
        "KEY_A",
        "KEY_CAPSLOCK",
        "KEY_102ND",
        "KEY_RIGHTALT",
        "KEY_DELETE",
    ] {
        assert!(has(k), "{k}");
    }
    for k in ["BTN_LEFT", "KEY_F13", "KEY_MACRO1", "KEY_POWER"] {
        assert!(!has(k), "{k}");
    }
    assert_eq!(n.inputs.len(), 112);
}

#[test]
fn mock_devices_and_missing_sysfs() {
    let empty = tempfile::tempdir().unwrap();
    let devs = devices();
    let sysfs = Sysfs::new(empty.path());
    assert!(sysfs.read_nodes().is_empty());
    assert!(
        match_device(&sysfs, find(&devs, HUNTSMAN_ID), &devs)
            .unwrap()
            .is_none()
    );
    let mut no_ids = find(&devs, HUNTSMAN_ID).clone();
    no_ids.vid_pid = None;
    let fake = FakeSys::desk();
    assert!(
        match_device(&Sysfs::new(fake.root()), &no_ids, &devs)
            .unwrap()
            .is_none()
    );
    assert!(remap_inputs(DeviceKind::Mouse, &[]).is_empty());
}
