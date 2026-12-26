// SPDX-License-Identifier: GPL-3.0-or-later
//! `RemapProfile` → input-remapper 2.2.1 preset (a JSON array of mappings,
//! `configs/mapping.py`), using only `KEY_*`/`BTN_*` symbols.
//!
//! Output forms (verified against the 2.2.1 parser, `macros/parse.py`):
//! - one key: the plain symbol, `"KEY_X"`;
//! - a combination: `"KEY_LEFTCTRL + KEY_C"`, which 2.2.1 rewrites to
//!   `hold_keys(...)` (held while the input is held);
//! - inside macros a combination is `modify(KEY_LEFTCTRL, key(KEY_C))`;
//! - a gesture: `gesture(threshold=N, up=…, down=…, left=…, right=…, click=…)`
//!   (TuxRazer's patched input-remapper), directions omitted when `Nothing`.

use crate::codes::{self, EV_KEY, OutputClass};
use crate::devices::DeviceNodes;
use crate::layout::{Layout, strokes};
use crate::validate::{check_macro_tasks, macro_task_count};
use serde::Serialize;
use tuxrazer_core::remap::*;
use tuxrazer_core::{ErrorKind, TuxError, TuxResult};

/// `key()` pause used for macros and gestures (input-remapper's readme
/// suggests 10 ms; its code default is 0).
pub const MACRO_KEY_SLEEP_MS: u32 = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InputConfig {
    #[serde(rename = "type")]
    pub ev_type: u16,
    pub code: u16,
    pub origin_hash: String,
}

fn is_true(b: &bool) -> bool {
    *b
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// One preset mapping, serialized like `mapping.dict(exclude_defaults=True)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PresetMapping {
    pub input_combination: Vec<InputConfig>,
    pub target_uinput: &'static str,
    pub output_symbol: String,
    pub name: String,
    pub mapping_type: &'static str,
    #[serde(skip_serializing_if = "is_true")]
    pub release_combination_keys: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub macro_key_sleep_ms: u32,
}

#[derive(Debug, Default, Clone, Copy)]
struct Targets {
    keyboard: bool,
    mouse: bool,
}

impl Targets {
    fn add(&mut self, name: &str) {
        match codes::output_class(name) {
            Some(OutputClass::Keyboard) => self.keyboard = true,
            Some(OutputClass::Mouse) => self.mouse = true,
            None => {}
        }
    }

    fn uinput(self, fallback: &'static str) -> &'static str {
        match (self.keyboard, self.mouse) {
            (true, true) => "keyboard + mouse",
            (false, true) => "mouse",
            (true, false) => "keyboard",
            (false, false) => fallback,
        }
    }
}

fn invalid(msg: impl Into<String>) -> TuxError {
    TuxError::new(ErrorKind::Invalid, msg)
}

/// `[A, B, C]` → `modify(A, modify(B, key(C)))`.
pub fn combo_macro(combo: &[String]) -> String {
    match combo.split_last() {
        None => String::new(),
        Some((last, mods)) => {
            let mut s = format!("key({last})");
            for m in mods.iter().rev() {
                s = format!("modify({m}, {s})");
            }
            s
        }
    }
}

/// Expands text into a macro of key taps for `layout`, e.g. `"@"` on `es`
/// → `modify(KEY_RIGHTALT, key(KEY_2))`.
pub fn expand_text(text: &str, layout: Option<Layout>) -> TuxResult<String> {
    Ok(text_macro(text, layout, &mut Targets::default())?.join("."))
}

fn text_macro(text: &str, layout: Option<Layout>, t: &mut Targets) -> TuxResult<Vec<String>> {
    let layout = layout.ok_or_else(|| {
        TuxError::new(
            ErrorKind::Unsupported,
            "Typing text needs a Spanish (es) or US (us) keyboard layout",
        )
    })?;
    let mut out = Vec::new();
    for c in text.chars() {
        let s = strokes(layout, c).ok_or_else(|| {
            invalid(format!(
                "The character {c:?} cannot be typed with the {} layout",
                layout.name()
            ))
        })?;
        t.keyboard = true;
        for (m, k) in s {
            out.push(match m.key() {
                Some(m) => format!("modify({m}, key({k}))"),
                None => format!("key({k})"),
            });
        }
    }
    Ok(out)
}

fn gesture_part(a: &GestureAction, button: &str, t: &mut Targets) -> Option<String> {
    match a {
        GestureAction::Nothing => None,
        GestureAction::Original => {
            t.add(button);
            Some(format!("key({button})"))
        }
        GestureAction::Keys { combo } => {
            combo.iter().for_each(|k| t.add(k));
            Some(combo_macro(combo))
        }
    }
}

/// `gesture(...)` symbol for a gesture bound to `button`.
fn gesture_symbol(g: &Gesture, button: &str, t: &mut Targets) -> String {
    let mut s = format!("gesture(threshold={}", g.threshold);
    for (name, a) in [
        ("up", &g.up),
        ("down", &g.down),
        ("left", &g.left),
        ("right", &g.right),
        ("click", &g.click),
    ] {
        if let Some(m) = gesture_part(a, button, t) {
            s.push_str(&format!(", {name}={m}"));
        }
    }
    s.push(')');
    s
}

/// Output symbol, target and macro settings of one binding.
struct Output {
    symbol: String,
    target: &'static str,
    release_combination_keys: bool,
    macro_key_sleep_ms: u32,
}

fn output(b: &Binding, input_kind: InputKind, layout: Option<Layout>) -> TuxResult<Output> {
    let fallback = match input_kind {
        InputKind::MouseButton => "mouse",
        InputKind::Key => "keyboard",
    };
    let mut t = Targets::default();
    let (symbol, release, sleep) = match &b.action {
        RemapAction::Disable => ("disable".to_owned(), true, 0),
        RemapAction::Keys { combo } => {
            combo.iter().for_each(|k| t.add(k));
            (combo.join(" + "), true, 0)
        }
        RemapAction::Macro { steps } => {
            let mut parts = Vec::new();
            for s in steps {
                match s {
                    MacroStep::Keys { combo } => {
                        combo.iter().for_each(|k| t.add(k));
                        parts.push(combo_macro(combo));
                    }
                    MacroStep::WaitMs { ms } => parts.push(format!("wait({ms})")),
                    MacroStep::Text { text } => parts.extend(text_macro(text, layout, &mut t)?),
                }
            }
            let symbol = parts.join(".");
            check_macro_tasks(macro_task_count(&symbol))?;
            (symbol, true, MACRO_KEY_SLEEP_MS)
        }
        RemapAction::Gesture { gesture } => (
            gesture_symbol(gesture, &b.input, &mut t),
            false,
            MACRO_KEY_SLEEP_MS,
        ),
    };
    let target = if matches!(b.action, RemapAction::Disable) {
        fallback
    } else {
        t.uinput("keyboard")
    };
    Ok(Output {
        symbol,
        target,
        release_combination_keys: release,
        macro_key_sleep_ms: sleep,
    })
}

/// Compiles `profile` for `dev`. Each binding yields one mapping per evdev
/// node that advertises its input (only the reporting node for driver-mode
/// inputs, [`DeviceNodes::nodes_for`]), each with that node's `origin_hash`.
/// The profile must already be validated against `dev.inputs`.
pub fn compile(
    profile: &RemapProfile,
    dev: &DeviceNodes,
    layout: Option<Layout>,
) -> TuxResult<Vec<PresetMapping>> {
    let mut out = Vec::new();
    for b in &profile.bindings {
        let input = dev
            .input(&b.input)
            .ok_or_else(|| invalid(format!("This device has no input '{}'", b.input)))?;
        let code = codes::code(&b.input)
            .ok_or_else(|| invalid(format!("'{}' is not a key or button name", b.input)))?;
        let o = output(b, input.kind, layout)
            .map_err(|e| TuxError::new(e.kind, format!("{}: {}", input.label, e.message)))?;
        for (i, node) in dev.nodes_for(input, code).enumerate() {
            let name = if i == 0 {
                format!("TuxRazer: {}", input.label)
            } else {
                format!("TuxRazer: {} #{}", input.label, i + 1)
            };
            out.push(PresetMapping {
                input_combination: vec![InputConfig {
                    ev_type: EV_KEY,
                    code,
                    origin_hash: node.device_hash(),
                }],
                target_uinput: o.target,
                output_symbol: o.symbol.clone(),
                name,
                mapping_type: "key_macro",
                release_combination_keys: o.release_combination_keys,
                macro_key_sleep_ms: o.macro_key_sleep_ms,
            });
        }
    }
    Ok(out)
}

/// The preset file contents (pretty JSON, like input-remapper writes).
pub fn preset_json(mappings: &[PresetMapping]) -> String {
    serde_json::to_string_pretty(mappings).unwrap_or_else(|_| "[]".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos_in_macros_nest() {
        assert_eq!(combo_macro(&["KEY_A".into()]), "key(KEY_A)");
        assert_eq!(
            combo_macro(&[
                "KEY_LEFTCTRL".into(),
                "KEY_LEFTSHIFT".into(),
                "KEY_T".into()
            ]),
            "modify(KEY_LEFTCTRL, modify(KEY_LEFTSHIFT, key(KEY_T)))"
        );
    }
}
