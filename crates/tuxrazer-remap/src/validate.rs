// SPDX-License-Identifier: GPL-3.0-or-later
//! Remap profile validation: structure (always) and inputs against the
//! device's real inputs (when the device is known).

use crate::codes;
use std::collections::BTreeSet;
use tuxrazer_core::remap::*;
use tuxrazer_core::validate::{validate_device_id, validate_id};
use tuxrazer_core::{ErrorKind, TuxError, TuxResult};

pub const MAX_NAME_LEN: usize = 128;
pub const MAX_BINDINGS: usize = 256;
pub const MAX_COMBO_KEYS: usize = 6;
pub const MAX_MACRO_STEPS: usize = 200;
pub const MAX_WAIT_MS: u32 = 10_000;
pub const MAX_TEXT_CHARS: usize = 500;
pub const MIN_GESTURE_THRESHOLD: u32 = 10;
pub const MAX_GESTURE_THRESHOLD: u32 = 1000;

fn invalid(msg: impl Into<String>) -> TuxError {
    TuxError::new(ErrorKind::Invalid, msg)
}

pub fn validate_remap_id(id: &str) -> TuxResult<()> {
    validate_id("Remap profile id", id)
}

/// An input code: any `KEY_*`/`BTN_*` evdev name.
pub fn check_input_code(code: &str) -> TuxResult<()> {
    if (code.starts_with("KEY_") || code.starts_with("BTN_")) && codes::code(code).is_some() {
        Ok(())
    } else {
        Err(invalid(format!("'{code}' is not a key or button name")))
    }
}

/// A key combination input-remapper's keyboard/mouse uinputs can emit.
pub fn check_combo(combo: &KeyCombo) -> TuxResult<()> {
    if combo.is_empty() || combo.len() > MAX_COMBO_KEYS {
        return Err(invalid(format!(
            "A key combination needs 1–{MAX_COMBO_KEYS} keys"
        )));
    }
    let mut seen = BTreeSet::new();
    for k in combo {
        if codes::output_class(k).is_none() {
            return Err(invalid(format!("'{k}' cannot be sent as output")));
        }
        if !seen.insert(k) {
            return Err(invalid(format!("'{k}' appears twice in a key combination")));
        }
    }
    Ok(())
}

fn check_gesture_action(a: &GestureAction) -> TuxResult<()> {
    match a {
        GestureAction::Keys { combo } => check_combo(combo),
        GestureAction::Original | GestureAction::Nothing => Ok(()),
    }
}

fn check_action(action: &RemapAction) -> TuxResult<()> {
    match action {
        RemapAction::Keys { combo } => check_combo(combo),
        RemapAction::Disable => Ok(()),
        RemapAction::Macro { steps } => {
            if steps.is_empty() || steps.len() > MAX_MACRO_STEPS {
                return Err(invalid(format!(
                    "A macro needs 1–{MAX_MACRO_STEPS} steps"
                )));
            }
            for s in steps {
                match s {
                    MacroStep::Keys { combo } => check_combo(combo)?,
                    MacroStep::WaitMs { ms } => {
                        if *ms == 0 || *ms > MAX_WAIT_MS {
                            return Err(invalid(format!(
                                "A macro wait must be 1–{MAX_WAIT_MS} ms"
                            )));
                        }
                    }
                    MacroStep::Text { text } => {
                        let n = text.chars().count();
                        if n == 0 || n > MAX_TEXT_CHARS {
                            return Err(invalid(format!(
                                "Macro text must be 1–{MAX_TEXT_CHARS} characters"
                            )));
                        }
                    }
                }
            }
            Ok(())
        }
        RemapAction::Gesture { gesture } => {
            let g = gesture;
            if !(MIN_GESTURE_THRESHOLD..=MAX_GESTURE_THRESHOLD).contains(&g.threshold) {
                return Err(invalid(format!(
                    "The gesture threshold must be {MIN_GESTURE_THRESHOLD}–{MAX_GESTURE_THRESHOLD}"
                )));
            }
            for a in [&g.up, &g.down, &g.left, &g.right, &g.click] {
                check_gesture_action(a)?;
            }
            Ok(())
        }
    }
}

/// Device-independent checks, done on save and on load.
pub fn check_profile(p: &RemapProfile) -> TuxResult<()> {
    validate_remap_id(&p.id)?;
    if p.schema_version != REMAP_SCHEMA_VERSION {
        return Err(invalid(format!(
            "Remap profile schema version must be {REMAP_SCHEMA_VERSION}"
        )));
    }
    let name = p.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_LEN {
        return Err(invalid(format!(
            "Remap profile name must be 1–{MAX_NAME_LEN} characters"
        )));
    }
    validate_device_id(&p.device_id)?;
    if p.bindings.len() > MAX_BINDINGS {
        return Err(invalid(format!(
            "A remap profile can hold at most {MAX_BINDINGS} bindings"
        )));
    }
    let mut inputs = BTreeSet::new();
    for b in &p.bindings {
        check_input_code(&b.input)?;
        if !inputs.insert(b.input.as_str()) {
            return Err(invalid(format!("'{}' is bound more than once", b.input)));
        }
        check_action(&b.action)
            .map_err(|e| TuxError::new(e.kind, format!("{}: {}", b.input, e.message)))?;
    }
    Ok(())
}

/// Full validation against the device's real inputs.
pub fn validate_profile(p: &RemapProfile, inputs: &[RemapInput]) -> TuxResult<()> {
    check_profile(p)?;
    for b in &p.bindings {
        let Some(input) = inputs.iter().find(|i| i.code == b.input) else {
            return Err(invalid(format!(
                "This device has no input '{}'",
                b.input
            )));
        };
        if matches!(b.action, RemapAction::Gesture { .. }) && !input.gesture_capable {
            return Err(invalid(format!(
                "'{}' cannot be used as a gesture button",
                input.label
            )));
        }
    }
    Ok(())
}

pub fn has_gestures(p: &RemapProfile) -> bool {
    p.bindings
        .iter()
        .any(|b| matches!(b.action, RemapAction::Gesture { .. }))
}
