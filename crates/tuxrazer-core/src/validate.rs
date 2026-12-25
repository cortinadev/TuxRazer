// SPDX-License-Identifier: GPL-3.0-or-later
//! Validation of writes against device capabilities, and of identifiers that
//! cross the IPC boundary.

use crate::types::*;

/// Maximum length of device and profile identifiers.
pub const MAX_ID_LEN: usize = 64;

/// Reactive effect speed range (OpenRazer: 1 fast – 4 slow).
pub const REACTIVE_SPEED: (u8, u8) = (1, 4);
/// Starlight effect speed range (OpenRazer: 1 fast – 3 slow).
pub const STARLIGHT_SPEED: (u8, u8) = (1, 3);

fn invalid(msg: impl Into<String>) -> TuxError {
    TuxError::new(ErrorKind::Invalid, msg)
}

fn unsupported(msg: impl Into<String>) -> TuxError {
    TuxError::new(ErrorKind::Unsupported, msg)
}

/// Checks an identifier: 1–64 chars of `[A-Za-z0-9_-]`.
pub fn validate_id(what: &str, id: &str) -> TuxResult<()> {
    if id.is_empty() || id.len() > MAX_ID_LEN {
        return Err(invalid(format!(
            "{what} must be 1–{MAX_ID_LEN} characters long"
        )));
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(invalid(format!(
            "{what} may only contain letters, digits, '_' and '-'"
        )));
    }
    Ok(())
}

pub fn validate_device_id(id: &str) -> TuxResult<()> {
    validate_id("Device id", id)
}

/// The kind of an effect value.
pub fn effect_kind(effect: &Effect) -> EffectKind {
    match effect {
        Effect::None => EffectKind::None,
        Effect::Static { .. } => EffectKind::Static,
        Effect::Spectrum => EffectKind::Spectrum,
        Effect::Wave { .. } => EffectKind::Wave,
        Effect::BreathSingle { .. } => EffectKind::BreathSingle,
        Effect::BreathDual { .. } => EffectKind::BreathDual,
        Effect::BreathRandom => EffectKind::BreathRandom,
        Effect::Reactive { .. } => EffectKind::Reactive,
        Effect::StarlightSingle { .. } => EffectKind::StarlightSingle,
        Effect::StarlightDual { .. } => EffectKind::StarlightDual,
        Effect::StarlightRandom { .. } => EffectKind::StarlightRandom,
    }
}

pub fn zone_caps(caps: &Capabilities, zone: LightingZone) -> Option<&LightingZoneCaps> {
    caps.lighting.iter().find(|z| z.zone == zone)
}

fn check_dpi(dpi_caps: &DpiCaps, dpi: &Dpi) -> TuxResult<()> {
    for (axis, v) in [("X", dpi.x), ("Y", dpi.y)] {
        if v < dpi_caps.min || v > dpi_caps.max {
            return Err(invalid(format!(
                "DPI {axis} {v} is outside {}–{}",
                dpi_caps.min, dpi_caps.max
            )));
        }
    }
    if !dpi_caps.separate_xy && dpi.x != dpi.y {
        return Err(unsupported("Separate X/Y DPI is not supported"));
    }
    Ok(())
}

fn check_speed(speed: Speed, (min, max): (u8, u8), what: &str) -> TuxResult<()> {
    if speed < min || speed > max {
        return Err(invalid(format!(
            "{what} speed {speed} is outside {min}–{max}"
        )));
    }
    Ok(())
}

fn check_range(v: u32, range: &RangeU32, what: &str) -> TuxResult<()> {
    if v < range.min || v > range.max {
        return Err(invalid(format!(
            "{what} {v} is outside {}–{}",
            range.min, range.max
        )));
    }
    Ok(())
}

/// Validates the parameters of an effect independently of any device.
pub fn validate_effect_params(effect: &Effect) -> TuxResult<()> {
    match effect {
        Effect::Reactive { speed, .. } => check_speed(*speed, REACTIVE_SPEED, "Reactive"),
        Effect::StarlightSingle { speed, .. }
        | Effect::StarlightDual { speed, .. }
        | Effect::StarlightRandom { speed } => check_speed(*speed, STARLIGHT_SPEED, "Starlight"),
        _ => Ok(()),
    }
}

/// Checks that `change` is supported by `caps` and that its values are in range.
/// Returns `Unsupported` for missing features and `Invalid` for bad values.
pub fn validate_change(caps: &Capabilities, change: &SettingChange) -> TuxResult<()> {
    match change {
        SettingChange::Dpi { dpi } => {
            let dc = caps
                .dpi
                .as_ref()
                .ok_or_else(|| unsupported("DPI is not configurable on this device"))?;
            check_dpi(dc, dpi)
        }
        SettingChange::DpiStages { stages } => {
            let dc = caps
                .dpi
                .as_ref()
                .ok_or_else(|| unsupported("DPI is not configurable on this device"))?;
            let max = dc
                .max_stages
                .ok_or_else(|| unsupported("DPI stages are not supported on this device"))?;
            let n = stages.stages.len();
            if n == 0 || n > usize::from(max) {
                return Err(invalid(format!("DPI stage count {n} is outside 1–{max}")));
            }
            if stages.active == 0 || usize::from(stages.active) > n {
                return Err(invalid(format!(
                    "Active DPI stage {} is outside 1–{n}",
                    stages.active
                )));
            }
            stages.stages.iter().try_for_each(|d| check_dpi(dc, d))
        }
        SettingChange::PollRate { hz } => {
            if caps.poll_rates.is_empty() {
                return Err(unsupported(
                    "Polling rate is not configurable on this device",
                ));
            }
            if !caps.poll_rates.contains(hz) {
                return Err(invalid(format!("Polling rate {hz} Hz is not supported")));
            }
            Ok(())
        }
        SettingChange::Brightness { zone, value } => {
            let zc = zone_caps(caps, *zone)
                .ok_or_else(|| unsupported(format!("Lighting zone {zone:?} does not exist")))?;
            if !zc.brightness {
                return Err(unsupported(format!(
                    "Brightness is not supported for zone {zone:?}"
                )));
            }
            if !value.is_finite() || !(0.0..=100.0).contains(value) {
                return Err(invalid("Brightness must be between 0 and 100"));
            }
            Ok(())
        }
        SettingChange::Effect { zone, effect } => {
            let zc = zone_caps(caps, *zone)
                .ok_or_else(|| unsupported(format!("Lighting zone {zone:?} does not exist")))?;
            let kind = effect_kind(effect);
            if !zc.effects.contains(&kind) {
                return Err(unsupported(format!(
                    "Effect {kind:?} is not supported for zone {zone:?}"
                )));
            }
            validate_effect_params(effect)
        }
        SettingChange::IdleTime { seconds } => {
            let r = caps
                .idle_time
                .as_ref()
                .ok_or_else(|| unsupported("Idle time is not configurable on this device"))?;
            check_range(*seconds, r, "Idle time")
        }
        SettingChange::LowBatteryThreshold { percent } => {
            let r = caps.low_battery_threshold.as_ref().ok_or_else(|| {
                unsupported("Low battery threshold is not configurable on this device")
            })?;
            check_range(*percent, r, "Low battery threshold")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

    fn mouse_caps() -> Capabilities {
        Capabilities {
            dpi: Some(DpiCaps {
                min: 100,
                max: 26000,
                step: 50,
                separate_xy: true,
                max_stages: Some(5),
            }),
            poll_rates: vec![125, 500, 1000],
            battery: true,
            charging_status: true,
            idle_time: Some(RangeU32 { min: 60, max: 900 }),
            low_battery_threshold: Some(RangeU32 { min: 5, max: 25 }),
            lighting: vec![LightingZoneCaps {
                zone: LightingZone::Logo,
                effects: vec![
                    EffectKind::None,
                    EffectKind::Static,
                    EffectKind::Reactive,
                    EffectKind::StarlightRandom,
                ],
                brightness: true,
            }],
        }
    }

    fn kind(r: TuxResult<()>) -> Option<ErrorKind> {
        r.err().map(|e| e.kind)
    }

    #[test]
    fn ids() {
        assert!(validate_device_id("XX1234567890").is_ok());
        assert!(validate_device_id("UNKNOWN_1532026B_0000").is_ok());
        assert!(validate_device_id("MOCK-1").is_ok());
        for bad in ["", "../etc", "a/b", "a b", "é", &"x".repeat(65)] {
            assert_eq!(
                kind(validate_device_id(bad)),
                Some(ErrorKind::Invalid),
                "{bad}"
            );
        }
        assert!(validate_device_id(&"x".repeat(64)).is_ok());
    }

    #[test]
    fn dpi() {
        let c = mouse_caps();
        let ok = |x, y| validate_change(&c, &SettingChange::Dpi { dpi: Dpi { x, y } });
        assert!(ok(100, 100).is_ok());
        assert!(ok(26000, 800).is_ok());
        assert_eq!(kind(ok(99, 100)), Some(ErrorKind::Invalid));
        assert_eq!(kind(ok(800, 26001)), Some(ErrorKind::Invalid));
        assert_eq!(
            kind(validate_change(
                &Capabilities::default(),
                &SettingChange::Dpi {
                    dpi: Dpi { x: 800, y: 800 }
                }
            )),
            Some(ErrorKind::Unsupported)
        );
        let mut c2 = mouse_caps();
        c2.dpi.as_mut().unwrap().separate_xy = false;
        let ch = |x, y| SettingChange::Dpi { dpi: Dpi { x, y } };
        assert!(validate_change(&c2, &ch(800, 800)).is_ok());
        assert_eq!(
            kind(validate_change(&c2, &ch(800, 900))),
            Some(ErrorKind::Unsupported)
        );
    }

    #[test]
    fn dpi_stages() {
        let c = mouse_caps();
        let st = |active, v: &[u32]| SettingChange::DpiStages {
            stages: DpiStages {
                active,
                stages: v.iter().map(|&x| Dpi { x, y: x }).collect(),
            },
        };
        assert!(validate_change(&c, &st(1, &[800])).is_ok());
        assert!(validate_change(&c, &st(5, &[400, 800, 1600, 3200, 6400])).is_ok());
        assert_eq!(
            kind(validate_change(&c, &st(1, &[]))),
            Some(ErrorKind::Invalid)
        );
        assert_eq!(
            kind(validate_change(
                &c,
                &st(1, &[1, 2, 3, 4, 5, 6].map(|x| x * 100))
            )),
            Some(ErrorKind::Invalid)
        );
        assert_eq!(
            kind(validate_change(&c, &st(0, &[800]))),
            Some(ErrorKind::Invalid)
        );
        assert_eq!(
            kind(validate_change(&c, &st(2, &[800]))),
            Some(ErrorKind::Invalid)
        );
        assert_eq!(
            kind(validate_change(&c, &st(1, &[800, 50]))),
            Some(ErrorKind::Invalid)
        );
        let mut c2 = mouse_caps();
        c2.dpi.as_mut().unwrap().max_stages = None;
        assert_eq!(
            kind(validate_change(&c2, &st(1, &[800]))),
            Some(ErrorKind::Unsupported)
        );
    }

    #[test]
    fn poll_rate() {
        let c = mouse_caps();
        assert!(validate_change(&c, &SettingChange::PollRate { hz: 500 }).is_ok());
        assert_eq!(
            kind(validate_change(&c, &SettingChange::PollRate { hz: 250 })),
            Some(ErrorKind::Invalid)
        );
        assert_eq!(
            kind(validate_change(
                &Capabilities::default(),
                &SettingChange::PollRate { hz: 1000 }
            )),
            Some(ErrorKind::Unsupported)
        );
    }

    #[test]
    fn brightness() {
        let c = mouse_caps();
        let b = |zone, value| validate_change(&c, &SettingChange::Brightness { zone, value });
        assert!(b(LightingZone::Logo, 0.0).is_ok());
        assert!(b(LightingZone::Logo, 100.0).is_ok());
        assert!(b(LightingZone::Logo, 42.5).is_ok());
        for v in [-0.1, 100.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                kind(b(LightingZone::Logo, v)),
                Some(ErrorKind::Invalid),
                "{v}"
            );
        }
        assert_eq!(
            kind(b(LightingZone::Main, 50.0)),
            Some(ErrorKind::Unsupported)
        );
        let mut c2 = mouse_caps();
        c2.lighting[0].brightness = false;
        assert_eq!(
            kind(validate_change(
                &c2,
                &SettingChange::Brightness {
                    zone: LightingZone::Logo,
                    value: 50.0
                }
            )),
            Some(ErrorKind::Unsupported)
        );
    }

    #[test]
    fn effects() {
        let c = mouse_caps();
        let e = |zone, effect| validate_change(&c, &SettingChange::Effect { zone, effect });
        assert!(e(LightingZone::Logo, Effect::Static { color: RED }).is_ok());
        assert!(e(LightingZone::Logo, Effect::None).is_ok());
        assert_eq!(
            kind(e(LightingZone::Logo, Effect::Spectrum)),
            Some(ErrorKind::Unsupported)
        );
        assert_eq!(
            kind(e(LightingZone::Scroll, Effect::None)),
            Some(ErrorKind::Unsupported)
        );
        for (speed, ok) in [(0, false), (1, true), (4, true), (5, false)] {
            let r = e(LightingZone::Logo, Effect::Reactive { color: RED, speed });
            assert_eq!(r.is_ok(), ok, "reactive {speed}");
        }
        for (speed, ok) in [(0, false), (1, true), (3, true), (4, false)] {
            let r = e(LightingZone::Logo, Effect::StarlightRandom { speed });
            assert_eq!(r.is_ok(), ok, "starlight {speed}");
        }
    }

    #[test]
    fn effect_params_standalone() {
        assert!(
            validate_effect_params(&Effect::StarlightDual {
                color1: RED,
                color2: RED,
                speed: 4
            })
            .is_err()
        );
        assert!(
            validate_effect_params(&Effect::StarlightSingle {
                color: RED,
                speed: 2
            })
            .is_ok()
        );
        assert!(validate_effect_params(&Effect::Spectrum).is_ok());
    }

    #[test]
    fn idle_and_threshold() {
        let c = mouse_caps();
        let i = |seconds| validate_change(&c, &SettingChange::IdleTime { seconds });
        assert!(i(60).is_ok());
        assert!(i(900).is_ok());
        assert_eq!(kind(i(59)), Some(ErrorKind::Invalid));
        assert_eq!(kind(i(901)), Some(ErrorKind::Invalid));
        let t = |percent| validate_change(&c, &SettingChange::LowBatteryThreshold { percent });
        assert!(t(5).is_ok());
        assert!(t(25).is_ok());
        assert_eq!(kind(t(4)), Some(ErrorKind::Invalid));
        assert_eq!(kind(t(26)), Some(ErrorKind::Invalid));
        let none = Capabilities::default();
        assert_eq!(
            kind(validate_change(
                &none,
                &SettingChange::IdleTime { seconds: 300 }
            )),
            Some(ErrorKind::Unsupported)
        );
        assert_eq!(
            kind(validate_change(
                &none,
                &SettingChange::LowBatteryThreshold { percent: 10 }
            )),
            Some(ErrorKind::Unsupported)
        );
    }

    #[test]
    fn effect_kind_roundtrip() {
        assert_eq!(effect_kind(&Effect::BreathRandom), EffectKind::BreathRandom);
        assert_eq!(
            effect_kind(&Effect::Wave {
                direction: WaveDirection::Left
            }),
            EffectKind::Wave
        );
    }
}
