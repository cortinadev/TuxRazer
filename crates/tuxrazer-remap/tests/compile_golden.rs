// SPDX-License-Identifier: GPL-3.0-or-later
//! Preset compiler golden files, one per action type. Regenerate with
//! `UPDATE_GOLDEN=1 cargo test -p tuxrazer-remap --test compile_golden`
//! and review the diff.

mod support;

use std::path::PathBuf;
use support::sysfs::*;
use tuxrazer_core::remap::*;
use tuxrazer_core::{ErrorKind, TuxResult};
use tuxrazer_remap::compile::{compile, expand_text, preset_json};
use tuxrazer_remap::devices::{DeviceNodes, match_device};
use tuxrazer_remap::layout::Layout;
use tuxrazer_remap::sysfs::Sysfs;
use tuxrazer_remap::validate::validate_profile;

fn nodes(id: &str) -> DeviceNodes {
    let fake = FakeSys::desk();
    let devs = devices();
    match_device(&Sysfs::new(fake.root()), find(&devs, id), &devs)
        .unwrap()
        .unwrap()
}

fn keys(k: &[&str]) -> KeyCombo {
    k.iter().map(|s| s.to_string()).collect()
}

fn profile(device: &str, bindings: Vec<(&str, RemapAction)>) -> RemapProfile {
    RemapProfile {
        schema_version: REMAP_SCHEMA_VERSION,
        id: "r1".into(),
        name: "Test".into(),
        device_id: device.into(),
        bindings: bindings
            .into_iter()
            .map(|(i, action)| Binding {
                input: i.into(),
                action,
            })
            .collect(),
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn build(p: &RemapProfile, layout: Option<Layout>) -> TuxResult<String> {
    let n = nodes(&p.device_id);
    validate_profile(p, &n.inputs)?;
    Ok(preset_json(&compile(p, &n, layout)?))
}

fn golden(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.json"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, format!("{actual}\n")).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden file {}", path.display()));
    assert_eq!(actual, expected.trim_end(), "golden {name}");
}

#[test]
fn keys_single() {
    let p = profile(
        COBRA_ID,
        vec![
            (
                "BTN_SIDE",
                RemapAction::Keys {
                    combo: keys(&["KEY_BACK"]),
                },
            ),
            (
                "BTN_EXTRA",
                RemapAction::Keys {
                    combo: keys(&["BTN_MIDDLE"]),
                },
            ),
        ],
    );
    golden("keys_single", &build(&p, None).unwrap());
}

#[test]
fn keys_combo() {
    let p = profile(
        COBRA_ID,
        vec![
            (
                "BTN_EXTRA",
                RemapAction::Keys {
                    combo: keys(&["KEY_LEFTCTRL", "KEY_C"]),
                },
            ),
            (
                "BTN_MIDDLE",
                RemapAction::Keys {
                    combo: keys(&["KEY_LEFTCTRL", "BTN_LEFT"]),
                },
            ),
        ],
    );
    golden("keys_combo", &build(&p, None).unwrap());
}

#[test]
fn disable() {
    let mouse = profile(COBRA_ID, vec![("BTN_MIDDLE", RemapAction::Disable)]);
    golden("disable_mouse", &build(&mouse, None).unwrap());
    let kbd = profile(HUNTSMAN_ID, vec![("KEY_CAPSLOCK", RemapAction::Disable)]);
    golden("disable_key", &build(&kbd, None).unwrap());
}

#[test]
fn macro_with_text_es() {
    let p = profile(
        COBRA_ID,
        vec![(
            "BTN_SIDE",
            RemapAction::Macro {
                steps: vec![
                    MacroStep::Keys {
                        combo: keys(&["KEY_LEFTCTRL", "KEY_T"]),
                    },
                    MacroStep::WaitMs { ms: 100 },
                    MacroStep::Text {
                        text: "Hola @ñá!".into(),
                    },
                    MacroStep::Keys {
                        combo: keys(&["KEY_ENTER"]),
                    },
                ],
            },
        )],
    );
    golden("macro_es", &build(&p, Some(Layout::Es)).unwrap());
}

#[test]
fn macro_on_keyboard_us() {
    let p = profile(
        HUNTSMAN_ID,
        vec![(
            "KEY_F12",
            RemapAction::Macro {
                steps: vec![MacroStep::Text {
                    text: "a@B:".into(),
                }],
            },
        )],
    );
    golden("macro_us", &build(&p, Some(Layout::Us)).unwrap());
}

#[test]
fn gesture() {
    let p = profile(
        COBRA_ID,
        vec![(
            "BTN_MIDDLE",
            RemapAction::Gesture {
                gesture: Gesture {
                    threshold: DEFAULT_GESTURE_THRESHOLD,
                    up: GestureAction::Keys {
                        combo: keys(&["KEY_LEFTMETA", "KEY_UP"]),
                    },
                    down: GestureAction::Nothing,
                    left: GestureAction::Keys {
                        combo: keys(&["KEY_LEFTCTRL", "KEY_LEFTMETA", "KEY_LEFT"]),
                    },
                    right: GestureAction::Keys {
                        combo: keys(&["KEY_RIGHT"]),
                    },
                    click: GestureAction::Original,
                },
            },
        )],
    );
    golden("gesture", &build(&p, None).unwrap());
}

#[test]
fn gesture_keys_only_targets_keyboard() {
    let p = profile(
        COBRA_ID,
        vec![(
            "BTN_SIDE",
            RemapAction::Gesture {
                gesture: Gesture {
                    threshold: 120,
                    up: GestureAction::Keys {
                        combo: keys(&["KEY_PAGEUP"]),
                    },
                    down: GestureAction::Keys {
                        combo: keys(&["KEY_PAGEDOWN"]),
                    },
                    left: GestureAction::Nothing,
                    right: GestureAction::Nothing,
                    click: GestureAction::Nothing,
                },
            },
        )],
    );
    let json = build(&p, None).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v[0]["target_uinput"], "keyboard");
    assert_eq!(
        v[0]["output_symbol"],
        "gesture(threshold=120, up=key(KEY_PAGEUP), down=key(KEY_PAGEDOWN))"
    );
    assert_eq!(v[0]["release_combination_keys"], false);
}

#[test]
fn text_errors() {
    let p = profile(
        COBRA_ID,
        vec![(
            "BTN_SIDE",
            RemapAction::Macro {
                steps: vec![MacroStep::Text { text: "ñ".into() }],
            },
        )],
    );
    let e = build(&p, Some(Layout::Us)).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Invalid);
    assert!(e.message.contains("'ñ'"), "{}", e.message);
    let e = build(&p, None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Unsupported);
    assert_eq!(
        expand_text("@ñ", Some(Layout::Es)).unwrap(),
        "modify(KEY_RIGHTALT, key(KEY_2)).key(KEY_SEMICOLON)"
    );
}

#[test]
fn gesture_on_left_button_is_rejected() {
    let p = profile(
        COBRA_ID,
        vec![(
            "BTN_LEFT",
            RemapAction::Gesture {
                gesture: Gesture {
                    threshold: 50,
                    up: GestureAction::Nothing,
                    down: GestureAction::Nothing,
                    left: GestureAction::Nothing,
                    right: GestureAction::Nothing,
                    click: GestureAction::Original,
                },
            },
        )],
    );
    assert_eq!(build(&p, None).unwrap_err().kind, ErrorKind::Invalid);
}
