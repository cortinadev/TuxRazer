//! Backend ↔ frontend data contract. Owned by the lead; changes require review.
//!
//! Every type here is exported to TypeScript via `ts-rs` (`ui/src/bindings/`).
//! JSON uses camelCase fields and `{"kind": ...}` tags for enums with data.
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Stable device identifier: the OpenRazer serial (or a mock serial).
pub type DeviceId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VidPid {
    pub vid: u16,
    pub pid: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DeviceKind {
    Keyboard,
    Mouse,
    Mousemat,
    Headset,
    Keypad,
    Accessory,
    Unknown,
}

/// Static description of a device. Capabilities are derived only from what
/// the backend actually reports (OpenRazer: D-Bus introspection); never from
/// guesses based on the model name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Device {
    pub id: DeviceId,
    pub name: String,
    pub kind: DeviceKind,
    pub vid_pid: Option<VidPid>,
    pub firmware: Option<String>,
    /// Backend that serves this device, e.g. "openrazer" or "mock".
    pub backend: String,
    pub capabilities: Capabilities,
    /// How the device reaches the host. `Unknown` when the backend cannot tell.
    #[serde(default)]
    pub connection: ConnectionKind,
    /// The device this one is reached through (e.g. the dock a mouse sits on).
    #[serde(default)]
    pub parent_id: Option<DeviceId>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ConnectionKind {
    Wired,
    /// Through the device's own wireless receiver (dongle).
    Wireless,
    /// Through a dock or shared receiver; see `Device::parent_id`.
    Docked,
    Bluetooth,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Capabilities {
    pub dpi: Option<DpiCaps>,
    /// Supported polling rates in Hz. Empty = polling rate not configurable.
    pub poll_rates: Vec<u32>,
    pub battery: bool,
    pub charging_status: bool,
    /// Idle (sleep) timeout configurable, in seconds.
    pub idle_time: Option<RangeU32>,
    /// Low battery threshold configurable, in percent.
    pub low_battery_threshold: Option<RangeU32>,
    pub lighting: Vec<LightingZoneCaps>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RangeU32 {
    pub min: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DpiCaps {
    pub min: u32,
    /// From OpenRazer `maxDPI()`.
    pub max: u32,
    /// Granularity for UI sliders; values are still validated only against min/max.
    pub step: u32,
    /// Independent X/Y DPI supported.
    pub separate_xy: bool,
    /// `Some(max_stages)` when on-device DPI stages are supported.
    pub max_stages: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LightingZone {
    /// `razer.device.lighting.chroma` (whole device / matrix).
    Main,
    Logo,
    Scroll,
    Backlight,
    Left,
    Right,
    Charging,
    FastCharging,
    FullyCharged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum EffectKind {
    None,
    Static,
    Spectrum,
    Wave,
    BreathSingle,
    BreathDual,
    BreathRandom,
    Reactive,
    StarlightSingle,
    StarlightDual,
    StarlightRandom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LightingZoneCaps {
    pub zone: LightingZone,
    /// Only effects whose D-Bus method exists for this zone.
    pub effects: Vec<EffectKind>,
    /// Brightness 0–100 supported for this zone.
    pub brightness: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WaveDirection {
    Left,
    Right,
}

/// Effect speed as OpenRazer uses it: 1 (fast) – 4 (slow) for reactive,
/// 1 (fast) – 3 (slow) for starlight. Validated per effect.
pub type Speed = u8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum Effect {
    None,
    Static {
        color: Rgb,
    },
    Spectrum,
    Wave {
        direction: WaveDirection,
    },
    BreathSingle {
        color: Rgb,
    },
    BreathDual {
        color1: Rgb,
        color2: Rgb,
    },
    BreathRandom,
    Reactive {
        color: Rgb,
        speed: Speed,
    },
    StarlightSingle {
        color: Rgb,
        speed: Speed,
    },
    StarlightDual {
        color1: Rgb,
        color2: Rgb,
        speed: Speed,
    },
    StarlightRandom {
        speed: Speed,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Dpi {
    pub x: u32,
    pub y: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DpiStages {
    /// 1-based index of the active stage.
    pub active: u8,
    pub stages: Vec<Dpi>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BatteryState {
    /// 0–100.
    pub percent: f32,
    pub charging: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ZoneState {
    pub zone: LightingZone,
    /// 0–100, `None` if not readable.
    pub brightness: Option<f64>,
    /// `None` when the backend cannot report the current effect.
    pub effect: Option<Effect>,
}

/// Current, readable state. Every field is optional: absent = unsupported or
/// unreadable right now (e.g. a sleeping wireless device).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DeviceState {
    pub dpi: Option<Dpi>,
    pub dpi_stages: Option<DpiStages>,
    pub poll_rate: Option<u32>,
    pub battery: Option<BatteryState>,
    pub idle_time: Option<u32>,
    pub low_battery_threshold: Option<u32>,
    pub lighting: Vec<ZoneState>,
}

/// A single write to the hardware. Always validated against `Capabilities`
/// (`validate::validate_change`) before reaching a backend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum SettingChange {
    Dpi { dpi: Dpi },
    DpiStages { stages: DpiStages },
    PollRate { hz: u32 },
    Brightness { zone: LightingZone, value: f64 },
    Effect { zone: LightingZone, effect: Effect },
    IdleTime { seconds: u32 },
    LowBatteryThreshold { percent: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ErrorKind {
    /// Daemon not running / not on the bus.
    BackendUnavailable,
    PermissionDenied,
    /// Device or feature not supported.
    Unsupported,
    /// Device disappeared or is asleep / unreachable.
    Disconnected,
    /// Input failed validation.
    Invalid,
    NotFound,
    Timeout,
    Io,
    Internal,
}

/// Error returned across the IPC boundary. `message` is user-presentable;
/// raw backend details (e.g. Python tracebacks) go to `detail`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{kind:?}: {message}")]
#[ts(export)]
pub struct TuxError {
    pub kind: ErrorKind,
    pub message: String,
    pub detail: Option<String>,
}

impl TuxError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            detail: None,
        }
    }
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

pub type TuxResult<T> = Result<T, TuxError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BackendStatus {
    pub backend: String,
    pub available: bool,
    pub version: Option<String>,
    pub detail: Option<String>,
}

/// Pushed to the UI on the Tauri event `tuxrazer://device-event`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum DeviceEvent {
    Added { device: Device },
    Removed { id: DeviceId },
    StateChanged { id: DeviceId, state: DeviceState },
    BackendDown { status: BackendStatus },
    BackendUp { status: BackendStatus },
}

// ---------------------------------------------------------------- profiles

pub const PROFILE_SCHEMA_VERSION: u32 = 1;

/// Persisted as JSON in `$XDG_CONFIG_HOME/tuxrazer/profiles/<id>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Profile {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    /// Device the profile targets: by serial, falling back to model.
    pub device_id: Option<DeviceId>,
    pub vid_pid: Option<VidPid>,
    /// Desired settings; applying writes only those that differ from the
    /// current state.
    pub settings: Vec<SettingChange>,
    /// RFC 3339 timestamps.
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ApplyReport {
    pub applied: Vec<SettingChange>,
    /// Already matching current state: not written.
    pub unchanged: Vec<SettingChange>,
    pub failed: Vec<FailedChange>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FailedChange {
    pub change: SettingChange,
    pub error: TuxError,
}

// ------------------------------------------------------------- diagnostics

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CheckStatus {
    Pass,
    Warn,
    Fail,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Distro {
    Arch,
    Debian,
    Fedora,
    OpenSuse,
    Other,
}

/// Fix instructions are shown to the user and never executed by TuxRazer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FixHint {
    pub summary: String,
    pub commands: Vec<String>,
    pub requires_root: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiagnosticCheck {
    /// Stable id, e.g. "daemon.running", "modules.loaded".
    pub id: String,
    pub title: String,
    pub status: CheckStatus,
    pub detail: String,
    pub fix: Option<FixHint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiagnosticReport {
    pub distro: Distro,
    pub checks: Vec<DiagnosticCheck>,
    /// RFC 3339.
    pub generated_at: String,
}
