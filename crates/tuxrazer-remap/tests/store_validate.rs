// SPDX-License-Identifier: GPL-3.0-or-later
//! Remap profile store and validator.

use std::fs;
use tuxrazer_core::ErrorKind;
use tuxrazer_core::remap::*;
use tuxrazer_remap::store::{RemapStore, migrate, parse_remap_profile};
use tuxrazer_remap::validate::{check_profile, validate_profile};

fn keys(k: &[&str]) -> KeyCombo {
    k.iter().map(|s| s.to_string()).collect()
}

fn profile(bindings: Vec<Binding>) -> RemapProfile {
    RemapProfile {
        schema_version: REMAP_SCHEMA_VERSION,
        id: String::new(),
        name: " Gaming ".into(),
        device_id: "XXCOBRA000001".into(),
        bindings,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn bind(input: &str, action: RemapAction) -> Binding {
    Binding {
        input: input.into(),
        action,
    }
}

fn mouse_inputs() -> Vec<RemapInput> {
    [
        ("BTN_LEFT", false),
        ("BTN_RIGHT", false),
        ("BTN_MIDDLE", true),
        ("BTN_SIDE", true),
    ]
    .into_iter()
    .map(|(c, g)| RemapInput {
        code: c.into(),
        kind: InputKind::MouseButton,
        label: c.into(),
        gesture_capable: g,
        requires_driver_mode: false,
    })
    .collect()
}

fn gesture(threshold: u32, up: GestureAction) -> RemapAction {
    RemapAction::Gesture {
        gesture: Gesture {
            threshold,
            up,
            down: GestureAction::Nothing,
            left: GestureAction::Nothing,
            right: GestureAction::Nothing,
            click: GestureAction::Original,
        },
    }
}

#[test]
fn store_roundtrip_and_upsert() {
    let dir = tempfile::tempdir().unwrap();
    let store = RemapStore::new(dir.path().join("remaps"));
    assert!(store.list(None).unwrap().is_empty());
    let p = profile(vec![bind(
        "BTN_SIDE",
        RemapAction::Keys {
            combo: keys(&["KEY_BACK"]),
        },
    )]);
    let saved = store.save(&p).unwrap();
    assert!(saved.id.starts_with('r'));
    assert_eq!(saved.name, "Gaming");
    assert!(!saved.created_at.is_empty());
    let path = store.dir().join(format!("{}.json", saved.id));
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );

    // Upsert keeps createdAt even if the caller sends another one.
    let mut again = saved.clone();
    again.created_at = "1999-01-01T00:00:00Z".into();
    again.name = "Renamed".into();
    let again = store.save(&again).unwrap();
    assert_eq!(again.created_at, saved.created_at);
    assert_eq!(store.load(&saved.id).unwrap().name, "Renamed");

    // Device filter.
    let mut other = profile(vec![]);
    other.device_id = "OTHER".into();
    store.save(&other).unwrap();
    assert_eq!(store.list(None).unwrap().len(), 2);
    assert_eq!(store.list(Some("OTHER")).unwrap().len(), 1);
    assert_eq!(store.list(Some("NONE")).unwrap().len(), 0);

    // Junk files are skipped and reported.
    fs::write(store.dir().join("bad.json"), "{nope").unwrap();
    fs::write(store.dir().join("notes.txt"), "x").unwrap();
    let (ok, bad) = store.list_detailed(None).unwrap();
    assert_eq!((ok.len(), bad.len()), (2, 1));

    store.delete(&saved.id).unwrap();
    assert_eq!(
        store.delete(&saved.id).unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(store.load("../etc").unwrap_err().kind, ErrorKind::Invalid);
    assert_eq!(store.load("missing").unwrap_err().kind, ErrorKind::NotFound);
}

#[test]
fn schema_migration_hook() {
    let newer = serde_json::json!({"schemaVersion": REMAP_SCHEMA_VERSION + 1});
    assert_eq!(migrate(newer).unwrap_err().kind, ErrorKind::Unsupported);
    assert_eq!(
        migrate(serde_json::json!({})).unwrap_err().kind,
        ErrorKind::Invalid
    );
    assert_eq!(
        migrate(serde_json::json!({"schemaVersion": 0}))
            .unwrap_err()
            .kind,
        ErrorKind::Invalid
    );
    assert_eq!(
        parse_remap_profile("[]").unwrap_err().kind,
        ErrorKind::Invalid
    );
}

#[test]
fn structural_limits() {
    let ok = |b: Vec<Binding>| {
        let mut p = profile(b);
        p.id = "r1".into();
        check_profile(&p)
    };
    let kind = |b: Vec<Binding>| ok(b).unwrap_err().kind;
    assert!(ok(vec![]).is_ok());
    // Codes must be real KEY_/BTN_ names; outputs must be emittable.
    assert_eq!(
        kind(vec![bind("REL_X", RemapAction::Disable)]),
        ErrorKind::Invalid
    );
    assert_eq!(
        kind(vec![bind("KEY_NOPE", RemapAction::Disable)]),
        ErrorKind::Invalid
    );
    assert_eq!(
        kind(vec![bind(
            "BTN_SIDE",
            RemapAction::Keys {
                combo: keys(&["BTN_SOUTH"])
            }
        )]),
        ErrorKind::Invalid
    );
    // Combos: 1–6 distinct keys.
    for combo in [
        vec![],
        vec!["KEY_A"; 2],
        vec![
            "KEY_A", "KEY_B", "KEY_C", "KEY_D", "KEY_E", "KEY_F", "KEY_G",
        ],
    ] {
        assert_eq!(
            kind(vec![bind(
                "BTN_SIDE",
                RemapAction::Keys {
                    combo: keys(&combo)
                }
            )]),
            ErrorKind::Invalid
        );
    }
    assert!(
        ok(vec![bind(
            "BTN_SIDE",
            RemapAction::Keys {
                combo: keys(&["KEY_A", "KEY_B", "KEY_C", "KEY_D", "KEY_E", "KEY_F"])
            }
        )])
        .is_ok()
    );
    // One binding per input.
    assert_eq!(
        kind(vec![
            bind("BTN_SIDE", RemapAction::Disable),
            bind("BTN_SIDE", RemapAction::Disable)
        ]),
        ErrorKind::Invalid
    );
    // Macros.
    let mac = |steps: Vec<MacroStep>| vec![bind("BTN_SIDE", RemapAction::Macro { steps })];
    assert_eq!(kind(mac(vec![])), ErrorKind::Invalid);
    assert!(ok(mac(vec![MacroStep::WaitMs { ms: 10_000 }; 200])).is_ok());
    assert_eq!(
        kind(mac(vec![MacroStep::WaitMs { ms: 1 }; 201])),
        ErrorKind::Invalid
    );
    assert_eq!(
        kind(mac(vec![MacroStep::WaitMs { ms: 10_001 }])),
        ErrorKind::Invalid
    );
    assert_eq!(
        kind(mac(vec![MacroStep::WaitMs { ms: 0 }])),
        ErrorKind::Invalid
    );
    assert!(
        ok(mac(vec![MacroStep::Text {
            text: "ñ".repeat(500)
        }]))
        .is_ok()
    );
    assert_eq!(
        kind(mac(vec![MacroStep::Text {
            text: "a".repeat(501)
        }])),
        ErrorKind::Invalid
    );
    assert_eq!(
        kind(mac(vec![MacroStep::Text {
            text: String::new()
        }])),
        ErrorKind::Invalid
    );
    // Gestures.
    assert!(ok(vec![bind("BTN_SIDE", gesture(10, GestureAction::Nothing))]).is_ok());
    assert!(
        ok(vec![bind(
            "BTN_SIDE",
            gesture(1000, GestureAction::Original)
        )])
        .is_ok()
    );
    for t in [9, 1001] {
        assert_eq!(
            kind(vec![bind("BTN_SIDE", gesture(t, GestureAction::Nothing))]),
            ErrorKind::Invalid
        );
    }
    assert_eq!(
        kind(vec![bind(
            "BTN_SIDE",
            gesture(50, GestureAction::Keys { combo: vec![] })
        )]),
        ErrorKind::Invalid
    );
    // Name and ids.
    let mut p = profile(vec![]);
    p.id = "r1".into();
    p.name = "  ".into();
    assert_eq!(check_profile(&p).unwrap_err().kind, ErrorKind::Invalid);
    p.name = "x".into();
    p.device_id = "../x".into();
    assert_eq!(check_profile(&p).unwrap_err().kind, ErrorKind::Invalid);
}

#[test]
fn inputs_must_exist_on_the_device() {
    let inputs = mouse_inputs();
    let mut p = profile(vec![bind("BTN_SIDE", gesture(50, GestureAction::Nothing))]);
    p.id = "r1".into();
    assert!(validate_profile(&p, &inputs).is_ok());
    p.bindings = vec![bind("BTN_EXTRA", RemapAction::Disable)];
    assert_eq!(
        validate_profile(&p, &inputs).unwrap_err().kind,
        ErrorKind::Invalid
    );
    p.bindings = vec![bind("BTN_RIGHT", gesture(50, GestureAction::Nothing))];
    let e = validate_profile(&p, &inputs).unwrap_err();
    assert!(e.message.contains("gesture"), "{}", e.message);
    p.bindings = vec![bind("BTN_RIGHT", RemapAction::Disable)];
    assert!(validate_profile(&p, &inputs).is_ok());
}

/// Long combos add up: 200 steps of 6 keys compile to 1200 tasks, past
/// input-remapper's parser limit, so they are refused before any layout is
/// known. 150 such steps (900 tasks) are still fine.
#[test]
fn macro_task_limit_counts_every_key() {
    use tuxrazer_remap::validate::MAX_MACRO_TASKS;
    let six = MacroStep::Keys {
        combo: keys(&[
            "KEY_LEFTCTRL",
            "KEY_LEFTSHIFT",
            "KEY_LEFTALT",
            "KEY_LEFTMETA",
            "KEY_RIGHTCTRL",
            "KEY_A",
        ]),
    };
    let check = |n: usize| {
        let mut p = profile(vec![bind(
            "BTN_SIDE",
            RemapAction::Macro {
                steps: vec![six.clone(); n],
            },
        )]);
        p.id = "r1".into();
        check_profile(&p)
    };
    assert_eq!(MAX_MACRO_TASKS / 6, 150);
    assert!(check(150).is_ok());
    let e = check(200).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Invalid);
    assert!(e.message.contains("1200 steps, max 900"), "{}", e.message);
}
