// SPDX-License-Identifier: GPL-3.0-or-later
//! A fake sysfs tree with the capability bitmaps captured (read-only, no
//! serials) from a real Mouse Dock Pro + Cobra HyperSpeed and a Huntsman
//! V2 Tenkeyless.
#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use tuxrazer_core::{Capabilities, ConnectionKind, Device, DeviceKind, VidPid};

pub const DOCK_ID: &str = "XXDOCK0000001";
pub const COBRA_ID: &str = "XXCOBRA000001";
pub const HUNTSMAN_ID: &str = "XXKBD00000001";

pub struct Node {
    pub event: &'static str,
    pub input: &'static str,
    pub name: &'static str,
    pub phys: &'static str,
    pub id: (&'static str, &'static str, &'static str),
    /// (file, bitmap) pairs; missing files read as "0".
    pub caps: &'static [(&'static str, &'static str)],
}

pub const DOCK: &str = "Razer Razer Mouse Dock Pro";
pub const KBD: &str = "Razer Razer Huntsman V2 Tenkeyless";

pub fn dock_nodes(port: &'static str) -> Vec<(Node, &'static str)> {
    let phys = |i: &'static str| -> &'static str {
        Box::leak(format!("usb-0000:06:00.1-{port}/input{i}").into_boxed_str())
    };
    vec![
        (
            Node {
                event: "event2",
                input: "input16",
                name: DOCK,
                phys: phys("0"),
                id: ("0003", "1532", "00a4"),
                caps: &[
                    ("ev", "17"),
                    ("key", "1f0000 0 100000 0 0"),
                    ("rel", "1943"),
                    ("msc", "10"),
                ],
            },
            "0",
        ),
        (
            Node {
                event: "event21",
                input: "input28",
                name: DOCK,
                phys: phys("1"),
                id: ("0003", "1532", "00a4"),
                caps: &[
                    ("ev", "12001f"),
                    (
                        "key",
                        "733eff 0 0 483ffff17aff32d bfd4444600000000 3f0001 130c730b17c007 ffbf7bfad951dfff febeffdfffefffff fffffffffffffffe",
                    ),
                    ("rel", "1943"),
                    ("abs", "10100000000"),
                    ("msc", "10"),
                    ("led", "7"),
                ],
            },
            "1",
        ),
        (
            Node {
                event: "event6",
                input: "input30",
                name: DOCK,
                phys: phys("2"),
                id: ("0003", "1532", "00a4"),
                caps: &[
                    ("ev", "120013"),
                    (
                        "key",
                        "1000000000007 ff9f207ac15057ff febeffdfffefffff fffffffffffffffe",
                    ),
                    ("msc", "10"),
                    ("led", "7"),
                ],
            },
            "2",
        ),
    ]
}

/// The dock's nodes with TuxRazer's patched razeraccessory: KEY_F23 and
/// KEY_F24 on interface 0 (captured on the owner's machine).
pub fn dock_nodes_patched(port: &'static str) -> Vec<(Node, &'static str)> {
    let mut v = dock_nodes(port);
    v[0].0.caps = &[
        ("ev", "17"),
        ("key", "1f0000 6 100000 0 0"),
        ("rel", "1943"),
        ("msc", "10"),
    ];
    v
}

pub const WIRED_COBRA: &str = "Razer Razer Cobra HyperSpeed";
pub const WIRED_COBRA_ID: &str = "XXCOBRAWIRED1";

/// A wired Cobra HyperSpeed (0x00DA), modelled on the dock's interfaces
/// (not captured from the hardware): mouse, keyboard, consumer.
pub fn wired_cobra_nodes() -> Vec<(Node, &'static str)> {
    dock_nodes("3")
        .into_iter()
        .zip(["event30", "event31", "event32"])
        .map(|((mut n, iface), event)| {
            n.event = event;
            n.input =
                Box::leak(format!("input{}", 60 + iface.parse::<u32>().unwrap()).into_boxed_str());
            n.name = WIRED_COBRA;
            n.id = ("0003", "1532", "00da");
            (n, iface)
        })
        .collect()
}

pub fn huntsman_nodes() -> Vec<(Node, &'static str)> {
    vec![
        (
            Node {
                event: "event7",
                input: "input17",
                name: KBD,
                phys: "usb-0000:06:00.1-1/input0",
                id: ("0003", "1532", "026b"),
                caps: &[
                    ("ev", "120013"),
                    (
                        "key",
                        "3c0000000000 0 0 0 0 0 0 1000000000007 ff9f207ac14057ff febeffdfffefffff fffffffffffffffe",
                    ),
                    ("msc", "10"),
                    ("led", "7"),
                ],
            },
            "0",
        ),
        (
            Node {
                event: "event17",
                input: "input27",
                name: KBD,
                phys: "usb-0000:06:00.1-1/input1",
                id: ("0003", "1532", "026b"),
                caps: &[
                    ("ev", "12001f"),
                    (
                        "key",
                        "3c0000000000 733eff 0 0 483ffff17aff32d bfd4444600000000 1 130c730b17c007 ffa67bfad941dfff febeffdfffefffff fffffffffffffffe",
                    ),
                    ("rel", "1040"),
                    ("abs", "10100000000"),
                    ("msc", "10"),
                    ("led", "7"),
                ],
            },
            "1",
        ),
        (
            Node {
                event: "event5",
                input: "input29",
                name: KBD,
                phys: "usb-0000:06:00.1-1/input2",
                id: ("0003", "1532", "026b"),
                caps: &[
                    ("ev", "17"),
                    ("key", "3c0000000000 0 0 0 0 0 1f0000 0 0 0 0"),
                    ("rel", "903"),
                    ("msc", "10"),
                ],
            },
            "2",
        ),
        (
            Node {
                event: "event11",
                input: "input31",
                name: KBD,
                phys: "usb-0000:06:00.1-1/input4",
                id: ("0003", "1532", "026b"),
                caps: &[
                    ("ev", "13"),
                    ("key", "3c0000000000 0 0 0 0 0 0 1000000000000 0 0 0"),
                    ("msc", "10"),
                ],
            },
            "4",
        ),
    ]
}

/// Builder for a fake `/sys` below a temp dir.
pub struct FakeSys {
    pub dir: tempfile::TempDir,
    hid_seq: u32,
}

impl FakeSys {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("sys/class/input")).unwrap();
        fs::create_dir_all(dir.path().join("sys/bus/hid/devices")).unwrap();
        Self { dir, hid_seq: 0 }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    /// Adds a USB device at `port` (e.g. "1-2") with one HID interface per
    /// node (interface number = the node's tag). Returns the USB dir.
    pub fn add_usb(
        &mut self,
        port: &str,
        vid_pid: (&str, &str),
        nodes: &[(Node, &str)],
        serial: Option<&str>,
    ) -> PathBuf {
        let usb = self
            .root()
            .join("sys/devices/pci0000:00/0000:06:00.1/usb1")
            .join(port);
        for (i, (node, iface)) in nodes.iter().enumerate() {
            self.hid_seq += 1;
            let hid_name = format!(
                "0003:{}:{}.{:04X}",
                vid_pid.0.to_uppercase(),
                vid_pid.1.to_uppercase(),
                self.hid_seq
            );
            let hid = usb.join(format!("{port}:1.{iface}")).join(&hid_name);
            fs::create_dir_all(&hid).unwrap();
            if i == 0
                && let Some(s) = serial
            {
                fs::write(hid.join("device_serial"), format!("{s}\n")).unwrap();
            }
            symlink(
                &hid,
                self.root().join("sys/bus/hid/devices").join(&hid_name),
            )
            .unwrap();
            fs::create_dir_all(hid.join("hidraw").join(format!("hidraw{}", self.hid_seq))).unwrap();
            self.add_node_at(&hid.join("input").join(node.input), node);
        }
        usb
    }

    /// A loaded razermouse module of `version` built from DKMS source that
    /// does (`patched`) or does not carry TuxRazer's DPI-button patch.
    pub fn add_razermouse(&self, version: &str, patched: bool) {
        let module = self.root().join("sys/module/razermouse");
        fs::create_dir_all(&module).unwrap();
        fs::write(module.join("version"), format!("{version}\n")).unwrap();
        let src = self
            .root()
            .join(format!("usr/src/openrazer-driver-{version}/driver"));
        fs::create_dir_all(&src).unwrap();
        let body = if patched {
            "static void razer_cobra_dpi_report(struct razer_mouse_device *rdev) {}\n"
        } else {
            "/* upstream */\n"
        };
        fs::write(src.join("razermouse_driver.c"), body).unwrap();
    }

    /// Adds a non-USB node (e.g. a power button) under `platform`.
    pub fn add_platform(&mut self, node: &Node) {
        let dir = self
            .root()
            .join("sys/devices/platform")
            .join(node.event)
            .join("input")
            .join(node.input);
        self.add_node_at(&dir, node);
    }

    fn add_node_at(&self, input_dir: &Path, node: &Node) {
        fs::create_dir_all(input_dir.join("capabilities")).unwrap();
        fs::create_dir_all(input_dir.join("id")).unwrap();
        fs::write(input_dir.join("name"), format!("{}\n", node.name)).unwrap();
        fs::write(input_dir.join("phys"), format!("{}\n", node.phys)).unwrap();
        fs::write(input_dir.join("uniq"), "\n").unwrap();
        fs::write(input_dir.join("id/bustype"), format!("{}\n", node.id.0)).unwrap();
        fs::write(input_dir.join("id/vendor"), format!("{}\n", node.id.1)).unwrap();
        fs::write(input_dir.join("id/product"), format!("{}\n", node.id.2)).unwrap();
        for f in ["ev", "key", "rel", "abs", "msc", "sw", "led", "snd", "ff"] {
            let v = node
                .caps
                .iter()
                .find(|(k, _)| *k == f)
                .map(|(_, v)| *v)
                .unwrap_or("0");
            fs::write(input_dir.join("capabilities").join(f), format!("{v}\n")).unwrap();
        }
        let ev_dir = input_dir.join(node.event);
        fs::create_dir_all(&ev_dir).unwrap();
        symlink("..", ev_dir.join("device")).unwrap();
        symlink(
            &ev_dir,
            self.root().join("sys/class/input").join(node.event),
        )
        .unwrap();
    }

    /// The machine the bitmaps came from: dock on 1-2, Huntsman on 1-1,
    /// plus a power button.
    pub fn desk() -> Self {
        Self::desk_with(dock_nodes("2"))
    }

    /// [`desk`](Self::desk) with TuxRazer's patched razeraccessory.
    pub fn desk_patched() -> Self {
        Self::desk_with(dock_nodes_patched("2"))
    }

    fn desk_with(dock: Vec<(Node, &'static str)>) -> Self {
        let mut s = Self::new();
        s.add_usb("1-2", ("1532", "00a4"), &dock, Some(DOCK_ID));
        s.add_usb(
            "1-1",
            ("1532", "026b"),
            &huntsman_nodes(),
            Some(HUNTSMAN_ID),
        );
        s.add_platform(&Node {
            event: "event0",
            input: "input0",
            name: "Power Button",
            phys: "PNP0C0C/button/input0",
            id: ("0019", "0000", "0001"),
            caps: &[("ev", "3"), ("key", "8000 10000000000000 0")],
        });
        s
    }
}

fn device(id: &str, name: &str, kind: DeviceKind, pid: u16) -> Device {
    Device {
        id: id.into(),
        name: name.into(),
        kind,
        vid_pid: Some(VidPid { vid: 0x1532, pid }),
        firmware: None,
        backend: "openrazer".into(),
        capabilities: Capabilities::default(),
        connection: ConnectionKind::Unknown,
        parent_id: None,
    }
}

/// The OpenRazer view of the desk: dock, docked Cobra (paired PID 00B0
/// after `link_docked`), Huntsman.
pub fn devices() -> Vec<Device> {
    devices_with_cobra_pid(0x00b0)
}

/// The desk with the docked mouse's paired PID 0x00DB, as a Cobra
/// HyperSpeed reports it.
pub fn devices_cobra() -> Vec<Device> {
    devices_with_cobra_pid(0x00db)
}

/// A wired Cobra HyperSpeed.
pub fn wired_cobra_device() -> Device {
    let mut d = device(
        WIRED_COBRA_ID,
        "Razer Cobra HyperSpeed",
        DeviceKind::Mouse,
        0x00da,
    );
    d.connection = ConnectionKind::Wired;
    d
}

pub fn devices_with_cobra_pid(cobra_pid: u16) -> Vec<Device> {
    let dock = device(
        DOCK_ID,
        "Razer Mouse Dock Pro",
        DeviceKind::Accessory,
        0x00a4,
    );
    let mut cobra = device(
        COBRA_ID,
        "Razer Cobra HyperSpeed (Docked)",
        DeviceKind::Mouse,
        cobra_pid,
    );
    cobra.connection = ConnectionKind::Docked;
    cobra.parent_id = Some(DOCK_ID.into());
    let kbd = device(
        HUNTSMAN_ID,
        "Razer Huntsman V2 Tenkeyless",
        DeviceKind::Keyboard,
        0x026b,
    );
    vec![dock, cobra, kbd]
}

pub fn find<'a>(all: &'a [Device], id: &str) -> &'a Device {
    all.iter().find(|d| d.id == id).unwrap()
}
