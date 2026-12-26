// SPDX-License-Identifier: GPL-3.0-or-later
//! Typing text through evdev keycodes: which physical key (and modifier)
//! produces each character on the user's keyboard layout.
//!
//! input-remapper only emits keycodes; the compositor applies the layout.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Timeout for `hyprctl` / `localectl`.
pub const LAYOUT_CMD_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Us,
    Es,
}

impl Layout {
    /// From an xkb layout list such as `es` or `es,us` (first entry wins).
    pub fn from_xkb(layout: &str) -> Option<Self> {
        match layout.split(',').next()?.trim() {
            "us" => Some(Self::Us),
            "es" => Some(Self::Es),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Us => "us",
            Self::Es => "es",
        }
    }
}

/// Modifier held while tapping a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mod {
    None,
    Shift,
    AltGr,
}

impl Mod {
    pub fn key(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Shift => Some("KEY_LEFTSHIFT"),
            Self::AltGr => Some("KEY_RIGHTALT"),
        }
    }
}

/// One key tap, possibly with a modifier.
pub type Stroke = (Mod, &'static str);

fn letter(c: char) -> Option<&'static str> {
    const LETTERS: [&str; 26] = [
        "KEY_A", "KEY_B", "KEY_C", "KEY_D", "KEY_E", "KEY_F", "KEY_G", "KEY_H", "KEY_I", "KEY_J",
        "KEY_K", "KEY_L", "KEY_M", "KEY_N", "KEY_O", "KEY_P", "KEY_Q", "KEY_R", "KEY_S", "KEY_T",
        "KEY_U", "KEY_V", "KEY_W", "KEY_X", "KEY_Y", "KEY_Z",
    ];
    let i = (c.to_ascii_lowercase() as u32).checked_sub('a' as u32)?;
    LETTERS.get(i as usize).copied()
}

fn digit(c: char) -> Option<&'static str> {
    const DIGITS: [&str; 10] = [
        "KEY_0", "KEY_1", "KEY_2", "KEY_3", "KEY_4", "KEY_5", "KEY_6", "KEY_7", "KEY_8", "KEY_9",
    ];
    DIGITS.get(c.to_digit(10)? as usize).copied()
}

fn common(c: char) -> Option<Vec<Stroke>> {
    use Mod::*;
    let s = match c {
        ' ' => (None, "KEY_SPACE"),
        '\n' => (None, "KEY_ENTER"),
        '\t' => (None, "KEY_TAB"),
        'a'..='z' => (None, letter(c)?),
        'A'..='Z' => (Shift, letter(c)?),
        '0'..='9' => (None, digit(c)?),
        _ => return Option::None,
    };
    Some(vec![s])
}

fn us(c: char) -> Option<Vec<Stroke>> {
    use Mod::*;
    let s = match c {
        '`' => (None, "KEY_GRAVE"),
        '~' => (Shift, "KEY_GRAVE"),
        '!' => (Shift, "KEY_1"),
        '@' => (Shift, "KEY_2"),
        '#' => (Shift, "KEY_3"),
        '$' => (Shift, "KEY_4"),
        '%' => (Shift, "KEY_5"),
        '^' => (Shift, "KEY_6"),
        '&' => (Shift, "KEY_7"),
        '*' => (Shift, "KEY_8"),
        '(' => (Shift, "KEY_9"),
        ')' => (Shift, "KEY_0"),
        '-' => (None, "KEY_MINUS"),
        '_' => (Shift, "KEY_MINUS"),
        '=' => (None, "KEY_EQUAL"),
        '+' => (Shift, "KEY_EQUAL"),
        '[' => (None, "KEY_LEFTBRACE"),
        '{' => (Shift, "KEY_LEFTBRACE"),
        ']' => (None, "KEY_RIGHTBRACE"),
        '}' => (Shift, "KEY_RIGHTBRACE"),
        '\\' => (None, "KEY_BACKSLASH"),
        '|' => (Shift, "KEY_BACKSLASH"),
        ';' => (None, "KEY_SEMICOLON"),
        ':' => (Shift, "KEY_SEMICOLON"),
        '\'' => (None, "KEY_APOSTROPHE"),
        '"' => (Shift, "KEY_APOSTROPHE"),
        ',' => (None, "KEY_COMMA"),
        '<' => (Shift, "KEY_COMMA"),
        '.' => (None, "KEY_DOT"),
        '>' => (Shift, "KEY_DOT"),
        '/' => (None, "KEY_SLASH"),
        '?' => (Shift, "KEY_SLASH"),
        _ => return common(c),
    };
    Some(vec![s])
}

/// Spanish (`es`, also `es(winkeys)`), per xkb `symbols/es` + `latin(type4)`.
fn es(c: char) -> Option<Vec<Stroke>> {
    use Mod::*;
    const ACUTE: Stroke = (None, "KEY_APOSTROPHE"); // dead_acute
    const DIAERESIS: Stroke = (Shift, "KEY_APOSTROPHE"); // dead_diaeresis
    const GRAVE: Stroke = (None, "KEY_LEFTBRACE"); // dead_grave
    const CIRCUMFLEX: Stroke = (Shift, "KEY_LEFTBRACE"); // dead_circumflex
    const SPACE: Stroke = (None, "KEY_SPACE");
    // Dead key + base letter.
    let dead = |d: Stroke, base: char| -> Option<Vec<Stroke>> {
        let l = letter(base)?;
        let m = if base.is_uppercase() { Shift } else { None };
        Some(vec![d, (m, l)])
    };
    let s = match c {
        'º' => (None, "KEY_GRAVE"),
        'ª' => (Shift, "KEY_GRAVE"),
        '\\' => (AltGr, "KEY_GRAVE"),
        '!' => (Shift, "KEY_1"),
        '|' => (AltGr, "KEY_1"),
        '"' => (Shift, "KEY_2"),
        '@' => (AltGr, "KEY_2"),
        '·' => (Shift, "KEY_3"),
        '#' => (AltGr, "KEY_3"),
        '$' => (Shift, "KEY_4"),
        '~' => (AltGr, "KEY_4"),
        '%' => (Shift, "KEY_5"),
        '&' => (Shift, "KEY_6"),
        '¬' => (AltGr, "KEY_6"),
        '/' => (Shift, "KEY_7"),
        '(' => (Shift, "KEY_8"),
        ')' => (Shift, "KEY_9"),
        '=' => (Shift, "KEY_0"),
        '\'' => (None, "KEY_MINUS"),
        '?' => (Shift, "KEY_MINUS"),
        '¡' => (None, "KEY_EQUAL"),
        '¿' => (Shift, "KEY_EQUAL"),
        '€' => (AltGr, "KEY_E"),
        '+' => (None, "KEY_RIGHTBRACE"),
        '*' => (Shift, "KEY_RIGHTBRACE"),
        '[' => (AltGr, "KEY_LEFTBRACE"),
        ']' => (AltGr, "KEY_RIGHTBRACE"),
        'ñ' => (None, "KEY_SEMICOLON"),
        'Ñ' => (Shift, "KEY_SEMICOLON"),
        '{' => (AltGr, "KEY_APOSTROPHE"),
        'ç' => (None, "KEY_BACKSLASH"),
        'Ç' => (Shift, "KEY_BACKSLASH"),
        '}' => (AltGr, "KEY_BACKSLASH"),
        '<' => (None, "KEY_102ND"),
        '>' => (Shift, "KEY_102ND"),
        ',' => (None, "KEY_COMMA"),
        ';' => (Shift, "KEY_COMMA"),
        '.' => (None, "KEY_DOT"),
        ':' => (Shift, "KEY_DOT"),
        '-' => (None, "KEY_SLASH"),
        '_' => (Shift, "KEY_SLASH"),
        // Dead keys typed on their own (Compose, as `xkbcli how-to-type`
        // lists them): `´`/`¨` need the dead key twice, because dead key +
        // space gives `'`/`"`; `` ` ``/`^` take dead key + space.
        '´' => return Some(vec![ACUTE, ACUTE]),
        '¨' => return Some(vec![DIAERESIS, DIAERESIS]),
        '`' => return Some(vec![GRAVE, SPACE]),
        '^' => return Some(vec![CIRCUMFLEX, SPACE]),
        'á' | 'é' | 'í' | 'ó' | 'ú' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' => {
            return dead(ACUTE, base_letter(c)?);
        }
        'à' | 'è' | 'ì' | 'ò' | 'ù' | 'À' | 'È' | 'Ì' | 'Ò' | 'Ù' => {
            return dead(GRAVE, base_letter(c)?);
        }
        'â' | 'ê' | 'î' | 'ô' | 'û' | 'Â' | 'Ê' | 'Î' | 'Ô' | 'Û' => {
            return dead(CIRCUMFLEX, base_letter(c)?);
        }
        'ä' | 'ë' | 'ï' | 'ö' | 'ü' | 'Ä' | 'Ë' | 'Ï' | 'Ö' | 'Ü' => {
            return dead(DIAERESIS, base_letter(c)?);
        }
        _ => return common(c),
    };
    Some(vec![s])
}

fn base_letter(c: char) -> Option<char> {
    let lower = c.to_lowercase().next()?;
    let base = match lower {
        'á' | 'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        _ => return None,
    };
    Some(if c.is_uppercase() {
        base.to_ascii_uppercase()
    } else {
        base
    })
}

/// Key strokes that type `c` on `layout`, or `None` if it cannot be typed.
pub fn strokes(layout: Layout, c: char) -> Option<Vec<Stroke>> {
    match layout {
        Layout::Us => us(c),
        Layout::Es => es(c),
    }
}

// ------------------------------------------------------------- detection

fn run(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = std::io::Read::read_to_string(&mut stdout, &mut buf);
        buf
    });
    let deadline = Instant::now() + LAYOUT_CMD_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return None,
        }
    }
    reader.join().ok()
}

/// The xkb layout of Hyprland's main keyboard from `hyprctl -j devices`.
pub fn parse_hyprctl_devices(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let kbs = v.get("keyboards")?.as_array()?;
    let main = kbs
        .iter()
        .find(|k| k.get("main").and_then(|m| m.as_bool()) == Some(true))
        .or_else(|| kbs.first())?;
    main.get("layout")?
        .as_str()
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

/// `X11 Layout:` from `localectl status`.
pub fn parse_localectl(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == "X11 Layout")
            .then(|| v.trim().to_owned())
            .filter(|s| !s.is_empty())
    })
}

/// The user's xkb layout string: Hyprland first, then `localectl`.
/// Blocking (runs short commands with a timeout).
pub fn detect_xkb_layout() -> Option<String> {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
        && let Some(l) = run("hyprctl", &["-j", "devices"])
            .as_deref()
            .and_then(parse_hyprctl_devices)
    {
        return Some(l);
    }
    run("localectl", &["status"])
        .as_deref()
        .and_then(parse_localectl)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_names() {
        assert_eq!(Layout::from_xkb("es"), Some(Layout::Es));
        assert_eq!(Layout::from_xkb("es,us"), Some(Layout::Es));
        assert_eq!(Layout::from_xkb(" us "), Some(Layout::Us));
        assert_eq!(Layout::from_xkb("de"), None);
    }

    #[test]
    fn es_strokes() {
        use Mod::*;
        assert_eq!(strokes(Layout::Es, '@'), Some(vec![(AltGr, "KEY_2")]));
        assert_eq!(
            strokes(Layout::Es, 'ñ'),
            Some(vec![(None, "KEY_SEMICOLON")])
        );
        assert_eq!(strokes(Layout::Es, 'Q'), Some(vec![(Shift, "KEY_Q")]));
        assert_eq!(strokes(Layout::Es, '-'), Some(vec![(None, "KEY_SLASH")]));
        assert_eq!(
            strokes(Layout::Es, 'á'),
            Some(vec![(None, "KEY_APOSTROPHE"), (None, "KEY_A")])
        );
        assert_eq!(
            strokes(Layout::Es, 'Ü'),
            Some(vec![(Shift, "KEY_APOSTROPHE"), (Shift, "KEY_U")])
        );
        assert_eq!(strokes(Layout::Es, '€'), Some(vec![(AltGr, "KEY_E")]));
        assert_eq!(strokes(Layout::Es, '日'), Option::None);
        assert_eq!(strokes(Layout::Us, 'ñ'), Option::None);
        assert_eq!(strokes(Layout::Us, '@'), Some(vec![(Shift, "KEY_2")]));
    }

    #[test]
    fn every_ascii_printable_is_typeable() {
        for layout in [Layout::Us, Layout::Es] {
            for b in 0x20u8..0x7f {
                let c = b as char;
                assert!(strokes(layout, c).is_some(), "{c:?} on {layout:?}");
            }
        }
    }

    #[test]
    fn layout_detection_parsers() {
        let hypr = r#"{"keyboards":[{"name":"a","layout":"us","main":false},
            {"name":"b","layout":"es","variant":"winkeys","main":true}]}"#;
        assert_eq!(parse_hyprctl_devices(hypr).as_deref(), Some("es"));
        assert_eq!(
            parse_hyprctl_devices(r#"{"keyboards":[{"layout":"us"}]}"#).as_deref(),
            Some("us")
        );
        assert_eq!(parse_hyprctl_devices("nope"), Option::None);
        let loc = "System Locale: LANG=es_ES.UTF-8\n    VC Keymap: es\n   X11 Layout: es\n";
        assert_eq!(parse_localectl(loc).as_deref(), Some("es"));
        assert_eq!(parse_localectl("X11 Layout: \n"), Option::None);
    }
}
