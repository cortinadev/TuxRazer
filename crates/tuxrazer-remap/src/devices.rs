// SPDX-License-Identifier: GPL-3.0-or-later
//! Maps a TuxRazer [`Device`] to its evdev nodes, its input-remapper group
//! and the inputs it really reports.

use crate::codes::{self, EV_KEY, EV_REL};
use crate::sysfs::{EvdevNode, IrGroup, Sysfs, groups};
use std::path::PathBuf;
use tuxrazer_core::remap::{InputKind, RemapInput};
use tuxrazer_core::{ConnectionKind, Device, DeviceKind, ErrorKind, TuxError, TuxResult};

/// A device matched to input-remapper's view of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceNodes {
    pub group: IrGroup,
    /// The group's nodes that belong to this device, in discovery order.
    pub nodes: Vec<EvdevNode>,
    pub inputs: Vec<RemapInput>,
    /// The DPI button, when this device reports it (driver mode only).
    pub dpi: Option<DpiButton>,
}

/// USB PIDs involved in the Cobra HyperSpeed's DPI button.
pub const PID_MOUSE_DOCK_PRO: u16 = 0x00A4;
/// The Cobra HyperSpeed's wireless PID, which a Mouse Dock Pro reports as
/// its paired mouse.
pub const PID_COBRA_HYPERSPEED_WIRELESS: u16 = 0x00DB;
pub const PID_COBRA_HYPERSPEED_WIRED: u16 = 0x00DA;

pub const KEY_DPI_CLICK: &str = "KEY_F23";
pub const KEY_DPI_HOLD: &str = "KEY_F24";
pub const LABEL_DPI_CLICK: &str = "DPI button (click)";
pub const LABEL_DPI_HOLD: &str = "DPI button (hold)";

/// HID input report 4 byte the Cobra HyperSpeed sends in driver mode when
/// a short DPI-button press is released.
pub const REPORT_PRIVATE_KEYS: u8 = 0x04;
pub const PRIVATE_KEY_DPI_CLICK: u8 = 0x52;

/// Marker of TuxRazer's patch in razermouse's DKMS source (the wired
/// Cobra's DPI button). See [`Sysfs::razermouse_patched`].
pub const RAZERMOUSE_PATCH_MARKER: &str = "razer_cobra_dpi_report";

/// Where a device's DPI button comes from in driver mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DpiButton {
    /// The evdev node (`eventN`) that reports KEY_F23/KEY_F24.
    pub source: String,
    /// The hidraw node of that node's HID interface, which also carries
    /// the raw private-key report (TuxRazer's own DPI cycling reads it).
    pub hidraw: Option<PathBuf>,
    /// Wired Cobra: its driver strips the private keys from the report
    /// before hidraw sees it, so TuxRazer cannot watch them there.
    pub wired: bool,
}

impl DeviceNodes {
    /// Nodes advertising EV_KEY `code`, in discovery order.
    pub fn nodes_with(&self, code: u16) -> impl Iterator<Item = &EvdevNode> {
        self.nodes.iter().filter(move |n| n.has(EV_KEY, code))
    }

    /// Nodes a binding on `input` is mapped from: the DPI button's source
    /// node for driver-mode inputs (other interfaces also advertise F23/F24
    /// but never report the button), else every node advertising it.
    pub fn nodes_for<'a>(
        &'a self,
        input: &'a RemapInput,
        code: u16,
    ) -> impl Iterator<Item = &'a EvdevNode> {
        let source = self
            .dpi
            .as_ref()
            .filter(|_| input.requires_driver_mode)
            .map(|d| d.source.as_str());
        self.nodes_with(code)
            .filter(move |n| source.is_none_or(|s| n.event == s))
    }

    /// Whether `profile` binds an input that needs driver mode.
    pub fn needs_driver_mode(&self, profile: &tuxrazer_core::remap::RemapProfile) -> bool {
        profile
            .bindings
            .iter()
            .any(|b| self.input(&b.input).is_some_and(|i| i.requires_driver_mode))
    }

    pub fn input(&self, code: &str) -> Option<&RemapInput> {
        self.inputs.iter().find(|i| i.code == code)
    }
}

/// The device whose USB nodes carry `device`'s input: its dock when docked.
pub fn hardware_owner<'a>(device: &'a Device, all: &'a [Device]) -> TuxResult<&'a Device> {
    if device.connection != ConnectionKind::Docked {
        return Ok(device);
    }
    let parent = device
        .parent_id
        .as_deref()
        .and_then(|p| all.iter().find(|d| d.id == p));
    parent.ok_or_else(|| {
        TuxError::new(
            ErrorKind::NotFound,
            "Cannot find the dock this device is connected through",
        )
    })
}

/// Finds `device`'s nodes and input-remapper group under `sysfs`.
/// `Ok(None)` when the device has no evdev nodes there (e.g. a mock device).
pub fn match_device(
    sysfs: &Sysfs,
    device: &Device,
    all: &[Device],
) -> TuxResult<Option<DeviceNodes>> {
    let owner = hardware_owner(device, all)?;
    let Some(vid_pid) = owner.vid_pid else {
        return Ok(None);
    };
    let Some(dir) = sysfs.device_dir(vid_pid, &owner.id) else {
        return Ok(None);
    };
    let all_nodes = sysfs.read_nodes();
    let mine: Vec<&EvdevNode> = all_nodes
        .iter()
        .filter(|n| n.sys_path.starts_with(&dir))
        .collect();
    let groups = groups(&all_nodes);
    // The group holding most of this device's nodes.
    let best = groups
        .into_iter()
        .map(|g| {
            let count = g
                .nodes
                .iter()
                .filter(|n| mine.iter().any(|m| m.event == n.event))
                .count();
            (count, g)
        })
        .filter(|(count, _)| *count > 0)
        .max_by_key(|(count, _)| *count);
    let Some((_, group)) = best else {
        return Ok(None);
    };
    let nodes: Vec<EvdevNode> = group
        .nodes
        .iter()
        .filter(|n| mine.iter().any(|m| m.event == n.event))
        .cloned()
        .collect();
    let mut inputs = remap_inputs(device.kind, &nodes);
    let dpi = dpi_button(sysfs, device, owner, &nodes);
    if dpi.is_some() {
        inputs.extend(dpi_inputs());
    }
    Ok(Some(DeviceNodes {
        group,
        nodes,
        inputs,
        dpi,
    }))
}

fn interface_of(n: &EvdevNode) -> Option<&str> {
    n.phys.rsplit('/').next()?.strip_prefix("input")
}

fn has_dpi_keys(n: &EvdevNode) -> bool {
    n.has(EV_KEY, codes::KEY_F23) && n.has(EV_KEY, codes::KEY_F24)
}

/// The Cobra HyperSpeed's DPI button, when TuxRazer's patched OpenRazer
/// driver is there to report it.
///
/// - Docked (paired PID 0x00DB on a Mouse Dock Pro): the patched
///   razeraccessory registers KEY_F23/KEY_F24 on the dock's interface-0
///   input, whose HID descriptor has no keyboard usages, so those bits
///   only exist with the patch. The keys come from interface 1.
/// - Wired (0x00DA): the patched razermouse registers them on the keyboard
///   interface, which advertises every keyboard key anyway, so the signal
///   is the patch in the DKMS source of the loaded module version.
pub fn dpi_button(
    sysfs: &Sysfs,
    device: &Device,
    owner: &Device,
    nodes: &[EvdevNode],
) -> Option<DpiButton> {
    let pid = device.vid_pid?.pid;
    let source = if device.connection == ConnectionKind::Docked {
        if pid != PID_COBRA_HYPERSPEED_WIRELESS
            || owner.vid_pid?.pid != PID_MOUSE_DOCK_PRO
            || !nodes
                .iter()
                .any(|n| interface_of(n) == Some("0") && has_dpi_keys(n))
        {
            return None;
        }
        nodes
            .iter()
            .find(|n| interface_of(n) == Some("1") && has_dpi_keys(n))?
    } else {
        if pid != PID_COBRA_HYPERSPEED_WIRED || !sysfs.razermouse_patched() {
            return None;
        }
        let keyboard = |n: &&EvdevNode| n.has(EV_KEY, codes::KEY_A) && has_dpi_keys(n);
        nodes
            .iter()
            .filter(keyboard)
            .find(|n| interface_of(n) == Some("1"))
            .or_else(|| nodes.iter().find(keyboard))?
    };
    Some(DpiButton {
        source: source.event.clone(),
        hidraw: sysfs.hidraw_of(source),
        wired: device.connection != ConnectionKind::Docked,
    })
}

/// DPI click and DPI hold.
pub fn dpi_inputs() -> [RemapInput; 2] {
    [
        RemapInput {
            code: KEY_DPI_CLICK.into(),
            kind: InputKind::Key,
            label: LABEL_DPI_CLICK.into(),
            // A 40 ms pulse sent when the press is released: no hold.
            gesture_capable: false,
            requires_driver_mode: true,
        },
        RemapInput {
            code: KEY_DPI_HOLD.into(),
            kind: InputKind::Key,
            label: LABEL_DPI_HOLD.into(),
            gesture_capable: true,
            requires_driver_mode: true,
        },
    ]
}

/// Keys a keyboard plausibly has: the main block, navigation, keypad and
/// the common media keys. Razer keyboards advertise far more.
fn is_standard_key(code: u16) -> bool {
    matches!(code,
        1..=83          // KEY_ESC .. KEY_KPDOT
        | 86..=88       // KEY_102ND, KEY_F11, KEY_F12
        | 96..=100      // KEY_KPENTER, KEY_RIGHTCTRL, KEY_KPSLASH, KEY_SYSRQ, KEY_RIGHTALT
        | 102..=111     // KEY_HOME .. KEY_DELETE
        | 113..=115     // KEY_MUTE, KEY_VOLUMEDOWN, KEY_VOLUMEUP
        | 119           // KEY_PAUSE
        | 125..=127     // KEY_LEFTMETA, KEY_RIGHTMETA, KEY_COMPOSE
        | 163..=166 // KEY_NEXTSONG, KEY_PLAYPAUSE, KEY_PREVIOUSSONG, KEY_STOPCD
    )
}

fn is_pure_mouse(n: &EvdevNode) -> bool {
    n.has(EV_KEY, codes::BTN_LEFT) && n.has(EV_REL, codes::REL_X) && !n.has(EV_KEY, codes::KEY_A)
}

/// Remappable inputs from the nodes' key capabilities.
///
/// Keyboards: standard keys only. Everything else (mice, and docks carrying
/// a mouse): mouse buttons, taken from the plain mouse nodes when there are
/// any, since Razer's extra "keyboard" interface advertises buttons the
/// mouse does not have.
pub fn remap_inputs(kind: DeviceKind, nodes: &[EvdevNode]) -> Vec<RemapInput> {
    let union = |pick: &dyn Fn(&EvdevNode) -> bool, keep: &dyn Fn(u16) -> bool| {
        let mut v: Vec<u16> = nodes
            .iter()
            .filter(|n| pick(n))
            .flat_map(|n| n.codes(EV_KEY).iter().copied())
            .filter(|c| keep(*c))
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let keyboard = matches!(kind, DeviceKind::Keyboard | DeviceKind::Keypad);
    let codes: Vec<u16> = if keyboard {
        union(&|_| true, &is_standard_key)
    } else if nodes.iter().any(is_pure_mouse) {
        union(&is_pure_mouse, &codes::is_mouse_button)
    } else {
        union(&|_| true, &codes::is_mouse_button)
    };
    codes
        .into_iter()
        .filter_map(|c| {
            let name = codes::name(c)?;
            let mouse = codes::is_mouse_button(c);
            Some(RemapInput {
                code: name.to_owned(),
                kind: if mouse {
                    InputKind::MouseButton
                } else {
                    InputKind::Key
                },
                label: label(name),
                gesture_capable: mouse && c != codes::BTN_LEFT && c != codes::BTN_RIGHT,
                requires_driver_mode: false,
            })
        })
        .collect()
}

/// Human label for an evdev name.
pub fn label(name: &str) -> String {
    let fixed = match name {
        "BTN_LEFT" => "Left button",
        "BTN_RIGHT" => "Right button",
        "BTN_MIDDLE" => "Middle / wheel click",
        "BTN_SIDE" => "Side button (back)",
        "BTN_EXTRA" => "Side button (forward)",
        "BTN_FORWARD" => "Forward button",
        "BTN_BACK" => "Back button",
        "BTN_TASK" => "Task button",
        "KEY_ESC" => "Esc",
        "KEY_LEFTCTRL" => "Left Ctrl",
        "KEY_RIGHTCTRL" => "Right Ctrl",
        "KEY_LEFTSHIFT" => "Left Shift",
        "KEY_RIGHTSHIFT" => "Right Shift",
        "KEY_LEFTALT" => "Left Alt",
        "KEY_RIGHTALT" => "Right Alt (AltGr)",
        "KEY_LEFTMETA" => "Left Super",
        "KEY_RIGHTMETA" => "Right Super",
        "KEY_COMPOSE" => "Menu",
        "KEY_CAPSLOCK" => "Caps Lock",
        "KEY_NUMLOCK" => "Num Lock",
        "KEY_SCROLLLOCK" => "Scroll Lock",
        "KEY_SYSRQ" => "Print Screen",
        "KEY_PAGEUP" => "Page Up",
        "KEY_PAGEDOWN" => "Page Down",
        "KEY_BACKSPACE" => "Backspace",
        "KEY_102ND" => "< > (ISO extra key)",
        "KEY_GRAVE" => "Grave / º",
        "KEY_MINUS" => "Minus",
        "KEY_EQUAL" => "Equal",
        "KEY_LEFTBRACE" => "Left bracket",
        "KEY_RIGHTBRACE" => "Right bracket",
        "KEY_SEMICOLON" => "Semicolon / Ñ",
        "KEY_APOSTROPHE" => "Apostrophe",
        "KEY_BACKSLASH" => "Backslash",
        "KEY_COMMA" => "Comma",
        "KEY_DOT" => "Period",
        "KEY_SLASH" => "Slash",
        "KEY_VOLUMEDOWN" => "Volume down",
        "KEY_VOLUMEUP" => "Volume up",
        "KEY_NEXTSONG" => "Next track",
        "KEY_PREVIOUSSONG" => "Previous track",
        "KEY_PLAYPAUSE" => "Play / Pause",
        "KEY_STOPCD" => "Stop",
        "KEY_KPASTERISK" => "Keypad *",
        "KEY_KPMINUS" => "Keypad -",
        "KEY_KPPLUS" => "Keypad +",
        "KEY_KPSLASH" => "Keypad /",
        "KEY_KPDOT" => "Keypad .",
        "KEY_KPENTER" => "Keypad Enter",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_owned();
    }
    let (rest, prefix) = match name.strip_prefix("KEY_KP") {
        Some(r) => (r, "Keypad "),
        None => (
            name.strip_prefix("KEY_")
                .or_else(|| name.strip_prefix("BTN_"))
                .unwrap_or(name),
            "",
        ),
    };
    let words: Vec<String> = rest
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let is_fkey =
                w.len() > 1 && w.starts_with('F') && w[1..].bytes().all(|b| b.is_ascii_digit());
            if w.len() == 1 || is_fkey {
                w.to_owned()
            } else {
                let mut c = w.chars();
                let first = c.next().map(|f| f.to_ascii_uppercase());
                first
                    .into_iter()
                    .chain(c.map(|ch| ch.to_ascii_lowercase()))
                    .collect()
            }
        })
        .collect();
    format!("{prefix}{}", words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(label("BTN_SIDE"), "Side button (back)");
        assert_eq!(label("KEY_A"), "A");
        assert_eq!(label("KEY_F12"), "F12");
        assert_eq!(label("KEY_KP7"), "Keypad 7");
        assert_eq!(label("KEY_HOME"), "Home");
        assert_eq!(label("KEY_MUTE"), "Mute");
        assert_eq!(label("KEY_1"), "1");
        assert_eq!(label("KEY_ENTER"), "Enter");
    }
}
