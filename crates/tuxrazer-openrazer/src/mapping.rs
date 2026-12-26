// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure mapping between the OpenRazer D-Bus surface and the TuxRazer model:
//! introspection XML → capabilities, settings → method calls, errors.

use std::collections::{BTreeMap, BTreeSet};
use tuxrazer_core::validate::effect_kind;
use tuxrazer_core::*;

pub const IFACE_MISC: &str = "razer.device.misc";
pub const IFACE_DPI: &str = "razer.device.dpi";
pub const IFACE_POWER: &str = "razer.device.power";
pub const IFACE_CHROMA: &str = "razer.device.lighting.chroma";
pub const IFACE_BRIGHTNESS: &str = "razer.device.lighting.brightness";

/// The 100 DPI floor is a front-end convention (research §3.6).
pub const DPI_MIN: u32 = 100;
pub const DPI_STEP: u32 = 50;
/// OpenRazer clients accept at most five on-device DPI stages.
pub const DPI_MAX_STAGES: u8 = 5;
/// Used when a device sets a poll rate without listing its rates (research §3.5).
pub const DEFAULT_POLL_RATES: [u32; 3] = [125, 500, 1000];
/// Ranges accepted by the OpenRazer drivers.
pub const IDLE_TIME_RANGE: RangeU32 = RangeU32 { min: 60, max: 900 };
pub const LOW_BATTERY_RANGE: RangeU32 = RangeU32 { min: 5, max: 25 };

/// OpenRazer wave direction values.
pub const WAVE_RIGHT: i32 = 1;
pub const WAVE_LEFT: i32 = 2;

// --------------------------------------------------------- introspection

/// `{interface: {method}}` as exposed by one device object.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Introspection(pub BTreeMap<String, BTreeSet<String>>);

impl Introspection {
    pub fn has(&self, iface: &str, method: &str) -> bool {
        self.0.get(iface).is_some_and(|m| m.contains(method))
    }

    pub fn has_iface(&self, iface: &str) -> bool {
        self.0.contains_key(iface)
    }
}

pub fn parse_introspection(xml: &str) -> TuxResult<Introspection> {
    let opts = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(xml, opts).map_err(|e| {
        TuxError::new(ErrorKind::Internal, "Cannot parse device introspection")
            .with_detail(e.to_string())
    })?;
    let mut map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Only direct children of the root node describe this object.
    for iface in doc
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("interface"))
    {
        let Some(name) = iface.attribute("name") else {
            continue;
        };
        let methods = iface
            .children()
            .filter(|n| n.has_tag_name("method"))
            .filter_map(|n| n.attribute("name").map(str::to_owned));
        map.entry(name.to_owned()).or_default().extend(methods);
    }
    Ok(Introspection(map))
}

// ----------------------------------------------------------------- zones

/// How a lighting zone appears on D-Bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneSpec {
    pub zone: LightingZone,
    pub iface: &'static str,
    /// Method infix, e.g. `Logo` in `setLogoStatic`. Empty for the main zone.
    pub prefix: &'static str,
}

pub const ZONES: [ZoneSpec; 9] = [
    ZoneSpec {
        zone: LightingZone::Main,
        iface: IFACE_CHROMA,
        prefix: "",
    },
    ZoneSpec {
        zone: LightingZone::Logo,
        iface: "razer.device.lighting.logo",
        prefix: "Logo",
    },
    ZoneSpec {
        zone: LightingZone::Scroll,
        iface: "razer.device.lighting.scroll",
        prefix: "Scroll",
    },
    ZoneSpec {
        zone: LightingZone::Backlight,
        iface: "razer.device.lighting.backlight",
        prefix: "Backlight",
    },
    ZoneSpec {
        zone: LightingZone::Left,
        iface: "razer.device.lighting.left",
        prefix: "Left",
    },
    ZoneSpec {
        zone: LightingZone::Right,
        iface: "razer.device.lighting.right",
        prefix: "Right",
    },
    ZoneSpec {
        zone: LightingZone::Charging,
        iface: "razer.device.lighting.charging",
        prefix: "Charging",
    },
    ZoneSpec {
        zone: LightingZone::FastCharging,
        iface: "razer.device.lighting.fast_charging",
        prefix: "FastCharging",
    },
    ZoneSpec {
        zone: LightingZone::FullyCharged,
        iface: "razer.device.lighting.fully_charged",
        prefix: "FullyCharged",
    },
];

pub fn zone_spec(zone: LightingZone) -> &'static ZoneSpec {
    ZONES
        .iter()
        .find(|z| z.zone == zone)
        .expect("every LightingZone has a ZoneSpec")
}

pub const ALL_EFFECTS: [EffectKind; 11] = [
    EffectKind::None,
    EffectKind::Static,
    EffectKind::Spectrum,
    EffectKind::Wave,
    EffectKind::BreathSingle,
    EffectKind::BreathDual,
    EffectKind::BreathRandom,
    EffectKind::Reactive,
    EffectKind::StarlightSingle,
    EffectKind::StarlightDual,
    EffectKind::StarlightRandom,
];

fn effect_suffix(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::None => "None",
        EffectKind::Static => "Static",
        EffectKind::Spectrum => "Spectrum",
        EffectKind::Wave => "Wave",
        EffectKind::BreathSingle => "BreathSingle",
        EffectKind::BreathDual => "BreathDual",
        EffectKind::BreathRandom => "BreathRandom",
        EffectKind::Reactive => "Reactive",
        EffectKind::StarlightSingle => "StarlightSingle",
        EffectKind::StarlightDual => "StarlightDual",
        EffectKind::StarlightRandom => "StarlightRandom",
    }
}

pub fn effect_setter(spec: &ZoneSpec, kind: EffectKind) -> String {
    format!("set{}{}", spec.prefix, effect_suffix(kind))
}

/// `(iface, getter, setter)` for a zone's brightness.
pub fn brightness_methods(spec: &ZoneSpec) -> (&'static str, String, String) {
    if spec.zone == LightingZone::Main {
        (
            IFACE_BRIGHTNESS,
            "getBrightness".into(),
            "setBrightness".into(),
        )
    } else {
        (
            spec.iface,
            format!("get{}Brightness", spec.prefix),
            format!("set{}Brightness", spec.prefix),
        )
    }
}

/// Getter names `(effect, colors, speed, wave_dir)` for a zone.
pub fn effect_getters(spec: &ZoneSpec) -> [String; 4] {
    let p = spec.prefix;
    [
        format!("get{p}Effect"),
        format!("get{p}EffectColors"),
        format!("get{p}EffectSpeed"),
        format!("get{p}WaveDir"),
    ]
}

pub fn zone_caps_from(intro: &Introspection, spec: &ZoneSpec) -> Option<LightingZoneCaps> {
    let effects: Vec<EffectKind> = ALL_EFFECTS
        .into_iter()
        .filter(|k| intro.has(spec.iface, &effect_setter(spec, *k)))
        .collect();
    let (b_iface, b_get, b_set) = brightness_methods(spec);
    let brightness = intro.has(b_iface, &b_set) && intro.has(b_iface, &b_get);
    (!effects.is_empty() || brightness).then_some(LightingZoneCaps {
        zone: spec.zone,
        effects,
        brightness,
    })
}

// ---------------------------------------------------------- capabilities

/// Values read from the device that complement introspection.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CapsReads {
    pub max_dpi: Option<u32>,
    pub supported_poll_rates: Option<Vec<u32>>,
}

pub fn capabilities(intro: &Introspection, reads: &CapsReads) -> Capabilities {
    let dpi = match reads.max_dpi {
        Some(max)
            if max >= DPI_MIN
                && intro.has(IFACE_DPI, "getDPI")
                && intro.has(IFACE_DPI, "setDPI") =>
        {
            Some(DpiCaps {
                min: DPI_MIN,
                max,
                step: DPI_STEP,
                separate_xy: true,
                max_stages: (intro.has(IFACE_DPI, "getDPIStages")
                    && intro.has(IFACE_DPI, "setDPIStages"))
                .then_some(DPI_MAX_STAGES),
            })
        }
        _ => None,
    };
    let poll_rates = if intro.has(IFACE_MISC, "setPollRate") && intro.has(IFACE_MISC, "getPollRate")
    {
        let mut v = reads
            .supported_poll_rates
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_POLL_RATES.to_vec());
        v.sort_unstable();
        v.dedup();
        v
    } else {
        vec![]
    };
    let has_pair =
        |get: &str, set: &str| intro.has(IFACE_POWER, get) && intro.has(IFACE_POWER, set);
    Capabilities {
        dpi,
        poll_rates,
        battery: intro.has(IFACE_POWER, "getBattery"),
        charging_status: intro.has(IFACE_POWER, "isCharging"),
        idle_time: has_pair("getIdleTime", "setIdleTime").then_some(IDLE_TIME_RANGE),
        low_battery_threshold: has_pair("getLowBatteryThreshold", "setLowBatteryThreshold")
            .then_some(LOW_BATTERY_RANGE),
        lighting: ZONES
            .iter()
            .filter_map(|s| zone_caps_from(intro, s))
            .collect(),
    }
}

pub fn device_kind(t: &str) -> DeviceKind {
    match t.trim().to_ascii_lowercase().as_str() {
        "keyboard" => DeviceKind::Keyboard,
        "mouse" => DeviceKind::Mouse,
        "mousemat" => DeviceKind::Mousemat,
        "headset" => DeviceKind::Headset,
        "keypad" => DeviceKind::Keypad,
        "accessory" | "core" => DeviceKind::Accessory,
        _ => DeviceKind::Unknown,
    }
}

pub fn vid_pid(v: &[i32]) -> Option<VidPid> {
    match v {
        [vid, pid] => Some(VidPid {
            vid: u16::try_from(*vid).ok()?,
            pid: u16::try_from(*pid).ok()?,
        }),
        _ => None,
    }
}

// ------------------------------------------------------------ state

/// Builds an effect from the chroma getters. Effects TuxRazer does not model
/// (custom, ripple, blinking, ...) yield `None`.
pub fn effect_from_parts(name: &str, colors: &[u8], speed: i32, wave_dir: i32) -> Option<Effect> {
    let norm: String = name
        .chars()
        .filter(|c| *c != '_' && *c != ' ')
        .collect::<String>()
        .to_ascii_lowercase();
    let color = |i: usize| -> Option<Rgb> {
        let c = colors.get(i * 3..i * 3 + 3)?;
        Some(Rgb {
            r: c[0],
            g: c[1],
            b: c[2],
        })
    };
    let speed = || u8::try_from(speed).ok();
    Some(match norm.as_str() {
        "none" | "off" => Effect::None,
        "static" => Effect::Static { color: color(0)? },
        "spectrum" => Effect::Spectrum,
        "wave" => Effect::Wave {
            direction: match wave_dir {
                WAVE_LEFT => WaveDirection::Left,
                _ => WaveDirection::Right,
            },
        },
        "breathsingle" => Effect::BreathSingle { color: color(0)? },
        "breathdual" => Effect::BreathDual {
            color1: color(0)?,
            color2: color(1)?,
        },
        "breathrandom" => Effect::BreathRandom,
        "reactive" => Effect::Reactive {
            color: color(0)?,
            speed: speed()?,
        },
        "starlightsingle" => Effect::StarlightSingle {
            color: color(0)?,
            speed: speed()?,
        },
        "starlightdual" => Effect::StarlightDual {
            color1: color(0)?,
            color2: color(1)?,
            speed: speed()?,
        },
        "starlightrandom" => Effect::StarlightRandom { speed: speed()? },
        _ => return None,
    })
}

// ----------------------------------------------------------- writes

/// D-Bus arguments for a write, one variant per signature used.
#[derive(Debug, Clone, PartialEq)]
pub enum Args {
    Unit,
    /// `qq`
    Qq(u16, u16),
    /// `ya(qq)`
    Stages(u8, Vec<(u16, u16)>),
    /// `q`
    Q(u16),
    /// `d`
    D(f64),
    /// `y`
    Y(u8),
    /// `i`
    I(i32),
    /// `yyy`
    Y3(u8, u8, u8),
    /// `yyyy`
    Y4(u8, u8, u8, u8),
    /// `yyyyyy`
    Y6(u8, u8, u8, u8, u8, u8),
    /// `yyyyyyy`
    Y7(u8, u8, u8, u8, u8, u8, u8),
}

#[derive(Debug, Clone, PartialEq)]
pub struct WriteCall {
    pub iface: &'static str,
    pub method: String,
    pub args: Args,
}

fn to_u16(v: u32, what: &str) -> TuxResult<u16> {
    u16::try_from(v)
        .map_err(|_| TuxError::new(ErrorKind::Invalid, format!("{what} {v} is out of range")))
}

fn to_u8(v: u32, what: &str) -> TuxResult<u8> {
    u8::try_from(v)
        .map_err(|_| TuxError::new(ErrorKind::Invalid, format!("{what} {v} is out of range")))
}

fn effect_args(effect: &Effect) -> Args {
    match *effect {
        Effect::None | Effect::Spectrum | Effect::BreathRandom => Args::Unit,
        Effect::Static { color } | Effect::BreathSingle { color } => {
            Args::Y3(color.r, color.g, color.b)
        }
        Effect::Wave { direction } => Args::I(match direction {
            WaveDirection::Left => WAVE_LEFT,
            WaveDirection::Right => WAVE_RIGHT,
        }),
        Effect::BreathDual {
            color1: a,
            color2: b,
        } => Args::Y6(a.r, a.g, a.b, b.r, b.g, b.b),
        Effect::Reactive { color, speed } | Effect::StarlightSingle { color, speed } => {
            Args::Y4(color.r, color.g, color.b, speed)
        }
        Effect::StarlightDual {
            color1: a,
            color2: b,
            speed,
        } => Args::Y7(a.r, a.g, a.b, b.r, b.g, b.b, speed),
        Effect::StarlightRandom { speed } => Args::Y(speed),
    }
}

/// Maps a change to the D-Bus call that performs it. Fails with
/// `Unsupported` unless introspection shows the method exists.
pub fn plan_write(intro: &Introspection, change: &SettingChange) -> TuxResult<WriteCall> {
    let (iface, method, args): (&'static str, String, Args) = match change {
        SettingChange::Dpi { dpi } => (
            IFACE_DPI,
            "setDPI".into(),
            Args::Qq(to_u16(dpi.x, "DPI")?, to_u16(dpi.y, "DPI")?),
        ),
        SettingChange::DpiStages { stages } => {
            let s = stages
                .stages
                .iter()
                .map(|d| Ok((to_u16(d.x, "DPI")?, to_u16(d.y, "DPI")?)))
                .collect::<TuxResult<Vec<_>>>()?;
            (
                IFACE_DPI,
                "setDPIStages".into(),
                Args::Stages(stages.active, s),
            )
        }
        SettingChange::PollRate { hz } => (
            IFACE_MISC,
            "setPollRate".into(),
            Args::Q(to_u16(*hz, "Polling rate")?),
        ),
        SettingChange::Brightness { zone, value } => {
            if !value.is_finite() || !(0.0..=100.0).contains(value) {
                return Err(TuxError::new(
                    ErrorKind::Invalid,
                    "Brightness must be between 0 and 100",
                ));
            }
            let (iface, _, set) = brightness_methods(zone_spec(*zone));
            (iface, set, Args::D(*value))
        }
        SettingChange::Effect { zone, effect } => {
            let spec = zone_spec(*zone);
            (
                spec.iface,
                effect_setter(spec, effect_kind(effect)),
                effect_args(effect),
            )
        }
        SettingChange::IdleTime { seconds } => (
            IFACE_POWER,
            "setIdleTime".into(),
            Args::Q(to_u16(*seconds, "Idle time")?),
        ),
        SettingChange::LowBatteryThreshold { percent } => (
            IFACE_POWER,
            "setLowBatteryThreshold".into(),
            Args::Y(to_u8(*percent, "Low battery threshold")?),
        ),
    };
    if !intro.has(iface, &method) {
        return Err(TuxError::new(
            ErrorKind::Unsupported,
            "This setting is not supported by the device",
        )
        .with_detail(format!("{iface}.{method} not exposed")));
    }
    Ok(WriteCall {
        iface,
        method,
        args,
    })
}

// ----------------------------------------------------------- errors

const MAX_DETAIL: usize = 4096;

fn detail(name: &str, message: &str) -> String {
    let mut d = format!("{name}: {message}");
    if d.len() > MAX_DETAIL {
        let mut cut = MAX_DETAIL;
        while !d.is_char_boundary(cut) {
            cut -= 1;
        }
        d.truncate(cut);
        d.push('…');
    }
    d
}

/// Shown when the daemon reached the device but it never acknowledged the
/// command (Python `TimeoutError`, `[Errno 110]`). The device is usually
/// still plugged in, so this is not reported as `Disconnected`.
pub const DEVICE_NO_ACK: &str = "The device did not acknowledge the command. It may be busy, asleep, or not support this setting.";

/// Python `TimeoutError` raised by the daemon, whatever error name carries it.
fn is_device_timeout(name: &str, message: &str) -> bool {
    name == "org.freedesktop.DBus.Python.TimeoutError"
        || (name.starts_with("org.freedesktop.DBus.Python.") && message.contains("[Errno 110]"))
}

/// Maps a D-Bus error name and raw message (often a Python traceback) to a
/// user-presentable error; the raw text goes to `detail`.
pub fn map_error_name(name: &str, message: &str) -> TuxError {
    if is_device_timeout(name, message) {
        return TuxError::new(ErrorKind::Timeout, DEVICE_NO_ACK).with_detail(detail(name, message));
    }
    let (kind, msg) = match name {
        "org.freedesktop.DBus.Error.ServiceUnknown"
        | "org.freedesktop.DBus.Error.NameHasNoOwner"
        | "org.freedesktop.DBus.Error.NoServer"
        | "org.freedesktop.DBus.Error.Disconnected"
        | "org.freedesktop.DBus.Error.Spawn.ServiceNotFound"
        | "org.freedesktop.DBus.Error.Spawn.ChildExited"
        | "org.freedesktop.DBus.Error.Spawn.ExecFailed" => (
            ErrorKind::BackendUnavailable,
            "The OpenRazer daemon is not running",
        ),
        "org.freedesktop.DBus.Python.PermissionError"
        | "org.freedesktop.DBus.Error.AccessDenied" => (
            ErrorKind::PermissionDenied,
            "Permission denied by the OpenRazer daemon (is your user in the openrazer/plugdev group?)",
        ),
        "org.freedesktop.DBus.Error.NoReply"
        | "org.freedesktop.DBus.Error.Timeout"
        | "org.freedesktop.DBus.Error.TimedOut" => (
            ErrorKind::Timeout,
            "The OpenRazer daemon did not answer in time",
        ),
        "org.freedesktop.DBus.Error.UnknownObject"
        | "org.freedesktop.DBus.Error.UnknownMethod"
        | "org.freedesktop.DBus.Error.UnknownInterface" => {
            (ErrorKind::Disconnected, "The device is no longer available")
        }
        "org.freedesktop.DBus.Python.RuntimeError"
        | "org.freedesktop.DBus.Python.ValueError"
        | "org.freedesktop.DBus.Error.InvalidArgs" => (
            ErrorKind::Invalid,
            "The OpenRazer daemon rejected the value",
        ),
        "org.freedesktop.DBus.Python.FileNotFoundError" | "org.freedesktop.DBus.Python.OSError" => {
            (
                ErrorKind::Io,
                "The OpenRazer daemon could not access the device",
            )
        }
        _ => (
            ErrorKind::Internal,
            "Unexpected error from the OpenRazer daemon",
        ),
    };
    TuxError::new(kind, msg).with_detail(detail(name, message))
}

pub fn map_zbus_error(e: &zbus::Error) -> TuxError {
    use zbus::DBusError;
    match e {
        zbus::Error::MethodError(name, msg, _) => {
            map_error_name(name.as_str(), msg.as_deref().unwrap_or(""))
        }
        zbus::Error::FDO(fdo) => match fdo.as_ref() {
            zbus::fdo::Error::ZBus(inner) => map_zbus_error(inner),
            other => map_error_name(other.name().as_str(), other.description().unwrap_or("")),
        },
        zbus::Error::InputOutput(io) if io.kind() == std::io::ErrorKind::TimedOut => TuxError::new(
            ErrorKind::Timeout,
            "The OpenRazer daemon did not answer in time",
        )
        .with_detail(e.to_string()),
        zbus::Error::InputOutput(_)
        | zbus::Error::Connection(..)
        | zbus::Error::Handshake(_)
        | zbus::Error::Address(_) => TuxError::new(
            ErrorKind::BackendUnavailable,
            "Cannot connect to the D-Bus session bus",
        )
        .with_detail(e.to_string()),
        _ => {
            TuxError::new(ErrorKind::Internal, "Unexpected D-Bus error").with_detail(e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUNTSMAN_XML: &str = include_str!("../fixtures/huntsman_v2_tkl.introspect.xml");
    const DOCK_XML: &str = include_str!("../fixtures/mouse_dock_pro.introspect.xml");

    /// Built from the method list for the Cobra HyperSpeed (research §4.1).
    fn cobra_xml() -> String {
        let iface = |name: &str, methods: &[&str]| {
            let m: String = methods
                .iter()
                .map(|m| {
                    format!("<method name=\"{m}\"><arg direction=\"out\" type=\"s\"/></method>")
                })
                .collect();
            format!("<interface name=\"{name}\">{m}</interface>")
        };
        format!(
            "<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\"\n\
             \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n\
             <node name=\"/org/razer/device/XX0000000000003\">{}{}{}{}{}{}{}<node name=\"child\"><interface name=\"bogus.child\"><method name=\"x\"/></interface></node></node>",
            iface("org.freedesktop.DBus.Introspectable", &["Introspect"]),
            iface(
                IFACE_DPI,
                &["getDPI", "setDPI", "getDPIStages", "setDPIStages", "maxDPI"]
            ),
            iface(
                IFACE_MISC,
                &[
                    "getPollRate",
                    "setPollRate",
                    "getSupportedPollRates",
                    "getDeviceName",
                    "getDeviceType",
                    "getVidPid",
                    "getFirmware"
                ]
            ),
            iface(IFACE_BRIGHTNESS, &["getBrightness", "setBrightness"]),
            iface(
                IFACE_CHROMA,
                &["setStatic", "setWave", "setSpectrum", "setNone"]
            ),
            iface(
                "razer.device.lighting.logo",
                &[
                    "getLogoBrightness",
                    "setLogoBrightness",
                    "setLogoWave",
                    "setLogoStatic",
                    "setLogoSpectrum",
                    "setLogoNone"
                ]
            ),
            iface(
                IFACE_POWER,
                &[
                    "getBattery",
                    "isCharging",
                    "getIdleTime",
                    "setIdleTime",
                    "getLowBatteryThreshold",
                    "setLowBatteryThreshold"
                ]
            ),
        )
    }

    #[test]
    fn fixtures_have_no_real_serials() {
        assert!(!HUNTSMAN_XML.contains("PM2"));
        assert!(!DOCK_XML.contains("PM2"));
    }

    #[test]
    fn parses_real_huntsman_introspection() {
        let intro = parse_introspection(HUNTSMAN_XML).unwrap();
        assert!(intro.has(IFACE_MISC, "setPollRate"));
        assert!(intro.has("razer.device.macro", "getMacros"));
        assert!(!intro.has_iface(IFACE_DPI));
        let caps = capabilities(
            &intro,
            &CapsReads {
                max_dpi: None,
                supported_poll_rates: Some(vec![125, 250, 500, 1000, 2000, 4000, 8000]),
            },
        );
        assert_eq!(caps.dpi, None);
        assert_eq!(caps.poll_rates, vec![125, 250, 500, 1000, 2000, 4000, 8000]);
        assert!(!caps.battery && !caps.charging_status);
        assert_eq!(caps.idle_time, None);
        assert_eq!(caps.low_battery_threshold, None);
        assert_eq!(caps.lighting.len(), 1);
        let main = &caps.lighting[0];
        assert_eq!(main.zone, LightingZone::Main);
        assert!(main.brightness);
        assert_eq!(main.effects, ALL_EFFECTS.to_vec());
    }

    #[test]
    fn parses_real_dock_introspection() {
        let intro = parse_introspection(DOCK_XML).unwrap();
        let caps = capabilities(&intro, &CapsReads::default());
        assert_eq!(caps.dpi, None);
        assert!(caps.poll_rates.is_empty());
        assert!(!caps.battery);
        assert_eq!(
            caps.lighting,
            vec![LightingZoneCaps {
                zone: LightingZone::Main,
                effects: vec![
                    EffectKind::None,
                    EffectKind::Static,
                    EffectKind::Spectrum,
                    EffectKind::Wave,
                    EffectKind::BreathSingle,
                    EffectKind::BreathDual,
                    EffectKind::BreathRandom,
                ],
                brightness: true,
            }]
        );
    }

    #[test]
    fn cobra_capabilities() {
        let intro = parse_introspection(&cobra_xml()).unwrap();
        assert!(!intro.has_iface("bogus.child"), "child nodes are ignored");
        let caps = capabilities(
            &intro,
            &CapsReads {
                max_dpi: Some(26000),
                supported_poll_rates: Some(vec![1000, 125, 500]),
            },
        );
        assert_eq!(
            caps.dpi,
            Some(DpiCaps {
                min: 100,
                max: 26000,
                step: DPI_STEP,
                separate_xy: true,
                max_stages: Some(5)
            })
        );
        assert_eq!(caps.poll_rates, vec![125, 500, 1000]);
        assert!(caps.battery && caps.charging_status);
        assert_eq!(caps.idle_time, Some(IDLE_TIME_RANGE));
        assert_eq!(caps.low_battery_threshold, Some(LOW_BATTERY_RANGE));
        let basic = vec![
            EffectKind::None,
            EffectKind::Static,
            EffectKind::Spectrum,
            EffectKind::Wave,
        ];
        assert_eq!(caps.lighting.len(), 2);
        assert_eq!(caps.lighting[0].effects, basic);
        assert_eq!(caps.lighting[1].zone, LightingZone::Logo);
        assert_eq!(caps.lighting[1].effects, basic);
        assert!(caps.lighting[1].brightness);

        // Without maxDPI we cannot validate DPI: not exposed.
        let caps = capabilities(&intro, &CapsReads::default());
        assert_eq!(caps.dpi, None);
        assert_eq!(caps.poll_rates, DEFAULT_POLL_RATES.to_vec());
    }

    #[test]
    fn rejects_garbage_xml() {
        assert_eq!(
            parse_introspection("<node><interface").unwrap_err().kind,
            ErrorKind::Internal
        );
        assert_eq!(
            parse_introspection("<node/>").unwrap(),
            Introspection::default()
        );
    }

    #[test]
    fn kinds_and_vidpid() {
        assert_eq!(device_kind("keyboard"), DeviceKind::Keyboard);
        assert_eq!(device_kind("accessory"), DeviceKind::Accessory);
        assert_eq!(device_kind("core"), DeviceKind::Accessory);
        assert_eq!(device_kind("toaster"), DeviceKind::Unknown);
        assert_eq!(
            vid_pid(&[5426, 619]),
            Some(VidPid {
                vid: 0x1532,
                pid: 0x026B
            })
        );
        assert_eq!(vid_pid(&[5426]), None);
        assert_eq!(vid_pid(&[-1, 2]), None);
    }

    #[test]
    fn effects_from_getters() {
        // Real Huntsman values: "spectrum", colors 00ff00 00ffff 0000ff, speed 1, dir 1.
        let colors = [0, 255, 0, 0, 255, 255, 0, 0, 255];
        assert_eq!(
            effect_from_parts("spectrum", &colors, 1, 1),
            Some(Effect::Spectrum)
        );
        let g = Rgb { r: 0, g: 255, b: 0 };
        let c = Rgb {
            r: 0,
            g: 255,
            b: 255,
        };
        assert_eq!(
            effect_from_parts("static", &colors, 1, 1),
            Some(Effect::Static { color: g })
        );
        assert_eq!(
            effect_from_parts("breathDual", &colors, 1, 1),
            Some(Effect::BreathDual {
                color1: g,
                color2: c
            })
        );
        assert_eq!(
            effect_from_parts("starlightDual", &colors, 2, 1),
            Some(Effect::StarlightDual {
                color1: g,
                color2: c,
                speed: 2
            })
        );
        assert_eq!(
            effect_from_parts("wave", &colors, 1, WAVE_LEFT),
            Some(Effect::Wave {
                direction: WaveDirection::Left
            })
        );
        assert_eq!(
            effect_from_parts("reactive", &colors, 3, 1),
            Some(Effect::Reactive { color: g, speed: 3 })
        );
        assert_eq!(effect_from_parts("ripple", &colors, 1, 1), None);
        assert_eq!(effect_from_parts("static", &[1, 2], 1, 1), None);
        assert_eq!(effect_from_parts("reactive", &colors, -1, 1), None);
        assert_eq!(effect_from_parts("none", &[], 0, 0), Some(Effect::None));
    }

    #[test]
    fn write_plans() {
        let intro = parse_introspection(&cobra_xml()).unwrap();
        let red = Rgb { r: 255, g: 0, b: 0 };
        let p = |c: SettingChange| plan_write(&intro, &c);
        assert_eq!(
            p(SettingChange::Dpi {
                dpi: Dpi { x: 800, y: 900 }
            })
            .unwrap(),
            WriteCall {
                iface: IFACE_DPI,
                method: "setDPI".into(),
                args: Args::Qq(800, 900)
            }
        );
        assert_eq!(
            p(SettingChange::DpiStages {
                stages: DpiStages {
                    active: 1,
                    stages: vec![Dpi { x: 400, y: 400 }]
                }
            })
            .unwrap()
            .args,
            Args::Stages(1, vec![(400, 400)])
        );
        assert_eq!(
            p(SettingChange::PollRate { hz: 500 }).unwrap().args,
            Args::Q(500)
        );
        let b = p(SettingChange::Brightness {
            zone: LightingZone::Main,
            value: 40.0,
        })
        .unwrap();
        assert_eq!(
            (b.iface, b.method.as_str()),
            (IFACE_BRIGHTNESS, "setBrightness")
        );
        let b = p(SettingChange::Brightness {
            zone: LightingZone::Logo,
            value: 40.0,
        })
        .unwrap();
        assert_eq!(
            (b.iface, b.method.as_str(), b.args),
            (
                "razer.device.lighting.logo",
                "setLogoBrightness",
                Args::D(40.0)
            )
        );
        let e = p(SettingChange::Effect {
            zone: LightingZone::Logo,
            effect: Effect::Static { color: red },
        })
        .unwrap();
        assert_eq!(
            (e.method.as_str(), e.args),
            ("setLogoStatic", Args::Y3(255, 0, 0))
        );
        let e = p(SettingChange::Effect {
            zone: LightingZone::Main,
            effect: Effect::Wave {
                direction: WaveDirection::Left,
            },
        })
        .unwrap();
        assert_eq!((e.method.as_str(), e.args), ("setWave", Args::I(WAVE_LEFT)));
        assert_eq!(
            p(SettingChange::IdleTime { seconds: 300 }).unwrap().args,
            Args::Q(300)
        );
        assert_eq!(
            p(SettingChange::LowBatteryThreshold { percent: 10 })
                .unwrap()
                .args,
            Args::Y(10)
        );
        // Not exposed by introspection.
        assert_eq!(
            p(SettingChange::Effect {
                zone: LightingZone::Main,
                effect: Effect::BreathRandom
            })
            .unwrap_err()
            .kind,
            ErrorKind::Unsupported
        );
        assert_eq!(
            p(SettingChange::Brightness {
                zone: LightingZone::Scroll,
                value: 1.0
            })
            .unwrap_err()
            .kind,
            ErrorKind::Unsupported
        );
        // Defensive range checks.
        assert_eq!(
            p(SettingChange::Dpi {
                dpi: Dpi { x: 70000, y: 1 }
            })
            .unwrap_err()
            .kind,
            ErrorKind::Invalid
        );
        assert_eq!(
            p(SettingChange::Brightness {
                zone: LightingZone::Main,
                value: f64::NAN
            })
            .unwrap_err()
            .kind,
            ErrorKind::Invalid
        );
        assert_eq!(
            p(SettingChange::LowBatteryThreshold { percent: 300 })
                .unwrap_err()
                .kind,
            ErrorKind::Invalid
        );
    }

    #[test]
    fn huntsman_effect_writes() {
        let intro = parse_introspection(HUNTSMAN_XML).unwrap();
        let red = Rgb { r: 255, g: 0, b: 0 };
        let blue = Rgb { r: 0, g: 0, b: 255 };
        let w = |effect| {
            plan_write(
                &intro,
                &SettingChange::Effect {
                    zone: LightingZone::Main,
                    effect,
                },
            )
            .unwrap()
        };
        assert_eq!(w(Effect::Spectrum).args, Args::Unit);
        assert_eq!(
            w(Effect::StarlightDual {
                color1: red,
                color2: blue,
                speed: 2
            })
            .args,
            Args::Y7(255, 0, 0, 0, 0, 255, 2)
        );
        assert_eq!(
            w(Effect::StarlightRandom { speed: 3 }).method,
            "setStarlightRandom"
        );
        assert_eq!(
            w(Effect::Reactive {
                color: red,
                speed: 4
            })
            .args,
            Args::Y4(255, 0, 0, 4)
        );
        assert_eq!(
            w(Effect::BreathDual {
                color1: red,
                color2: blue
            })
            .args,
            Args::Y6(255, 0, 0, 0, 0, 255)
        );
    }

    #[test]
    fn error_mapping() {
        let k = |n: &str| map_error_name(n, "Traceback ...").kind;
        assert_eq!(
            k("org.freedesktop.DBus.Error.ServiceUnknown"),
            ErrorKind::BackendUnavailable
        );
        assert_eq!(
            k("org.freedesktop.DBus.Error.NameHasNoOwner"),
            ErrorKind::BackendUnavailable
        );
        assert_eq!(
            k("org.freedesktop.DBus.Python.PermissionError"),
            ErrorKind::PermissionDenied
        );
        assert_eq!(
            k("org.freedesktop.DBus.Python.TimeoutError"),
            ErrorKind::Timeout
        );
        assert_eq!(k("org.freedesktop.DBus.Error.NoReply"), ErrorKind::Timeout);
        assert_eq!(
            k("org.freedesktop.DBus.Error.UnknownObject"),
            ErrorKind::Disconnected
        );
        assert_eq!(
            k("org.freedesktop.DBus.Error.UnknownMethod"),
            ErrorKind::Disconnected
        );
        assert_eq!(
            k("org.freedesktop.DBus.Python.RuntimeError"),
            ErrorKind::Invalid
        );
        assert_eq!(k("com.example.Weird"), ErrorKind::Internal);
        let e = map_error_name(
            "org.freedesktop.DBus.Python.PermissionError",
            "[Errno 13] Permission denied: '/sys/x'",
        );
        assert!(!e.message.contains("Errno"));
        assert!(e.detail.unwrap().contains("Errno 13"));
        let long = "é".repeat(5000);
        let e = map_error_name("x.y", &long);
        assert!(e.detail.unwrap().len() <= MAX_DETAIL + '…'.len_utf8());
    }

    #[test]
    fn device_timeout_is_timeout_not_disconnected() {
        let raw = "Traceback (most recent call last):\n  ...\nTimeoutError: [Errno 110] Connection timed out";
        for name in [
            "org.freedesktop.DBus.Python.TimeoutError",
            // Same Python error surfacing under its base class.
            "org.freedesktop.DBus.Python.OSError",
        ] {
            let e = map_error_name(name, raw);
            assert_eq!(e.kind, ErrorKind::Timeout, "{name}");
            assert_eq!(e.message, DEVICE_NO_ACK);
            assert!(!e.message.contains("asleep or switched off"));
            let d = e.detail.unwrap();
            assert!(d.contains(name) && d.contains("[Errno 110]"), "{d}");
        }
        // Other OSErrors stay Io; a vanished object stays Disconnected.
        assert_eq!(
            map_error_name("org.freedesktop.DBus.Python.OSError", "[Errno 5] I/O").kind,
            ErrorKind::Io
        );
        let gone = map_error_name("org.freedesktop.DBus.Error.UnknownMethod", "No such method");
        assert_eq!(gone.kind, ErrorKind::Disconnected);
        assert_eq!(gone.message, "The device is no longer available");
        // Non-Python errors mentioning a timeout are not reinterpreted.
        assert_eq!(
            map_error_name("org.freedesktop.DBus.Error.UnknownObject", "[Errno 110]").kind,
            ErrorKind::Disconnected
        );
    }

    #[test]
    fn zbus_error_mapping() {
        let e = zbus::Error::FDO(Box::new(zbus::fdo::Error::ServiceUnknown(
            "The name is not activatable".into(),
        )));
        let t = map_zbus_error(&e);
        assert_eq!(t.kind, ErrorKind::BackendUnavailable);
        assert!(t.detail.unwrap().contains("not activatable"));
        let e = zbus::Error::FDO(Box::new(zbus::fdo::Error::UnknownMethod("gone".into())));
        assert_eq!(map_zbus_error(&e).kind, ErrorKind::Disconnected);
        let e = zbus::Error::InputOutput(std::sync::Arc::new(std::io::Error::other("x")));
        assert_eq!(map_zbus_error(&e).kind, ErrorKind::BackendUnavailable);
        let e = zbus::Error::InputOutput(std::sync::Arc::new(std::io::Error::from(
            std::io::ErrorKind::TimedOut,
        )));
        assert_eq!(map_zbus_error(&e).kind, ErrorKind::Timeout);
        assert_eq!(
            map_zbus_error(&zbus::Error::InvalidReply).kind,
            ErrorKind::Internal
        );
    }
}
