// SPDX-License-Identifier: GPL-3.0-or-later
//! Unprivileged sysfs view of evdev nodes, and input-remapper 2.2.1's device
//! grouping (`groups.py`) and per-node hash (`utils.get_device_hash`)
//! reproduced from it.
//!
//! Everything reads below a configurable root (`/` in production, a fake
//! tree in tests) and never opens `/dev/input`.

use crate::codes::{self, EV_ABS, EV_KEY, EV_REL};
use md5::{Digest, Md5};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use tuxrazer_core::VidPid;

/// `KEY_MAX`: python-evdev reads codes `0..KEY_MAX` (exclusive).
const KEY_MAX: u16 = 0x2ff;
/// `EV_MAX`: python-evdev reads types `0..EV_MAX` (exclusive).
const EV_MAX: u16 = 0x1f;

/// Event types whose code bitmaps `EVIOCGBIT` returns, with their sysfs
/// capability file. Other types (EV_REP, EV_PWR, EV_FF_STATUS) make the
/// ioctl fail, so python-evdev sees no codes and drops them.
const TYPE_FILES: &[(u16, &str)] = &[
    (0x00, "ev"),
    (0x01, "key"),
    (0x02, "rel"),
    (0x03, "abs"),
    (0x04, "msc"),
    (0x05, "sw"),
    (0x11, "led"),
    (0x12, "snd"),
    (0x15, "ff"),
];

/// input-remapper's device classification (`groups.classify`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeType {
    GraphicsTablet,
    Touchpad,
    Gamepad,
    Mouse,
    Camera,
    Keyboard,
    Unknown,
}

/// One `/dev/input/eventN` node as seen through sysfs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvdevNode {
    /// e.g. `event2`.
    pub event: String,
    pub name: String,
    pub phys: String,
    pub uniq: String,
    pub bustype: u16,
    pub vendor: u16,
    pub product: u16,
    /// Capabilities as python-evdev's `capabilities(absinfo=False)` returns
    /// them: only types with at least one code, codes ascending.
    pub caps: BTreeMap<u16, Vec<u16>>,
    /// Canonical sysfs path of the node.
    pub sys_path: PathBuf,
}

impl EvdevNode {
    pub fn dev_path(&self) -> String {
        format!("/dev/input/{}", self.event)
    }

    pub fn codes(&self, ev_type: u16) -> &[u16] {
        self.caps.get(&ev_type).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn has(&self, ev_type: u16, code: u16) -> bool {
        self.codes(ev_type).binary_search(&code).is_ok()
    }

    /// Python's `str(device.capabilities(absinfo=False))`.
    pub fn caps_repr(&self) -> String {
        let mut s = String::from("{");
        for (i, (t, codes)) in self.caps.iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            let _ = write!(s, "{t}: [");
            for (j, c) in codes.iter().enumerate() {
                if j > 0 {
                    s.push_str(", ");
                }
                let _ = write!(s, "{c}");
            }
            s.push(']');
        }
        s.push('}');
        s
    }

    /// input-remapper's `origin_hash`:
    /// `md5(str(capabilities(absinfo=False)) + name)`, lower-case hex.
    pub fn device_hash(&self) -> String {
        let digest = Md5::digest(format!("{}{}", self.caps_repr(), self.name).as_bytes());
        digest.iter().fold(String::with_capacity(32), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
    }

    /// `groups.get_unique_key`.
    pub fn unique_key(&self) -> String {
        let phys = self.phys.split('/').next().unwrap_or("");
        format!(
            "{}_{}_{}_{}_{}",
            self.bustype,
            self.vendor,
            self.product,
            self.uniq,
            if phys.is_empty() { "-" } else { phys }
        )
    }

    /// `groups.classify`.
    pub fn classify(&self) -> NodeType {
        let keys = self.codes(EV_KEY);
        if self.has(EV_KEY, codes::BTN_STYLUS) {
            return NodeType::GraphicsTablet;
        }
        if self.has(EV_ABS, codes::ABS_MT_POSITION_X) {
            return NodeType::Touchpad;
        }
        if codes::GAMEPAD_BUTTONS.iter().any(|b| self.has(EV_KEY, *b))
            && self.has(EV_ABS, codes::ABS_X)
            && self.has(EV_ABS, codes::ABS_Y)
        {
            return NodeType::Gamepad;
        }
        if self.has(EV_REL, codes::REL_X)
            && self.has(EV_REL, codes::REL_Y)
            && self.has(EV_REL, codes::REL_WHEEL)
            && self.has(EV_KEY, codes::BTN_LEFT)
        {
            return NodeType::Mouse;
        }
        if keys == [codes::KEY_CAMERA] {
            return NodeType::Camera;
        }
        if self.has(EV_KEY, codes::KEY_A) {
            return NodeType::Keyboard;
        }
        NodeType::Unknown
    }

    /// Whether input-remapper 2.2.1 ignores this node (`_FindGroups.run`).
    pub fn ignored_by_input_remapper(&self) -> bool {
        if self.name == "Power Button" {
            return true;
        }
        if self.name.starts_with("input-remapper") || self.phys.starts_with("input-remapper") {
            return true;
        }
        if self.classify() == NodeType::Camera {
            return true;
        }
        if ![EV_KEY, EV_ABS, EV_REL]
            .iter()
            .any(|t| self.caps.contains_key(t))
        {
            return true;
        }
        let lower = self.name.to_lowercase();
        // DENYLIST, matched with `re.match(..., IGNORECASE)` (anchored at the start).
        let yubikey = lower
            .find("yubico")
            .is_some_and(|i| lower[i..].contains("yubikey"));
        yubikey || lower.starts_with("eee pc wmi hotkeys")
    }
}

/// Parses a sysfs capability bitmap (`input_print_bitmap`: hex words, most
/// significant first, separated by spaces) into set bit positions.
pub fn parse_bitmap(text: &str, word_bits: u32) -> Vec<u16> {
    let mut out = Vec::new();
    for (i, word) in text.split_whitespace().rev().enumerate() {
        let Ok(v) = u64::from_str_radix(word, 16) else {
            return Vec::new();
        };
        for bit in 0..word_bits.min(64) {
            if v & (1u64 << bit) != 0 {
                let pos = i as u64 * u64::from(word_bits) + u64::from(bit);
                if let Ok(p) = u16::try_from(pos) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// An input-remapper device group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrGroup {
    /// `group.key`, used on D-Bus and in `config.json` autoload.
    pub key: String,
    /// `group.name`, the preset directory (before sanitizing).
    pub name: String,
    /// Members in input-remapper's discovery order.
    pub nodes: Vec<EvdevNode>,
}

/// input-remapper 2.2.1 grouping of every node it would consider.
/// `nodes` may be in any order; discovery is by sorted `/dev/input` path.
pub fn groups(nodes: &[EvdevNode]) -> Vec<IrGroup> {
    let mut sorted: Vec<&EvdevNode> = nodes.iter().collect();
    sorted.sort_by_key(|n| n.dev_path());
    let mut grouped: Vec<(String, Vec<EvdevNode>)> = Vec::new();
    for n in sorted {
        if n.ignored_by_input_remapper() {
            continue;
        }
        let key = n.unique_key();
        match grouped.iter_mut().find(|(k, _)| *k == key) {
            Some((_, members)) => members.push(n.clone()),
            None => grouped.push((key, vec![n.clone()])),
        }
    }
    let mut used: Vec<String> = Vec::new();
    grouped
        .into_iter()
        .map(|(_, members)| {
            // `sorted(names, key=len)[0]`: stable, so the first shortest.
            let shortest = members
                .iter()
                .map(|m| m.name.as_str())
                .min_by_key(|n| n.chars().count())
                .unwrap_or_default()
                .to_owned();
            let mut key = shortest.clone();
            let mut i = 2;
            while used.contains(&key) {
                key = format!("{shortest} {i}");
                i += 1;
            }
            used.push(key.clone());
            IrGroup {
                key,
                name: shortest,
                nodes: members,
            }
        })
        .collect()
}

/// Reads sysfs below `root`.
#[derive(Debug, Clone)]
pub struct Sysfs {
    root: PathBuf,
}

impl Default for Sysfs {
    fn default() -> Self {
        Self::new("/")
    }
}

fn read_line(path: &Path) -> Option<String> {
    let s = fs::read_to_string(path).ok()?;
    Some(s.strip_suffix('\n').unwrap_or(&s).to_owned())
}

fn read_hex(path: &Path) -> Option<u16> {
    u16::from_str_radix(read_line(path)?.trim(), 16).ok()
}

/// Parses a HID device name `BBBB:VVVV:PPPP.NNNN`.
pub fn parse_hid_name(name: &str) -> Option<(u16, VidPid)> {
    let mut parts = name.split(':');
    let bus = u16::from_str_radix(parts.next()?, 16).ok()?;
    let vid = u16::from_str_radix(parts.next()?, 16).ok()?;
    let pid = u16::from_str_radix(parts.next()?.split('.').next()?, 16).ok()?;
    Some((bus, VidPid { vid, pid }))
}

impl Sysfs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Every `event*` node under `sys/class/input`.
    pub fn read_nodes(&self) -> Vec<EvdevNode> {
        let base = self.p("sys/class/input");
        let Ok(entries) = fs::read_dir(&base) else {
            return Vec::new();
        };
        let mut out: Vec<EvdevNode> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with("event")
                    .then(|| self.read_node(&base, &name))
                    .flatten()
            })
            .collect();
        out.sort_by_key(|n| n.dev_path());
        out
    }

    fn read_node(&self, base: &Path, event: &str) -> Option<EvdevNode> {
        let link = base.join(event);
        let sys_path = fs::canonicalize(&link).ok()?;
        let dev = link.join("device");
        let word_bits = usize::BITS;
        let ev_bits = parse_bitmap(&read_line(&dev.join("capabilities/ev"))?, word_bits);
        let mut caps = BTreeMap::new();
        for t in ev_bits.iter().copied().filter(|t| *t < EV_MAX) {
            let codes: Vec<u16> = if t == 0 {
                ev_bits.clone()
            } else {
                let Some((_, file)) = TYPE_FILES.iter().find(|(ty, _)| *ty == t) else {
                    continue;
                };
                read_line(&dev.join("capabilities").join(file))
                    .map(|s| parse_bitmap(&s, word_bits))
                    .unwrap_or_default()
            };
            let codes: Vec<u16> = codes.into_iter().filter(|c| *c < KEY_MAX).collect();
            if !codes.is_empty() {
                caps.insert(t, codes);
            }
        }
        Some(EvdevNode {
            event: event.to_owned(),
            name: read_line(&dev.join("name")).unwrap_or_default(),
            phys: read_line(&dev.join("phys")).unwrap_or_default(),
            uniq: read_line(&dev.join("uniq")).unwrap_or_default(),
            bustype: read_hex(&dev.join("id/bustype")).unwrap_or(0),
            vendor: read_hex(&dev.join("id/vendor")).unwrap_or(0),
            product: read_hex(&dev.join("id/product")).unwrap_or(0),
            caps,
            sys_path,
        })
    }

    /// `/dev/hidrawN` (below the root) of the HID interface `node` belongs
    /// to, from `<hid>/hidraw/hidrawN`; the node is `<hid>/input/inputM/eventK`.
    pub fn hidraw_of(&self, node: &EvdevNode) -> Option<PathBuf> {
        let hid = node.sys_path.parent()?.parent()?.parent()?;
        let mut names: Vec<String> = fs::read_dir(hid.join("hidraw"))
            .ok()?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("hidraw"))
            .collect();
        names.sort();
        Some(self.p("dev").join(names.first()?))
    }

    /// Whether the loaded razermouse module was built from TuxRazer's
    /// patched source: `/sys/module/razermouse/version` names the DKMS
    /// tree `/usr/src/openrazer-driver-<version>`, whose razermouse driver
    /// carries [`crate::devices::RAZERMOUSE_PATCH_MARKER`]. Both are
    /// world-readable.
    pub fn razermouse_patched(&self) -> bool {
        let Some(version) = read_line(&self.p("sys/module/razermouse/version")) else {
            return false;
        };
        let version = version.trim();
        if version.is_empty() || version.contains('/') || version.contains("..") {
            return false;
        }
        let src = self
            .p("usr/src")
            .join(format!("openrazer-driver-{version}"))
            .join("driver/razermouse_driver.c");
        fs::read_to_string(src).is_ok_and(|s| s.contains(crate::devices::RAZERMOUSE_PATCH_MARKER))
    }

    /// The sysfs directory owning all evdev nodes of the hardware device with
    /// this VID:PID: the USB device for USB HID, else the HID device itself.
    /// With several such devices, the one whose OpenRazer `device_serial`
    /// equals `serial` (read only in that case).
    pub fn device_dir(&self, vid_pid: VidPid, serial: &str) -> Option<PathBuf> {
        let base = self.p("sys/bus/hid/devices");
        let mut candidates: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
        for e in fs::read_dir(&base).ok()?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some((bus, vp)) = parse_hid_name(&name) else {
                continue;
            };
            if vp != vid_pid {
                continue;
            }
            let Ok(hid) = fs::canonicalize(base.join(&name)) else {
                continue;
            };
            let owner = if bus == 0x0003 {
                // .../1-2/1-2:1.0/0003:1532:00A4.0007 -> .../1-2
                hid.parent().and_then(Path::parent).map(Path::to_path_buf)
            } else {
                Some(hid.clone())
            };
            if let Some(owner) = owner {
                candidates.entry(owner).or_default().push(hid);
            }
        }
        if candidates.len() <= 1 {
            return candidates.into_keys().next();
        }
        candidates.into_iter().find_map(|(owner, hids)| {
            hids.iter()
                .filter_map(|h| read_line(&h.join("device_serial")))
                .any(|s| s.trim() == serial)
                .then_some(owner)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitmap_words() {
        assert_eq!(parse_bitmap("17", 64), vec![0, 1, 2, 4]);
        assert_eq!(
            parse_bitmap("1f0000 0 0 0 0", 64),
            vec![272, 273, 274, 275, 276]
        );
        assert_eq!(parse_bitmap("0", 64), Vec::<u16>::new());
        assert_eq!(parse_bitmap("1 0", 32), vec![32]);
        assert_eq!(parse_bitmap("zz", 64), Vec::<u16>::new());
    }

    #[test]
    fn hid_names() {
        assert_eq!(
            parse_hid_name("0003:1532:00A4.0007"),
            Some((
                3,
                VidPid {
                    vid: 0x1532,
                    pid: 0xa4
                }
            ))
        );
        assert_eq!(parse_hid_name("nope"), None);
    }
}
