// SPDX-License-Identifier: GPL-3.0-or-later
//! Evdev key names: labels, the key picker, Hyprland key names and the
//! mapping from Slint key events. Ported from ui/src/lib/evdev.ts.
//!
//! Slint reports the produced character, not the physical key, so
//! recording maps characters and named keys (US positions for punctuation).
//! Keys that cannot be mapped are chosen from the list instead.

use std::collections::BTreeSet;
use std::sync::LazyLock;

pub const MOUSE_BUTTONS: [&str; 8] = [
    "BTN_LEFT",
    "BTN_RIGHT",
    "BTN_MIDDLE",
    "BTN_SIDE",
    "BTN_EXTRA",
    "BTN_FORWARD",
    "BTN_BACK",
    "BTN_TASK",
];

const MODIFIER_ORDER: [&str; 8] = [
    "KEY_LEFTCTRL",
    "KEY_RIGHTCTRL",
    "KEY_LEFTSHIFT",
    "KEY_RIGHTSHIFT",
    "KEY_LEFTALT",
    "KEY_RIGHTALT",
    "KEY_LEFTMETA",
    "KEY_RIGHTMETA",
];

/// Keys a physical keyboard can produce (the browser map's targets).
const KEYBOARD_KEYS: &[&str] = &[
    "KEY_ESC",
    "KEY_GRAVE",
    "KEY_MINUS",
    "KEY_EQUAL",
    "KEY_BACKSPACE",
    "KEY_TAB",
    "KEY_LEFTBRACE",
    "KEY_RIGHTBRACE",
    "KEY_BACKSLASH",
    "KEY_CAPSLOCK",
    "KEY_SEMICOLON",
    "KEY_APOSTROPHE",
    "KEY_ENTER",
    "KEY_102ND",
    "KEY_COMMA",
    "KEY_DOT",
    "KEY_SLASH",
    "KEY_SPACE",
    "KEY_COMPOSE",
    "KEY_SYSRQ",
    "KEY_SCROLLLOCK",
    "KEY_PAUSE",
    "KEY_INSERT",
    "KEY_DELETE",
    "KEY_HOME",
    "KEY_END",
    "KEY_PAGEUP",
    "KEY_PAGEDOWN",
    "KEY_UP",
    "KEY_DOWN",
    "KEY_LEFT",
    "KEY_RIGHT",
    "KEY_NUMLOCK",
    "KEY_KPSLASH",
    "KEY_KPASTERISK",
    "KEY_KPMINUS",
    "KEY_KPPLUS",
    "KEY_KPENTER",
    "KEY_KPDOT",
    "KEY_KPEQUAL",
    "KEY_KPCOMMA",
    "KEY_RO",
    "KEY_YEN",
    "KEY_KATAKANAHIRAGANA",
    "KEY_HENKAN",
    "KEY_MUHENKAN",
    "KEY_HANGEUL",
    "KEY_HANJA",
    "KEY_MUTE",
    "KEY_VOLUMEDOWN",
    "KEY_VOLUMEUP",
    "KEY_PLAYPAUSE",
    "KEY_STOPCD",
    "KEY_NEXTSONG",
    "KEY_PREVIOUSSONG",
    "KEY_BACK",
    "KEY_FORWARD",
    "KEY_REFRESH",
    "KEY_HOMEPAGE",
    "KEY_SEARCH",
    "KEY_MAIL",
    "KEY_CALC",
    "KEY_POWER",
    "KEY_SLEEP",
    "KEY_HELP",
    "KEY_UNDO",
    "KEY_COPY",
    "KEY_CUT",
    "KEY_PASTE",
    "KEY_FIND",
    "KEY_AGAIN",
    "KEY_PROPS",
    "KEY_OPEN",
];

/// Keys not on most keyboards.
const EXTRA_KEYS: &[&str] = &[
    "KEY_PRINT",
    "KEY_BRIGHTNESSDOWN",
    "KEY_BRIGHTNESSUP",
    "KEY_MICMUTE",
    "KEY_PREVIOUSSONG",
    "KEY_NEXTSONG",
    "KEY_PLAYPAUSE",
    "KEY_STOPCD",
    "KEY_VOLUMEUP",
    "KEY_VOLUMEDOWN",
    "KEY_MUTE",
    "KEY_ZOOMIN",
    "KEY_ZOOMOUT",
    "KEY_SCREENLOCK",
    "KEY_FILE",
    "KEY_WWW",
    "KEY_CONFIG",
];

const LABELS: &[(&str, &str)] = &[
    ("BTN_LEFT", "Left click"),
    ("BTN_RIGHT", "Right click"),
    ("BTN_MIDDLE", "Middle click"),
    ("BTN_SIDE", "Side button (back)"),
    ("BTN_EXTRA", "Side button (forward)"),
    ("BTN_FORWARD", "Forward button"),
    ("BTN_BACK", "Back button"),
    ("BTN_TASK", "Task button"),
    ("KEY_LEFTCTRL", "Left Ctrl"),
    ("KEY_RIGHTCTRL", "Right Ctrl"),
    ("KEY_LEFTSHIFT", "Left Shift"),
    ("KEY_RIGHTSHIFT", "Right Shift"),
    ("KEY_LEFTALT", "Left Alt"),
    ("KEY_RIGHTALT", "Right Alt (AltGr)"),
    ("KEY_LEFTMETA", "Left Super"),
    ("KEY_RIGHTMETA", "Right Super"),
    ("KEY_ESC", "Esc"),
    ("KEY_GRAVE", "` (grave)"),
    ("KEY_MINUS", "- (minus)"),
    ("KEY_EQUAL", "= (equal)"),
    ("KEY_BACKSPACE", "Backspace"),
    ("KEY_TAB", "Tab"),
    ("KEY_LEFTBRACE", "[ (left bracket)"),
    ("KEY_RIGHTBRACE", "] (right bracket)"),
    ("KEY_BACKSLASH", "\\ (backslash)"),
    ("KEY_CAPSLOCK", "Caps Lock"),
    ("KEY_SEMICOLON", "; (semicolon)"),
    ("KEY_APOSTROPHE", "' (apostrophe)"),
    ("KEY_ENTER", "Enter"),
    ("KEY_102ND", "< > (ISO extra key)"),
    ("KEY_COMMA", ", (comma)"),
    ("KEY_DOT", ". (period)"),
    ("KEY_SLASH", "/ (slash)"),
    ("KEY_SPACE", "Space"),
    ("KEY_COMPOSE", "Menu"),
    ("KEY_SYSRQ", "Print Screen"),
    ("KEY_PRINT", "Print"),
    ("KEY_SCROLLLOCK", "Scroll Lock"),
    ("KEY_PAUSE", "Pause"),
    ("KEY_INSERT", "Insert"),
    ("KEY_DELETE", "Delete"),
    ("KEY_HOME", "Home"),
    ("KEY_END", "End"),
    ("KEY_PAGEUP", "Page Up"),
    ("KEY_PAGEDOWN", "Page Down"),
    ("KEY_UP", "Up arrow"),
    ("KEY_DOWN", "Down arrow"),
    ("KEY_LEFT", "Left arrow"),
    ("KEY_RIGHT", "Right arrow"),
    ("KEY_NUMLOCK", "Num Lock"),
    ("KEY_KPSLASH", "Numpad /"),
    ("KEY_KPASTERISK", "Numpad *"),
    ("KEY_KPMINUS", "Numpad -"),
    ("KEY_KPPLUS", "Numpad +"),
    ("KEY_KPENTER", "Numpad Enter"),
    ("KEY_KPDOT", "Numpad ."),
    ("KEY_KPEQUAL", "Numpad ="),
    ("KEY_KPCOMMA", "Numpad ,"),
    ("KEY_MUTE", "Mute"),
    ("KEY_VOLUMEDOWN", "Volume down"),
    ("KEY_VOLUMEUP", "Volume up"),
    ("KEY_MICMUTE", "Mic mute"),
    ("KEY_PLAYPAUSE", "Play/Pause"),
    ("KEY_STOPCD", "Stop media"),
    ("KEY_NEXTSONG", "Next track"),
    ("KEY_PREVIOUSSONG", "Previous track"),
    ("KEY_BACK", "Browser back"),
    ("KEY_FORWARD", "Browser forward"),
    ("KEY_REFRESH", "Refresh"),
    ("KEY_HOMEPAGE", "Browser home"),
    ("KEY_SEARCH", "Search"),
    ("KEY_MAIL", "Mail"),
    ("KEY_CALC", "Calculator"),
    ("KEY_BRIGHTNESSDOWN", "Brightness down"),
    ("KEY_BRIGHTNESSUP", "Brightness up"),
    ("KEY_SCREENLOCK", "Screen lock"),
    ("KEY_ZOOMIN", "Zoom in"),
    ("KEY_ZOOMOUT", "Zoom out"),
    ("KEY_WWW", "Web browser"),
    ("KEY_FILE", "File manager"),
    ("KEY_CONFIG", "Settings"),
];

pub fn is_modifier(code: &str) -> bool {
    MODIFIER_ORDER.contains(&code)
}

pub fn is_mouse_button(code: &str) -> bool {
    code.starts_with("BTN_")
}

/// Human label, e.g. `KEY_LEFTCTRL` → "Left Ctrl".
pub fn key_label(code: &str) -> String {
    if let Some((_, l)) = LABELS.iter().find(|(c, _)| *c == code) {
        return (*l).to_owned();
    }
    if let Some(d) = code.strip_prefix("KEY_KP")
        && d.len() == 1
        && d.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("Numpad {d}");
    }
    if let Some(rest) = code.strip_prefix("KEY_") {
        if rest.chars().count() <= 3 {
            return rest.to_owned();
        }
        let mut c = rest.chars();
        let first = c.next().map(String::from).unwrap_or_default();
        return first + &c.as_str().to_lowercase();
    }
    if let Some(rest) = code.strip_prefix("BTN_") {
        return format!("Button {}", rest.to_lowercase());
    }
    code.to_owned()
}

/// Compact label inside a combo, e.g. "Ctrl", "Super", "A".
pub fn short_key_label(code: &str) -> String {
    match code {
        "KEY_LEFTCTRL" | "KEY_RIGHTCTRL" => "Ctrl".into(),
        "KEY_LEFTSHIFT" | "KEY_RIGHTSHIFT" => "Shift".into(),
        "KEY_LEFTALT" => "Alt".into(),
        "KEY_RIGHTALT" => "AltGr".into(),
        "KEY_LEFTMETA" | "KEY_RIGHTMETA" => "Super".into(),
        "KEY_UP" => "↑".into(),
        "KEY_DOWN" => "↓".into(),
        "KEY_LEFT" => "←".into(),
        "KEY_RIGHT" => "→".into(),
        _ => {
            let label = key_label(code);
            // "- (minus)" → "-"
            if let Some((head, tail)) = label.split_once(' ')
                && !head.is_empty()
                && tail.starts_with('(')
                && tail.ends_with(')')
            {
                return head.to_owned();
            }
            label
        }
    }
}

/// "Ctrl + Shift + T"
pub fn combo_label<S: AsRef<str>>(combo: &[S]) -> String {
    if combo.is_empty() {
        return "(none)".into();
    }
    combo
        .iter()
        .map(|c| short_key_label(c.as_ref()))
        .collect::<Vec<_>>()
        .join(" + ")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyOption {
    pub code: String,
    pub label: String,
    pub group: &'static str,
}

fn group(code: &str) -> &'static str {
    let rest = code.strip_prefix("KEY_").unwrap_or("");
    if is_mouse_button(code) {
        "Mouse buttons"
    } else if is_modifier(code) {
        "Modifiers"
    } else if rest.len() == 1 && rest.bytes().all(|b| b.is_ascii_uppercase()) {
        "Letters"
    } else if rest.len() == 1 && rest.bytes().all(|b| b.is_ascii_digit()) {
        "Digits"
    } else if rest.len() > 1
        && rest.starts_with('F')
        && rest[1..].bytes().all(|b| b.is_ascii_digit())
    {
        "Function keys"
    } else if code.starts_with("KEY_KP") || code == "KEY_NUMLOCK" {
        "Numpad"
    } else if [
        "KEY_UP",
        "KEY_DOWN",
        "KEY_LEFT",
        "KEY_RIGHT",
        "KEY_INSERT",
        "KEY_DELETE",
        "KEY_HOME",
        "KEY_END",
        "KEY_PAGEUP",
        "KEY_PAGEDOWN",
    ]
    .contains(&code)
    {
        "Navigation"
    } else {
        "Other keys"
    }
}

pub const GROUP_ORDER: [&str; 8] = [
    "Mouse buttons",
    "Modifiers",
    "Letters",
    "Digits",
    "Function keys",
    "Navigation",
    "Numpad",
    "Other keys",
];

/// Every key and button the picker offers, de-duplicated and grouped.
pub static KEY_OPTIONS: LazyLock<Vec<KeyOption>> = LazyLock::new(|| {
    let mut codes: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |c: String| {
        if seen.insert(c.clone()) {
            codes.push(c);
        }
    };
    for c in MOUSE_BUTTONS.iter().chain(MODIFIER_ORDER.iter()) {
        add((*c).to_owned());
    }
    for l in 'A'..='Z' {
        add(format!("KEY_{l}"));
    }
    for d in 0..=9 {
        add(format!("KEY_{d}"));
    }
    for f in 1..=24 {
        add(format!("KEY_F{f}"));
    }
    for d in 0..=9 {
        add(format!("KEY_KP{d}"));
    }
    for c in KEYBOARD_KEYS.iter().chain(EXTRA_KEYS) {
        add((*c).to_owned());
    }
    let mut opts: Vec<KeyOption> = codes
        .into_iter()
        .map(|code| KeyOption {
            label: key_label(&code),
            group: group(&code),
            code,
        })
        .collect();
    let rank = |g: &str| GROUP_ORDER.iter().position(|x| *x == g).unwrap_or(99);
    opts.sort_by_key(|o| rank(o.group));
    opts
});

fn well_formed(code: &str) -> bool {
    let rest = code
        .strip_prefix("KEY_")
        .or_else(|| code.strip_prefix("BTN_"));
    rest.is_some_and(|r| {
        !r.is_empty()
            && r.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    })
}

pub fn is_known_code(code: &str) -> bool {
    KEY_OPTIONS.iter().any(|o| o.code == code) || well_formed(code)
}

/// Filters the picker options by label or evdev name, case-insensitively.
pub fn search_keys(query: &str) -> Vec<&'static KeyOption> {
    let q = query.trim().to_lowercase();
    KEY_OPTIONS
        .iter()
        .filter(|o| {
            q.is_empty()
                || o.label.to_lowercase().contains(&q)
                || o.code.to_lowercase().contains(&q)
        })
        .collect()
}

// --------------------------------------------------------------- recording

/// Maps the `text` of a Slint key event to an evdev name, or `None`.
pub fn evdev_from_slint(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let named = match c {
        '\u{8}' => "KEY_BACKSPACE",
        '\t' | '\u{19}' => "KEY_TAB",
        '\n' | '\r' => "KEY_ENTER",
        '\u{1b}' => "KEY_ESC",
        '\u{7f}' => "KEY_DELETE",
        ' ' => "KEY_SPACE",
        '\u{10}' => "KEY_LEFTSHIFT",
        '\u{11}' => "KEY_LEFTCTRL",
        '\u{12}' => "KEY_LEFTALT",
        '\u{13}' => "KEY_RIGHTALT",
        '\u{14}' => "KEY_CAPSLOCK",
        '\u{15}' => "KEY_RIGHTSHIFT",
        '\u{16}' => "KEY_RIGHTCTRL",
        '\u{17}' => "KEY_LEFTMETA",
        '\u{18}' => "KEY_RIGHTMETA",
        '\u{F700}' => "KEY_UP",
        '\u{F701}' => "KEY_DOWN",
        '\u{F702}' => "KEY_LEFT",
        '\u{F703}' => "KEY_RIGHT",
        '\u{F727}' => "KEY_INSERT",
        '\u{F729}' => "KEY_HOME",
        '\u{F72B}' => "KEY_END",
        '\u{F72C}' => "KEY_PAGEUP",
        '\u{F72D}' => "KEY_PAGEDOWN",
        '\u{F72F}' => "KEY_SCROLLLOCK",
        '\u{F730}' => "KEY_PAUSE",
        '\u{F731}' => "KEY_SYSRQ",
        '\u{F735}' => "KEY_COMPOSE",
        '`' | '~' => "KEY_GRAVE",
        '-' | '_' => "KEY_MINUS",
        '=' | '+' => "KEY_EQUAL",
        '[' | '{' => "KEY_LEFTBRACE",
        ']' | '}' => "KEY_RIGHTBRACE",
        '\\' | '|' => "KEY_BACKSLASH",
        ';' | ':' => "KEY_SEMICOLON",
        '\'' | '"' => "KEY_APOSTROPHE",
        ',' | '<' => "KEY_COMMA",
        '.' | '>' => "KEY_DOT",
        '/' | '?' => "KEY_SLASH",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_owned());
    }
    // Function keys F1–F24 (U+F704…).
    let u = c as u32;
    if (0xF704..0xF704 + 24).contains(&u) {
        return Some(format!("KEY_F{}", u - 0xF704 + 1));
    }
    if c.is_ascii_alphabetic() {
        return Some(format!("KEY_{}", c.to_ascii_uppercase()));
    }
    if c.is_ascii_digit() {
        return Some(format!("KEY_{c}"));
    }
    // Shifted digits on a US layout.
    let shifted = ")!@#$%^&*(";
    shifted.find(c).map(|d| format!("KEY_{d}"))
}

// ------------------------------------------------------------------ Hyprland

fn hypr_mod(code: &str) -> Option<&'static str> {
    Some(match code {
        "KEY_LEFTCTRL" | "KEY_RIGHTCTRL" => "CTRL",
        "KEY_LEFTSHIFT" | "KEY_RIGHTSHIFT" => "SHIFT",
        "KEY_LEFTALT" => "ALT",
        "KEY_LEFTMETA" | "KEY_RIGHTMETA" => "SUPER",
        _ => return None,
    })
}

const HYPR_KEYS: &[(&str, &str)] = &[
    ("KEY_UP", "up"),
    ("KEY_DOWN", "down"),
    ("KEY_LEFT", "left"),
    ("KEY_RIGHT", "right"),
    ("KEY_SPACE", "space"),
    ("KEY_ENTER", "Return"),
    ("KEY_KPENTER", "KP_Enter"),
    ("KEY_ESC", "Escape"),
    ("KEY_TAB", "Tab"),
    ("KEY_BACKSPACE", "BackSpace"),
    ("KEY_DELETE", "Delete"),
    ("KEY_INSERT", "Insert"),
    ("KEY_HOME", "Home"),
    ("KEY_END", "End"),
    ("KEY_PAGEUP", "Prior"),
    ("KEY_PAGEDOWN", "Next"),
    ("KEY_SYSRQ", "Print"),
    ("KEY_PRINT", "Print"),
    ("KEY_MUTE", "XF86AudioMute"),
    ("KEY_VOLUMEUP", "XF86AudioRaiseVolume"),
    ("KEY_VOLUMEDOWN", "XF86AudioLowerVolume"),
    ("KEY_PLAYPAUSE", "XF86AudioPlay"),
    ("KEY_NEXTSONG", "XF86AudioNext"),
    ("KEY_PREVIOUSSONG", "XF86AudioPrev"),
    ("KEY_MICMUTE", "XF86AudioMicMute"),
    ("KEY_BRIGHTNESSUP", "XF86MonBrightnessUp"),
    ("KEY_BRIGHTNESSDOWN", "XF86MonBrightnessDown"),
];

/// Kernel codes of keys whose keysym depends on the layout; Hyprland binds
/// them as `code:<evdev + 8>`.
const EVDEV_CODES: &[(&str, u32)] = &[
    ("KEY_MINUS", 12),
    ("KEY_EQUAL", 13),
    ("KEY_LEFTBRACE", 26),
    ("KEY_RIGHTBRACE", 27),
    ("KEY_SEMICOLON", 39),
    ("KEY_APOSTROPHE", 40),
    ("KEY_GRAVE", 41),
    ("KEY_BACKSLASH", 43),
    ("KEY_COMMA", 51),
    ("KEY_DOT", 52),
    ("KEY_SLASH", 53),
    ("KEY_KPASTERISK", 55),
    ("KEY_CAPSLOCK", 58),
    ("KEY_NUMLOCK", 69),
    ("KEY_SCROLLLOCK", 70),
    ("KEY_KPMINUS", 74),
    ("KEY_KPPLUS", 78),
    ("KEY_KPDOT", 83),
    ("KEY_102ND", 86),
    ("KEY_RO", 89),
    ("KEY_HENKAN", 92),
    ("KEY_KATAKANAHIRAGANA", 93),
    ("KEY_MUHENKAN", 94),
    ("KEY_KPSLASH", 98),
    ("KEY_POWER", 116),
    ("KEY_KPEQUAL", 117),
    ("KEY_PAUSE", 119),
    ("KEY_KPCOMMA", 121),
    ("KEY_HANGEUL", 122),
    ("KEY_HANJA", 123),
    ("KEY_YEN", 124),
    ("KEY_COMPOSE", 127),
    ("KEY_AGAIN", 129),
    ("KEY_PROPS", 130),
    ("KEY_UNDO", 131),
    ("KEY_COPY", 133),
    ("KEY_OPEN", 134),
    ("KEY_PASTE", 135),
    ("KEY_FIND", 136),
    ("KEY_CUT", 137),
    ("KEY_HELP", 138),
    ("KEY_CALC", 140),
    ("KEY_SLEEP", 142),
    ("KEY_FILE", 144),
    ("KEY_WWW", 150),
    ("KEY_SCREENLOCK", 152),
    ("KEY_MAIL", 155),
    ("KEY_BACK", 158),
    ("KEY_FORWARD", 159),
    ("KEY_STOPCD", 166),
    ("KEY_CONFIG", 171),
    ("KEY_HOMEPAGE", 172),
    ("KEY_REFRESH", 173),
    ("KEY_SEARCH", 217),
    ("KEY_ZOOMIN", 418),
    ("KEY_ZOOMOUT", 419),
];

const XKB_KEYCODE_OFFSET: u32 = 8;

/// Why a combo cannot be a Hyprland bind although it has one key.
pub fn hyprland_bind_problem<S: AsRef<str>>(combo: &[S]) -> Option<&'static str> {
    combo.iter().any(|c| c.as_ref() == "KEY_RIGHTALT").then_some(
        "Right Alt is AltGr on many layouts (es, de, fr…), so it can't be used as a modifier in a Hyprland bind. Use Left Alt instead.",
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HyprKeys {
    pub mods: String,
    pub key: String,
}

/// Splits a combo into Hyprland's `MODS, key`, or `None` when it cannot be
/// bound as a keyboard shortcut.
pub fn hyprland_keys<S: AsRef<str>>(combo: &[S]) -> Option<HyprKeys> {
    if combo.iter().any(|c| is_mouse_button(c.as_ref())) || hyprland_bind_problem(combo).is_some() {
        return None;
    }
    let mut mods: Vec<&str> = Vec::new();
    let mut keys: Vec<&str> = Vec::new();
    for c in combo {
        let c = c.as_ref();
        match hypr_mod(c) {
            Some(m) => {
                if !mods.contains(&m) {
                    mods.push(m);
                }
            }
            None => keys.push(c),
        }
    }
    let [only] = keys.as_slice() else {
        return None;
    };
    let order = ["SUPER", "CTRL", "ALT", "SHIFT"];
    mods.sort_by_key(|m| order.iter().position(|o| o == m));
    Some(HyprKeys {
        mods: mods.join(" "),
        key: hyprland_key_name(only),
    })
}

pub fn hyprland_key_name(code: &str) -> String {
    if let Some((_, k)) = HYPR_KEYS.iter().find(|(c, _)| *c == code) {
        return (*k).to_owned();
    }
    if let Some(d) = code.strip_prefix("KEY_KP")
        && d.len() == 1
        && d.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("KP_{d}");
    }
    let rest = code.strip_prefix("KEY_").unwrap_or(code);
    let fkey =
        rest.len() > 1 && rest.starts_with('F') && rest[1..].bytes().all(|b| b.is_ascii_digit());
    let single = rest.len() == 1
        && rest
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    if fkey || single {
        return rest.to_owned();
    }
    if let Some((_, n)) = EVDEV_CODES.iter().find(|(c, _)| *c == code) {
        return format!("code:{}", n + XKB_KEYCODE_OFFSET);
    }
    rest.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slint_key_text_to_evdev() {
        for (text, evdev) in [
            ("a", "KEY_A"),
            ("Z", "KEY_Z"),
            ("0", "KEY_0"),
            ("7", "KEY_7"),
            ("\u{F704}", "KEY_F1"),
            ("\u{F71B}", "KEY_F24"),
            ("\u{1b}", "KEY_ESC"),
            ("`", "KEY_GRAVE"),
            ("[", "KEY_LEFTBRACE"),
            ("'", "KEY_APOSTROPHE"),
            (".", "KEY_DOT"),
            (" ", "KEY_SPACE"),
            ("\u{11}", "KEY_LEFTCTRL"),
            ("\u{16}", "KEY_RIGHTCTRL"),
            ("\u{13}", "KEY_RIGHTALT"),
            ("\u{17}", "KEY_LEFTMETA"),
            ("\u{F735}", "KEY_COMPOSE"),
            ("\u{F731}", "KEY_SYSRQ"),
            ("\u{F703}", "KEY_RIGHT"),
            ("\u{F72D}", "KEY_PAGEDOWN"),
            ("!", "KEY_1"),
            ("\n", "KEY_ENTER"),
        ] {
            assert_eq!(evdev_from_slint(text).as_deref(), Some(evdev), "{text:?}");
        }
        assert_eq!(evdev_from_slint(""), None);
        assert_eq!(evdev_from_slint("ñ"), None);
        assert_eq!(evdev_from_slint("ab"), None);
    }

    #[test]
    fn labels_keys_and_buttons() {
        assert_eq!(key_label("KEY_A"), "A");
        assert_eq!(key_label("KEY_F12"), "F12");
        assert_eq!(key_label("KEY_LEFTCTRL"), "Left Ctrl");
        assert_eq!(key_label("KEY_KP3"), "Numpad 3");
        assert_eq!(key_label("BTN_SIDE"), "Side button (back)");
        assert_eq!(key_label("KEY_CAPSLOCK"), "Caps Lock");
        assert_eq!(key_label("KEY_PROPS"), "Props");
        assert_eq!(key_label("BTN_GEAR_UP"), "Button gear_up");
    }

    #[test]
    fn joins_combos_with_short_labels() {
        assert_eq!(
            combo_label(&["KEY_LEFTCTRL", "KEY_LEFTSHIFT", "KEY_T"]),
            "Ctrl + Shift + T"
        );
        assert_eq!(combo_label(&["KEY_LEFTMETA", "KEY_RIGHT"]), "Super + →");
        assert_eq!(combo_label(&["KEY_MINUS"]), "-");
        assert_eq!(combo_label::<&str>(&[]), "(none)");
    }

    #[test]
    fn picker_offers_buttons_and_keys_without_duplicates() {
        let codes: Vec<&str> = KEY_OPTIONS.iter().map(|o| o.code.as_str()).collect();
        let set: BTreeSet<_> = codes.iter().collect();
        assert_eq!(set.len(), codes.len());
        for c in ["BTN_MIDDLE", "KEY_F20", "KEY_BRIGHTNESSUP"] {
            assert!(codes.contains(&c), "{c}");
        }
        assert_eq!(KEY_OPTIONS[0].group, "Mouse buttons");
        for o in KEY_OPTIONS.iter() {
            assert!(well_formed(&o.code), "{}", o.code);
        }
    }

    #[test]
    fn searches_by_label_and_name() {
        let codes = |q: &str| {
            search_keys(q)
                .iter()
                .map(|o| o.code.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(codes("caps"), ["KEY_CAPSLOCK"]);
        assert_eq!(codes("key_kpenter"), ["KEY_KPENTER"]);
        assert!(codes("middle").contains(&"BTN_MIDDLE".to_owned()));
        assert_eq!(search_keys("  ").len(), KEY_OPTIONS.len());
        assert!(is_known_code("KEY_F23"));
        assert!(is_known_code("BTN_TRIGGER_HAPPY1"));
        assert!(!is_known_code("key_a"));
        assert!(!is_known_code("KEY_"));
    }

    #[test]
    fn hyprland_splits_modifiers_and_key() {
        let k = |c: &[&str]| hyprland_keys(c).map(|h| (h.mods, h.key));
        assert_eq!(
            k(&["KEY_LEFTCTRL", "KEY_LEFTMETA", "KEY_RIGHT"]),
            Some(("SUPER CTRL".into(), "right".into()))
        );
        assert_eq!(
            k(&["KEY_RIGHTSHIFT", "KEY_LEFTALT", "KEY_F5"]),
            Some(("ALT SHIFT".into(), "F5".into()))
        );
        assert_eq!(k(&["KEY_F13"]), Some((String::new(), "F13".into())));
        assert_eq!(k(&["KEY_LEFTMETA", "KEY_ENTER"]).unwrap().1, "Return");
        assert_eq!(k(&["KEY_LEFTMETA", "KEY_KP1"]).unwrap().1, "KP_1");
    }

    #[test]
    fn hyprland_binds_layout_keys_by_keycode() {
        let key = |c: &str| hyprland_keys(&["KEY_LEFTMETA", c]).unwrap().key;
        assert_eq!(key("KEY_SEMICOLON"), "code:47");
        assert_eq!(key("KEY_MINUS"), "code:20");
        assert_eq!(key("KEY_SLASH"), "code:61");
        assert_eq!(key("KEY_APOSTROPHE"), "code:48");
        assert_eq!(key("KEY_102ND"), "code:94");
        assert_eq!(key("KEY_CAPSLOCK"), "code:66");
        assert_eq!(key("KEY_1"), "1");
        assert_eq!(key("KEY_TAB"), "Tab");
    }

    #[test]
    fn hyprland_never_treats_right_alt_as_alt() {
        assert_eq!(hyprland_keys(&["KEY_RIGHTALT", "KEY_F1"]), None);
        assert!(
            hyprland_bind_problem(&["KEY_RIGHTALT", "KEY_F1"])
                .unwrap()
                .contains("AltGr")
        );
        assert_eq!(
            hyprland_keys(&["KEY_LEFTALT", "KEY_F1"]),
            Some(HyprKeys {
                mods: "ALT".into(),
                key: "F1".into()
            })
        );
        assert_eq!(hyprland_bind_problem(&["KEY_LEFTALT", "KEY_F1"]), None);
    }

    #[test]
    fn hyprland_refuses_unbindable_combos() {
        assert_eq!(hyprland_keys::<&str>(&[]), None);
        assert_eq!(hyprland_keys(&["KEY_LEFTCTRL"]), None);
        assert_eq!(hyprland_keys(&["KEY_A", "KEY_B"]), None);
        assert_eq!(hyprland_keys(&["KEY_LEFTCTRL", "BTN_LEFT"]), None);
    }
}
