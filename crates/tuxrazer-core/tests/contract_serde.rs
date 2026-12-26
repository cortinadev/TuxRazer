// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 1: JSON contract of every IPC type (round-trip, camelCase keys,
//! `kind` tags on data-carrying enums).

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fmt::Debug;
use tuxrazer_core::*;

const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };

/// Serializes, checks every object key is camelCase, deserializes and
/// compares. Returns the JSON for further assertions.
fn roundtrip<T>(v: &T) -> Value
where
    T: Serialize + DeserializeOwned + PartialEq + Debug,
{
    let json = serde_json::to_value(v).expect("serialize");
    assert_camel_keys(&json, &format!("{v:?}"));
    let back: T = serde_json::from_value(json.clone()).expect("deserialize");
    assert_eq!(&back, v, "round-trip changed the value; json = {json}");
    // Also through a string (what Tauri actually does).
    let s = serde_json::to_string(v).unwrap();
    let back2: T = serde_json::from_str(&s).unwrap();
    assert_eq!(&back2, v);
    json
}

fn assert_camel_keys(v: &Value, ctx: &str) {
    match v {
        Value::Object(m) => {
            for (k, child) in m {
                assert!(
                    !k.contains('_')
                        && !k.contains('-')
                        && k.chars().next().is_some_and(|c| c.is_ascii_lowercase()),
                    "key {k:?} is not camelCase in {ctx}"
                );
                assert_camel_keys(child, ctx);
            }
        }
        Value::Array(a) => a.iter().for_each(|c| assert_camel_keys(c, ctx)),
        _ => {}
    }
}

fn kind_of(v: &Value) -> &str {
    v.get("kind")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no string `kind` tag in {v}"))
}

fn caps() -> Capabilities {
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
            zone: LightingZone::FastCharging,
            effects: vec![EffectKind::BreathDual, EffectKind::StarlightRandom],
            brightness: true,
        }],
    }
}

fn device() -> Device {
    Device {
        id: "XX0000000000001".into(),
        name: "Razer Test".into(),
        kind: DeviceKind::Mouse,
        vid_pid: Some(VidPid {
            vid: 0x1532,
            pid: 0x00a4,
        }),
        firmware: Some("v1.0".into()),
        backend: "mock".into(),
        capabilities: caps(),
        connection: ConnectionKind::Unknown,
        parent_id: None,
    }
}

fn state() -> DeviceState {
    DeviceState {
        dpi: Some(Dpi { x: 800, y: 1600 }),
        dpi_stages: Some(DpiStages {
            active: 2,
            stages: vec![Dpi { x: 400, y: 400 }, Dpi { x: 800, y: 1600 }],
        }),
        poll_rate: Some(1000),
        battery: Some(BatteryState {
            percent: 42.5,
            charging: Some(true),
        }),
        idle_time: Some(300),
        low_battery_threshold: Some(10),
        lighting: vec![ZoneState {
            zone: LightingZone::FullyCharged,
            brightness: Some(33.25),
            effect: Some(Effect::BreathDual {
                color1: RED,
                color2: BLUE,
            }),
        }],
    }
}

fn all_effects() -> Vec<Effect> {
    vec![
        Effect::None,
        Effect::Static { color: RED },
        Effect::Spectrum,
        Effect::Wave {
            direction: WaveDirection::Left,
        },
        Effect::Wave {
            direction: WaveDirection::Right,
        },
        Effect::BreathSingle { color: RED },
        Effect::BreathDual {
            color1: RED,
            color2: BLUE,
        },
        Effect::BreathRandom,
        Effect::Reactive {
            color: RED,
            speed: 2,
        },
        Effect::StarlightSingle {
            color: BLUE,
            speed: 1,
        },
        Effect::StarlightDual {
            color1: RED,
            color2: BLUE,
            speed: 3,
        },
        Effect::StarlightRandom { speed: 2 },
    ]
}

fn all_changes() -> Vec<SettingChange> {
    vec![
        SettingChange::Dpi {
            dpi: Dpi { x: 100, y: 200 },
        },
        SettingChange::DpiStages {
            stages: DpiStages {
                active: 1,
                stages: vec![Dpi { x: 400, y: 400 }],
            },
        },
        SettingChange::PollRate { hz: 500 },
        SettingChange::Brightness {
            zone: LightingZone::Main,
            value: 12.5,
        },
        SettingChange::Effect {
            zone: LightingZone::Logo,
            effect: Effect::Static { color: RED },
        },
        SettingChange::IdleTime { seconds: 60 },
        SettingChange::LowBatteryThreshold { percent: 5 },
    ]
}

fn status(available: bool) -> BackendStatus {
    BackendStatus {
        backend: "openrazer".into(),
        available,
        version: available.then(|| "3.12.5".into()),
        detail: (!available).then(|| "down".into()),
    }
}

#[test]
fn effect_roundtrip_and_tags() {
    let expected = [
        "none",
        "static",
        "spectrum",
        "wave",
        "wave",
        "breathSingle",
        "breathDual",
        "breathRandom",
        "reactive",
        "starlightSingle",
        "starlightDual",
        "starlightRandom",
    ];
    for (e, tag) in all_effects().iter().zip(expected) {
        let j = roundtrip(e);
        assert_eq!(kind_of(&j), tag);
    }
    // Exact wire shape of a few variants (the TS side relies on it).
    assert_eq!(
        serde_json::to_value(Effect::None).unwrap(),
        json!({"kind": "none"})
    );
    assert_eq!(
        serde_json::to_value(Effect::StarlightDual {
            color1: RED,
            color2: BLUE,
            speed: 3
        })
        .unwrap(),
        json!({"kind": "starlightDual", "color1": {"r":255,"g":0,"b":0}, "color2": {"r":0,"g":0,"b":255}, "speed": 3})
    );
    assert_eq!(
        serde_json::to_value(Effect::Wave {
            direction: WaveDirection::Left
        })
        .unwrap(),
        json!({"kind": "wave", "direction": "left"})
    );
}

#[test]
fn setting_change_roundtrip_and_tags() {
    let expected = [
        "dpi",
        "dpiStages",
        "pollRate",
        "brightness",
        "effect",
        "idleTime",
        "lowBatteryThreshold",
    ];
    for (c, tag) in all_changes().iter().zip(expected) {
        let j = roundtrip(c);
        assert_eq!(kind_of(&j), tag);
    }
    assert_eq!(
        serde_json::to_value(SettingChange::Brightness {
            zone: LightingZone::FastCharging,
            value: 50.0
        })
        .unwrap(),
        json!({"kind": "brightness", "zone": "fastCharging", "value": 50.0})
    );
    assert_eq!(
        serde_json::to_value(SettingChange::LowBatteryThreshold { percent: 7 }).unwrap(),
        json!({"kind": "lowBatteryThreshold", "percent": 7})
    );
    // Nested tagged enum inside a tagged enum.
    let j = serde_json::to_value(SettingChange::Effect {
        zone: LightingZone::Main,
        effect: Effect::Reactive {
            color: RED,
            speed: 4,
        },
    })
    .unwrap();
    assert_eq!(j["kind"], "effect");
    assert_eq!(j["effect"]["kind"], "reactive");
}

#[test]
fn device_event_roundtrip_and_tags() {
    let events = [
        (DeviceEvent::Added { device: device() }, "added"),
        (DeviceEvent::Removed { id: "XX1".into() }, "removed"),
        (
            DeviceEvent::StateChanged {
                id: "XX1".into(),
                state: state(),
            },
            "stateChanged",
        ),
        (
            DeviceEvent::BackendDown {
                status: status(false),
            },
            "backendDown",
        ),
        (
            DeviceEvent::BackendUp {
                status: status(true),
            },
            "backendUp",
        ),
    ];
    for (e, tag) in events {
        let j = roundtrip(&e);
        assert_eq!(kind_of(&j), tag);
    }
}

#[test]
fn structs_roundtrip_camel_case() {
    let d = roundtrip(&device());
    assert!(d.get("vidPid").is_some());
    assert_eq!(d["kind"], "mouse"); // plain enum field named `kind`
    let c = &d["capabilities"];
    for k in [
        "pollRates",
        "chargingStatus",
        "idleTime",
        "lowBatteryThreshold",
    ] {
        assert!(c.get(k).is_some(), "capabilities.{k} missing: {c}");
    }
    assert_eq!(c["dpi"]["separateXy"], true);
    assert_eq!(c["dpi"]["maxStages"], 5);

    let s = roundtrip(&state());
    for k in ["dpiStages", "pollRate", "idleTime", "lowBatteryThreshold"] {
        assert!(s.get(k).is_some(), "state.{k} missing: {s}");
    }
    assert_eq!(s["lighting"][0]["zone"], "fullyCharged");

    roundtrip(&DeviceState::default());
    roundtrip(&Capabilities::default());
    roundtrip(&status(true));
    roundtrip(&status(false));
    roundtrip(&VidPid { vid: 0, pid: 65535 });
    roundtrip(&RangeU32 {
        min: 0,
        max: u32::MAX,
    });

    let profile = Profile {
        schema_version: PROFILE_SCHEMA_VERSION,
        id: "p1".into(),
        name: "Gaming ✓".into(),
        device_id: None,
        vid_pid: None,
        settings: all_changes(),
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-02T00:00:00Z".into(),
    };
    let p = roundtrip(&profile);
    for k in ["schemaVersion", "deviceId", "createdAt", "updatedAt"] {
        assert!(p.get(k).is_some(), "profile.{k} missing: {p}");
    }

    let err = TuxError::new(ErrorKind::PermissionDenied, "no").with_detail("Traceback ...");
    let e = roundtrip(&err);
    assert_eq!(e["kind"], "permissionDenied");

    let report = ApplyReport {
        applied: vec![SettingChange::PollRate { hz: 500 }],
        unchanged: vec![SettingChange::IdleTime { seconds: 60 }],
        failed: vec![FailedChange {
            change: SettingChange::Dpi {
                dpi: Dpi { x: 1, y: 1 },
            },
            error: TuxError::new(ErrorKind::Invalid, "bad"),
        }],
    };
    roundtrip(&report);

    let diag = DiagnosticReport {
        distro: Distro::OpenSuse,
        checks: vec![DiagnosticCheck {
            id: "daemon.running".into(),
            title: "Daemon".into(),
            status: CheckStatus::Skipped,
            detail: "x".into(),
            fix: Some(FixHint {
                summary: "s".into(),
                commands: vec!["systemctl --user start openrazer-daemon".into()],
                requires_root: true,
            }),
        }],
        generated_at: "2026-01-01T00:00:00Z".into(),
    };
    let j = roundtrip(&diag);
    assert_eq!(j["distro"], "openSuse");
    assert_eq!(j["checks"][0]["fix"]["requiresRoot"], true);
}

#[test]
fn unit_enums_are_camel_case_strings() {
    let kinds = [
        (ErrorKind::BackendUnavailable, "backendUnavailable"),
        (ErrorKind::PermissionDenied, "permissionDenied"),
        (ErrorKind::Unsupported, "unsupported"),
        (ErrorKind::Disconnected, "disconnected"),
        (ErrorKind::Invalid, "invalid"),
        (ErrorKind::NotFound, "notFound"),
        (ErrorKind::Timeout, "timeout"),
        (ErrorKind::Io, "io"),
        (ErrorKind::Internal, "internal"),
    ];
    for (k, s) in kinds {
        assert_eq!(serde_json::to_value(k).unwrap(), json!(s));
        roundtrip(&k);
    }
    let effect_kinds = [
        (EffectKind::BreathSingle, "breathSingle"),
        (EffectKind::StarlightRandom, "starlightRandom"),
        (EffectKind::None, "none"),
    ];
    for (k, s) in effect_kinds {
        assert_eq!(serde_json::to_value(k).unwrap(), json!(s));
    }
    for z in [
        LightingZone::Main,
        LightingZone::Logo,
        LightingZone::Scroll,
        LightingZone::Backlight,
        LightingZone::Left,
        LightingZone::Right,
        LightingZone::Charging,
        LightingZone::FastCharging,
        LightingZone::FullyCharged,
    ] {
        roundtrip(&z);
    }
    for k in [
        DeviceKind::Keyboard,
        DeviceKind::Mouse,
        DeviceKind::Mousemat,
        DeviceKind::Headset,
        DeviceKind::Keypad,
        DeviceKind::Accessory,
        DeviceKind::Unknown,
    ] {
        roundtrip(&k);
    }
    for c in [
        CheckStatus::Pass,
        CheckStatus::Warn,
        CheckStatus::Fail,
        CheckStatus::Skipped,
    ] {
        roundtrip(&c);
    }
}

#[test]
fn rejects_snake_case_and_unknown_tags() {
    // snake_case input must not silently deserialize.
    let bad = json!({"kind": "poll_rate", "hz": 500});
    assert!(serde_json::from_value::<SettingChange>(bad).is_err());
    let bad = json!({"kind": "lowBatteryThreshold", "low_battery_threshold": 5});
    assert!(serde_json::from_value::<SettingChange>(bad).is_err());
    let bad = json!({"kind": "rainbow"});
    assert!(serde_json::from_value::<Effect>(bad).is_err());
    let missing_tag = json!({"hz": 500});
    assert!(serde_json::from_value::<SettingChange>(missing_tag).is_err());
    // Out-of-range numbers for narrow types are rejected by serde.
    let bad = json!({"r": 256, "g": 0, "b": 0});
    assert!(serde_json::from_value::<Rgb>(bad).is_err());
    let bad = json!({"kind": "starlightRandom", "speed": -1});
    assert!(serde_json::from_value::<Effect>(bad).is_err());
}

/// Documents a contract edge: non-finite floats cannot cross the JSON
/// boundary. serde_json writes NaN as `null`, which then fails to parse
/// back into `SettingChange::Brightness`. The UI can never send NaN, so this
/// is informational.
#[test]
fn nan_brightness_does_not_survive_json() {
    let c = SettingChange::Brightness {
        zone: LightingZone::Main,
        value: f64::NAN,
    };
    let j = serde_json::to_value(&c).unwrap();
    assert_eq!(j["value"], Value::Null);
    assert!(serde_json::from_value::<SettingChange>(j).is_err());
    // In a DeviceState a NaN brightness degrades to "unknown".
    let z = ZoneState {
        zone: LightingZone::Main,
        brightness: Some(f64::NAN),
        effect: None,
    };
    let back: ZoneState = serde_json::from_value(serde_json::to_value(&z).unwrap()).unwrap();
    assert_eq!(back.brightness, None);
}

#[test]
fn ipc_constants() {
    assert_eq!(ipc::DEVICE_EVENT, "tuxrazer://device-event");
    assert_eq!(ipc::PROVIDER_ENV, "TUXRAZER_PROVIDER");
}

#[test]
fn tux_error_display_and_builder() {
    let e = TuxError::new(ErrorKind::Timeout, "slow");
    assert_eq!(e.detail, None);
    assert_eq!(e.to_string(), "Timeout: slow");
    let e = e.with_detail("d");
    assert_eq!(e.detail.as_deref(), Some("d"));
}

#[test]
fn device_connection_and_parent() {
    for (c, s) in [
        (ConnectionKind::Wired, "wired"),
        (ConnectionKind::Wireless, "wireless"),
        (ConnectionKind::Docked, "docked"),
        (ConnectionKind::Bluetooth, "bluetooth"),
        (ConnectionKind::Unknown, "unknown"),
    ] {
        assert_eq!(serde_json::to_value(c).unwrap(), json!(s));
        roundtrip(&c);
    }
    let mut d = device();
    d.connection = ConnectionKind::Docked;
    d.parent_id = Some("XX0000000000002".into());
    let j = roundtrip(&d);
    assert_eq!(j["connection"], "docked");
    assert_eq!(j["parentId"], "XX0000000000002");
    // Older payloads without the new fields still deserialize.
    let mut old = serde_json::to_value(device()).unwrap();
    let obj = old.as_object_mut().unwrap();
    obj.remove("connection");
    obj.remove("parentId");
    let back: Device = serde_json::from_value(old).unwrap();
    assert_eq!(back.connection, ConnectionKind::Unknown);
    assert_eq!(back.parent_id, None);
}

#[test]
fn remap_driver_mode_fields_default() {
    use tuxrazer_core::remap::*;
    // JSON from before the DPI-button fields still parses.
    let input: RemapInput = serde_json::from_value(json!({
        "code": "BTN_SIDE", "kind": "mouseButton", "label": "Side", "gestureCapable": true
    }))
    .unwrap();
    assert!(!input.requires_driver_mode);
    let st: DeviceRemapState = serde_json::from_value(json!({
        "deviceId": "X", "group": null, "inputs": [], "activeProfileId": null,
        "injectionState": null
    }))
    .unwrap();
    assert_eq!(st.driver_mode, None);
    assert!(!st.preset_stale);
    assert_eq!(st.dpi_cycle_note, None);
    let st = DeviceRemapState {
        driver_mode: Some(true),
        preset_stale: true,
        dpi_cycle_note: Some("n".into()),
        inputs: vec![RemapInput {
            requires_driver_mode: true,
            ..input
        }],
        ..st
    };
    let v = roundtrip(&st);
    assert_eq!(v["driverMode"], json!(true));
    assert_eq!(v["presetStale"], json!(true));
    assert_eq!(v["inputs"][0]["requiresDriverMode"], json!(true));
}
