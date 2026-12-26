// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux evdev key/button names (vendored from `input-event-codes.h`) and
//! what input-remapper 2.2.1 can emit.

#[path = "codes_table.rs"]
mod table;

use std::collections::HashMap;
use std::sync::OnceLock;

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_REL: u16 = 0x02;
pub const EV_ABS: u16 = 0x03;

pub const KEY_A: u16 = 0x1e;
pub const KEY_F23: u16 = 193;
pub const KEY_F24: u16 = 194;
pub const KEY_CAMERA: u16 = 0xd4;
pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;
pub const BTN_TASK: u16 = 0x117;
pub const BTN_STYLUS: u16 = 0x14b;
pub const REL_X: u16 = 0x00;
pub const REL_Y: u16 = 0x01;
pub const REL_WHEEL: u16 = 0x08;
pub const ABS_X: u16 = 0x00;
pub const ABS_Y: u16 = 0x01;
pub const ABS_MT_POSITION_X: u16 = 0x35;
/// `BTN_BASE, BTN_A, BTN_THUMB, BTN_TOP, BTN_DPAD_DOWN, BTN_GAMEPAD`
/// (input-remapper's gamepad hint buttons).
pub const GAMEPAD_BUTTONS: [u16; 6] = [0x126, 0x130, 0x121, 0x123, 0x221, 0x130];

fn by_name() -> &'static HashMap<&'static str, u16> {
    static M: OnceLock<HashMap<&'static str, u16>> = OnceLock::new();
    M.get_or_init(|| table::NAMES.iter().copied().collect())
}

fn by_code() -> &'static HashMap<u16, &'static str> {
    static M: OnceLock<HashMap<u16, &'static str>> = OnceLock::new();
    M.get_or_init(|| table::CANONICAL.iter().copied().collect())
}

/// Code of a `KEY_*`/`BTN_*` name (exact, case-sensitive).
pub fn code(name: &str) -> Option<u16> {
    by_name().get(name).copied()
}

/// Canonical name of an EV_KEY code.
pub fn name(code: u16) -> Option<&'static str> {
    by_code().get(&code).copied()
}

/// Mouse buttons the "mouse" uinput can emit (BTN_LEFT..BTN_TASK).
pub fn is_mouse_button(code: u16) -> bool {
    (BTN_LEFT..=BTN_TASK).contains(&code)
}

/// Codes the "keyboard" uinput can emit: every code with a `KEY_*` name
/// except `KEY_RESERVED`.
pub fn is_keyboard_key(code: u16) -> bool {
    code != 0 && name(code).is_some_and(|n| n.starts_with("KEY_"))
}

/// Which input-remapper uinput can emit `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputClass {
    Keyboard,
    Mouse,
}

/// The uinput class of an output name, or `None` if input-remapper's
/// keyboard/mouse uinputs cannot emit it.
pub fn output_class(name: &str) -> Option<OutputClass> {
    let c = code(name)?;
    if name.starts_with("KEY_") && is_keyboard_key(c) {
        Some(OutputClass::Keyboard)
    } else if name.starts_with("BTN_") && is_mouse_button(c) {
        Some(OutputClass::Mouse)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups() {
        assert_eq!(code("BTN_SIDE"), Some(0x113));
        assert_eq!(code("KEY_CAPSLOCK"), Some(58));
        assert_eq!(code("BTN_MOUSE"), Some(0x110));
        assert_eq!(code("key_a"), None);
        assert_eq!(code("KEY_MAX"), None);
        assert_eq!(name(0x110), Some("BTN_LEFT"));
        assert_eq!(name(0x130), Some("BTN_SOUTH"));
        assert_eq!(name(KEY_A), Some("KEY_A"));
        assert_eq!(name(KEY_F23), Some("KEY_F23"));
        assert_eq!(name(KEY_F24), Some("KEY_F24"));
    }

    #[test]
    fn output_classes() {
        assert_eq!(output_class("KEY_LEFTCTRL"), Some(OutputClass::Keyboard));
        assert_eq!(output_class("BTN_MIDDLE"), Some(OutputClass::Mouse));
        assert_eq!(output_class("BTN_SOUTH"), None);
        assert_eq!(output_class("KEY_RESERVED"), None);
        assert_eq!(output_class("REL_X"), None);
    }
}
