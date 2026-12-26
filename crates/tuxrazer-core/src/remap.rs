//! Button/key remapping contract. Owned by the lead; changes require review.
//!
//! TuxRazer stays unprivileged: remaps are compiled to input-remapper presets
//! and applied by input-remapper's daemon. Input and output codes are Linux
//! evdev names (`BTN_SIDE`, `KEY_LEFTCTRL`, ...), never layout-dependent
//! symbols.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::types::DeviceId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const REMAP_SCHEMA_VERSION: u32 = 1;
/// Default net displacement (relative-axis counts) that triggers a gesture,
/// matching MacRazer's 50-point threshold.
pub const DEFAULT_GESTURE_THRESHOLD: u32 = 50;

/// An evdev code name, e.g. `"BTN_SIDE"` or `"KEY_CAPSLOCK"`.
pub type EvCode = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum InputKind {
    MouseButton,
    Key,
}

/// A remappable input the device really reports (from its evdev
/// capabilities, read unprivileged from sysfs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemapInput {
    pub code: EvCode,
    pub kind: InputKind,
    /// Human label, e.g. "Side button (back)".
    pub label: String,
    /// Left/right mouse buttons cannot be gesture buttons (as in MacRazer).
    pub gesture_capable: bool,
    /// The device reports this input only in driver mode (the Cobra
    /// HyperSpeed's DPI button through TuxRazer's patched OpenRazer
    /// driver). Applying a profile that binds it switches the device to
    /// driver mode, where its firmware stops cycling DPI by itself.
    #[serde(default)]
    pub requires_driver_mode: bool,
}

/// Keys pressed together, in order; one element = a single key/button.
pub type KeyCombo = Vec<EvCode>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum MacroStep {
    Keys {
        combo: KeyCombo,
    },
    WaitMs {
        ms: u32,
    },
    /// Typed by expanding to key steps for the user's keyboard layout.
    Text {
        text: String,
    },
}

/// What a gesture direction or the gesture click does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum GestureAction {
    /// Re-emit the gesture button itself (default for `click`).
    Original,
    Keys {
        combo: KeyCombo,
    },
    Nothing,
}

/// MacRazer gesture semantics: hold the button, the first axis whose net
/// displacement reaches `threshold` fires its direction once (dominant axis,
/// ties horizontal); release without a swipe runs `click`; the cursor keeps
/// moving; pressing another button cancels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Gesture {
    pub threshold: u32,
    pub up: GestureAction,
    pub down: GestureAction,
    pub left: GestureAction,
    pub right: GestureAction,
    pub click: GestureAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum RemapAction {
    /// Another key/button or a key combination.
    Keys {
        combo: KeyCombo,
    },
    Macro {
        steps: Vec<MacroStep>,
    },
    Disable,
    Gesture {
        gesture: Gesture,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Binding {
    pub input: EvCode,
    pub action: RemapAction,
}

/// Persisted as JSON in `$XDG_CONFIG_HOME/tuxrazer/remaps/<id>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemapProfile {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub device_id: DeviceId,
    pub bindings: Vec<Binding>,
    /// RFC 3339.
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemapStatus {
    /// input-remapper found on the system.
    pub installed: bool,
    /// Its daemon answers on the system bus.
    pub daemon_running: bool,
    pub version: Option<String>,
    /// The `gesture()` extension is available (patched or upstream build).
    pub gestures_supported: bool,
    /// User-facing explanation when something is missing.
    pub detail: Option<String>,
}

/// Remap state of one device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DeviceRemapState {
    pub device_id: DeviceId,
    /// The input-remapper device group TuxRazer matched, if any.
    pub group: Option<String>,
    pub inputs: Vec<RemapInput>,
    /// Profile currently applied by TuxRazer, if any.
    pub active_profile_id: Option<String>,
    /// e.g. "RUNNING", "STOPPED", "NO_GRAB" from input-remapper.
    pub injection_state: Option<String>,
    /// `Some` only for a device with `requires_driver_mode` inputs whose
    /// mode could be read: `true` in driver mode, `false` in normal mode.
    #[serde(default)]
    pub driver_mode: Option<bool>,
    /// The applied profile no longer compiles to the preset input-remapper
    /// runs (the device's nodes or group changed, e.g. after a driver
    /// update, or the profile was edited): it should be applied again.
    #[serde(default)]
    pub preset_stale: bool,
    /// Why TuxRazer cannot cycle DPI stages on a short DPI-button press
    /// while the device is in driver mode, if it cannot.
    #[serde(default)]
    pub dpi_cycle_note: Option<String>,
}
