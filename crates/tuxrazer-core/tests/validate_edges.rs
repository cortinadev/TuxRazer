// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 1: `validate_change` edge cases.

use tuxrazer_core::validate::*;
use tuxrazer_core::*;

const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

fn caps() -> Capabilities {
    Capabilities {
        dpi: Some(DpiCaps {
            min: 100,
            max: 26000,
            step: 50,
            separate_xy: false,
            max_stages: Some(5),
        }),
        poll_rates: vec![125, 500, 1000],
        battery: true,
        charging_status: false,
        idle_time: Some(RangeU32 { min: 60, max: 900 }),
        low_battery_threshold: Some(RangeU32 { min: 5, max: 25 }),
        lighting: vec![LightingZoneCaps {
            zone: LightingZone::Main,
            effects: vec![
                EffectKind::Static,
                EffectKind::Reactive,
                EffectKind::StarlightSingle,
                EffectKind::StarlightDual,
                EffectKind::StarlightRandom,
            ],
            brightness: true,
        }],
    }
}

fn kind(r: TuxResult<()>) -> Option<ErrorKind> {
    r.err().map(|e| e.kind)
}

fn dpi(x: u32, y: u32) -> SettingChange {
    SettingChange::Dpi { dpi: Dpi { x, y } }
}

fn bright(value: f64) -> SettingChange {
    SettingChange::Brightness {
        zone: LightingZone::Main,
        value,
    }
}

fn effect(e: Effect) -> SettingChange {
    SettingChange::Effect {
        zone: LightingZone::Main,
        effect: e,
    }
}

fn stages(active: u8, n: usize) -> SettingChange {
    SettingChange::DpiStages {
        stages: DpiStages {
            active,
            stages: vec![Dpi { x: 800, y: 800 }; n],
        },
    }
}

#[test]
fn dpi_bounds() {
    let c = caps();
    for (v, ok) in [
        (0, false),
        (99, false), // min - 1
        (100, true), // min
        (26000, true),
        (26001, false), // max + 1
        (u32::MAX, false),
    ] {
        let got = kind(validate_change(&c, &dpi(v, v)));
        if ok {
            assert_eq!(got, None, "dpi {v}");
        } else {
            assert_eq!(got, Some(ErrorKind::Invalid), "dpi {v}");
        }
    }
    // Only one axis out of range.
    assert_eq!(
        kind(validate_change(&c, &dpi(800, u32::MAX))),
        Some(ErrorKind::Invalid)
    );
    // Separate X/Y on a device without it.
    assert_eq!(
        kind(validate_change(&c, &dpi(800, 1600))),
        Some(ErrorKind::Unsupported)
    );
    // No DPI at all.
    let none = Capabilities::default();
    assert_eq!(
        kind(validate_change(&none, &dpi(800, 800))),
        Some(ErrorKind::Unsupported)
    );
}

#[test]
fn dpi_stage_counts() {
    let c = caps();
    assert_eq!(kind(validate_change(&c, &stages(1, 1))), None);
    assert_eq!(kind(validate_change(&c, &stages(5, 5))), None);
    assert_eq!(
        kind(validate_change(&c, &stages(1, 0))),
        Some(ErrorKind::Invalid),
        "zero stages"
    );
    assert_eq!(
        kind(validate_change(&c, &stages(1, 6))),
        Some(ErrorKind::Invalid),
        "max + 1 stages"
    );
    assert_eq!(
        kind(validate_change(&c, &stages(0, 3))),
        Some(ErrorKind::Invalid),
        "active 0"
    );
    assert_eq!(
        kind(validate_change(&c, &stages(4, 3))),
        Some(ErrorKind::Invalid),
        "active > count"
    );
    assert_eq!(
        kind(validate_change(&c, &stages(255, 300))),
        Some(ErrorKind::Invalid)
    );
    // One stage out of range spoils the set.
    let bad = SettingChange::DpiStages {
        stages: DpiStages {
            active: 1,
            stages: vec![Dpi { x: 800, y: 800 }, Dpi { x: 0, y: 0 }],
        },
    };
    assert_eq!(kind(validate_change(&c, &bad)), Some(ErrorKind::Invalid));
    // Stages unsupported.
    let mut no_stages = caps();
    no_stages.dpi.as_mut().unwrap().max_stages = None;
    assert_eq!(
        kind(validate_change(&no_stages, &stages(1, 1))),
        Some(ErrorKind::Unsupported)
    );
}

#[test]
fn brightness_floats() {
    let c = caps();
    for v in [0.0, -0.0, 0.0001, 50.5, 99.9999, 100.0] {
        assert_eq!(kind(validate_change(&c, &bright(v))), None, "{v}");
    }
    for v in [
        f64::NAN,
        -f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        100.0001,
        100.0 + f64::EPSILON * 100.0,
        -0.0001,
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE - 1.0,
    ] {
        assert_eq!(
            kind(validate_change(&c, &bright(v))),
            Some(ErrorKind::Invalid),
            "{v}"
        );
    }
}

#[test]
fn unsupported_zone_or_effect() {
    let c = caps();
    let logo = SettingChange::Brightness {
        zone: LightingZone::Logo,
        value: 50.0,
    };
    assert_eq!(
        kind(validate_change(&c, &logo)),
        Some(ErrorKind::Unsupported)
    );
    let logo_fx = SettingChange::Effect {
        zone: LightingZone::Logo,
        effect: Effect::Static { color: RED },
    };
    assert_eq!(
        kind(validate_change(&c, &logo_fx)),
        Some(ErrorKind::Unsupported)
    );
    assert_eq!(
        kind(validate_change(&c, &effect(Effect::Spectrum))),
        Some(ErrorKind::Unsupported)
    );
    // Zone exists without brightness.
    let mut nb = caps();
    nb.lighting[0].brightness = false;
    assert_eq!(
        kind(validate_change(&nb, &bright(10.0))),
        Some(ErrorKind::Unsupported)
    );
    // Unsupported beats invalid: a bad value on a missing zone says Unsupported.
    let missing_nan = SettingChange::Brightness {
        zone: LightingZone::Scroll,
        value: f64::NAN,
    };
    assert_eq!(
        kind(validate_change(&c, &missing_nan)),
        Some(ErrorKind::Unsupported)
    );
}

#[test]
fn speed_bounds() {
    let c = caps();
    for (s, ok) in [(0, false), (1, true), (4, true), (5, false), (255, false)] {
        let r = validate_change(
            &c,
            &effect(Effect::Reactive {
                color: RED,
                speed: s,
            }),
        );
        assert_eq!(r.is_ok(), ok, "reactive speed {s}");
    }
    for (s, ok) in [(0, false), (1, true), (3, true), (4, false)] {
        for e in [
            Effect::StarlightSingle {
                color: RED,
                speed: s,
            },
            Effect::StarlightDual {
                color1: RED,
                color2: RED,
                speed: s,
            },
            Effect::StarlightRandom { speed: s },
        ] {
            let r = validate_change(&c, &effect(e.clone()));
            assert_eq!(r.is_ok(), ok, "{e:?}");
            assert_eq!(validate_effect_params(&e).is_ok(), ok, "{e:?}");
        }
    }
    assert_eq!(REACTIVE_SPEED, (1, 4));
    assert_eq!(STARLIGHT_SPEED, (1, 3));
}

#[test]
fn poll_rate_idle_and_threshold() {
    let c = caps();
    assert!(validate_change(&c, &SettingChange::PollRate { hz: 500 }).is_ok());
    for hz in [0, 250, 8000, u32::MAX] {
        assert_eq!(
            kind(validate_change(&c, &SettingChange::PollRate { hz })),
            Some(ErrorKind::Invalid),
            "{hz}"
        );
    }
    for (s, ok) in [
        (59, false),
        (60, true),
        (900, true),
        (901, false),
        (u32::MAX, false),
    ] {
        assert_eq!(
            validate_change(&c, &SettingChange::IdleTime { seconds: s }).is_ok(),
            ok,
            "idle {s}"
        );
    }
    for (p, ok) in [(4, false), (5, true), (25, true), (26, false)] {
        assert_eq!(
            validate_change(&c, &SettingChange::LowBatteryThreshold { percent: p }).is_ok(),
            ok,
            "threshold {p}"
        );
    }
    let none = Capabilities::default();
    for ch in [
        SettingChange::PollRate { hz: 500 },
        SettingChange::IdleTime { seconds: 60 },
        SettingChange::LowBatteryThreshold { percent: 5 },
    ] {
        assert_eq!(
            kind(validate_change(&none, &ch)),
            Some(ErrorKind::Unsupported),
            "{ch:?}"
        );
    }
}

#[test]
fn error_messages_are_user_presentable() {
    let c = caps();
    let e = validate_change(&c, &dpi(u32::MAX, u32::MAX)).unwrap_err();
    assert!(e.message.contains("4294967295"), "{}", e.message);
    assert!(e.detail.is_none());
}

#[test]
fn ids() {
    for bad in [
        "", "../x", "..", ".", "a/b", "a\\b", "a\0b", "a.json", "ñandú", "😀", " a", "a\n",
    ] {
        assert_eq!(
            kind(validate_device_id(bad)),
            Some(ErrorKind::Invalid),
            "{bad:?}"
        );
    }
    assert!(validate_device_id(&"a".repeat(MAX_ID_LEN)).is_ok());
    assert!(validate_device_id(&"a".repeat(MAX_ID_LEN + 1)).is_err());
    // Multi-byte chars are rejected before length could be miscounted.
    assert!(validate_device_id(&"é".repeat(20)).is_err());
}
