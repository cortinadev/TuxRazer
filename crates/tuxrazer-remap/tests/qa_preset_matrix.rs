// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 2: a matrix of remap profiles compiled for the captured desk
//! (dock + docked Cobra + Huntsman), for cross-validation against the real
//! (patched) input-remapper by `packaging/qa/validate_presets.py`.
//!
//! Always checks the compiler's own invariants. With
//! `TUXRAZER_QA_DUMP_DIR=<dir>` it also writes one `<case>.json` preset per
//! profile, plus `codes.json` (every `KEY_*`/`BTN_*` name TuxRazer accepts
//! as output, with its code and uinput class) for the Python side.
//!
//!     TUXRAZER_QA_DUMP_DIR=/tmp/qa cargo test -p tuxrazer-remap --test qa_preset_matrix

mod support;

#[path = "../src/codes_table.rs"]
#[allow(dead_code)]
mod table;

use serde_json::{Value, json};
use std::path::PathBuf;
use support::sysfs::*;
use tuxrazer_core::remap::*;
use tuxrazer_remap::codes::{self, OutputClass};
use tuxrazer_remap::compile::{compile, preset_json};
use tuxrazer_remap::devices::{DeviceNodes, match_device};
use tuxrazer_remap::layout::{Layout, Mod, strokes};
use tuxrazer_remap::sysfs::Sysfs;
use tuxrazer_remap::validate::{
    MAX_COMBO_KEYS, MAX_MACRO_STEPS, MAX_MACRO_TASKS, MAX_TEXT_CHARS, validate_profile,
};

fn nodes(id: &str) -> DeviceNodes {
    let fake = FakeSys::desk();
    let devs = devices();
    match_device(&Sysfs::new(fake.root()), find(&devs, id), &devs)
        .unwrap()
        .unwrap()
}

/// The desk with TuxRazer's patched driver and a docked Cobra HyperSpeed:
/// adds the DPI button (KEY_F23 click, KEY_F24 hold) from interface 1.
fn nodes_dpi(id: &str) -> DeviceNodes {
    let fake = FakeSys::desk_patched();
    let devs = devices_cobra();
    match_device(&Sysfs::new(fake.root()), find(&devs, id), &devs)
        .unwrap()
        .unwrap()
}

fn keys(k: &[&str]) -> KeyCombo {
    k.iter().map(|s| s.to_string()).collect()
}

fn k(combo: &[&str]) -> RemapAction {
    RemapAction::Keys { combo: keys(combo) }
}

fn ga(combo: &[&str]) -> GestureAction {
    GestureAction::Keys { combo: keys(combo) }
}

fn profile(device: &str, bindings: Vec<(&str, RemapAction)>) -> RemapProfile {
    RemapProfile {
        schema_version: REMAP_SCHEMA_VERSION,
        id: "rqa".into(),
        name: "QA".into(),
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

fn gesture(threshold: u32, [up, down, left, right, click]: [GestureAction; 5]) -> RemapAction {
    RemapAction::Gesture {
        gesture: Gesture {
            threshold,
            up,
            down,
            left,
            right,
            click,
        },
    }
}

/// Hyprland-style workspace/window binds: SUPER+CTRL+arrow.
fn super_ctrl(arrow: &str) -> GestureAction {
    ga(&["KEY_LEFTMETA", "KEY_LEFTCTRL", arrow])
}

/// Every character the es layout table can type, plus dead-key letters.
const ES_TEXT: &str = "Hola, ñÑ çÇ @ € ¿? ¡! º ª · \\ | # ~ ¬ [ ] { } < > ' \" $ % & / ( ) = + * - _ . : ; \
     á é í ó ú Á É Í Ó Ú à è ì ò ù â ê î ô û ä ë ï ö ü Ü ´ ¨ ` ^ 0123456789\tfin\n";
const US_TEXT: &str = "Hello, World! @#$%^&*()_+-=[]{}\\|;:'\",.<>/?`~ 0123456789\tend\n";

struct Case {
    name: &'static str,
    profile: RemapProfile,
    layout: Option<Layout>,
}

fn cases() -> Vec<Case> {
    use GestureAction::{Nothing, Original};
    let mut v = vec![
        Case {
            name: "single_key",
            profile: profile(
                COBRA_ID,
                vec![
                    ("BTN_SIDE", k(&["KEY_BACK"])),
                    ("BTN_EXTRA", k(&["KEY_F13"])),
                    ("BTN_MIDDLE", k(&["KEY_PLAYPAUSE"])),
                ],
            ),
            layout: None,
        },
        Case {
            name: "combo",
            profile: profile(
                COBRA_ID,
                vec![
                    ("BTN_SIDE", k(&["KEY_LEFTCTRL", "KEY_C"])),
                    (
                        "BTN_EXTRA",
                        k(&["KEY_LEFTCTRL", "KEY_LEFTSHIFT", "KEY_LEFTALT", "KEY_T"]),
                    ),
                    ("BTN_MIDDLE", k(&["KEY_LEFTCTRL", "BTN_LEFT"])),
                ],
            ),
            layout: None,
        },
        Case {
            name: "combo_max_keys",
            profile: profile(
                HUNTSMAN_ID,
                vec![(
                    "KEY_F12",
                    k(&[
                        "KEY_LEFTCTRL",
                        "KEY_LEFTSHIFT",
                        "KEY_LEFTALT",
                        "KEY_LEFTMETA",
                        "KEY_RIGHTALT",
                        "KEY_X",
                    ][..MAX_COMBO_KEYS]),
                )],
            ),
            layout: None,
        },
        Case {
            name: "mouse_button_output",
            profile: profile(
                COBRA_ID,
                vec![
                    ("BTN_SIDE", k(&["BTN_MIDDLE"])),
                    ("BTN_EXTRA", k(&["BTN_TASK"])),
                    ("BTN_RIGHT", k(&["BTN_LEFT"])),
                    ("BTN_LEFT", k(&["BTN_RIGHT"])),
                ],
            ),
            layout: None,
        },
        Case {
            name: "keyboard_to_mouse",
            profile: profile(
                HUNTSMAN_ID,
                vec![
                    ("KEY_CAPSLOCK", k(&["KEY_ESC"])),
                    ("KEY_F12", k(&["BTN_LEFT"])),
                    ("KEY_PAUSE", k(&["BTN_EXTRA"])),
                    ("KEY_RIGHTMETA", k(&["KEY_LEFTCTRL", "BTN_MIDDLE"])),
                ],
            ),
            layout: None,
        },
        Case {
            name: "disable",
            profile: profile(
                COBRA_ID,
                vec![
                    ("BTN_SIDE", RemapAction::Disable),
                    ("BTN_EXTRA", RemapAction::Disable),
                ],
            ),
            layout: None,
        },
        Case {
            name: "disable_key",
            profile: profile(
                HUNTSMAN_ID,
                vec![
                    ("KEY_CAPSLOCK", RemapAction::Disable),
                    ("KEY_LEFTMETA", RemapAction::Disable),
                ],
            ),
            layout: None,
        },
        Case {
            name: "macro_es_text",
            profile: profile(
                COBRA_ID,
                vec![(
                    "BTN_SIDE",
                    RemapAction::Macro {
                        steps: vec![
                            MacroStep::Keys {
                                combo: keys(&["KEY_LEFTCTRL", "KEY_L"]),
                            },
                            MacroStep::WaitMs { ms: 1 },
                            MacroStep::Text {
                                text: ES_TEXT.into(),
                            },
                            MacroStep::WaitMs { ms: 10_000 },
                            MacroStep::Keys {
                                combo: keys(&["BTN_LEFT"]),
                            },
                        ],
                    },
                )],
            ),
            layout: Some(Layout::Es),
        },
        Case {
            name: "macro_us_text",
            profile: profile(
                HUNTSMAN_ID,
                vec![(
                    "KEY_F12",
                    RemapAction::Macro {
                        steps: vec![MacroStep::Text {
                            text: US_TEXT.into(),
                        }],
                    },
                )],
            ),
            layout: Some(Layout::Us),
        },
        Case {
            name: "macro_max_steps",
            profile: profile(
                COBRA_ID,
                vec![(
                    "BTN_EXTRA",
                    RemapAction::Macro {
                        steps: (0..MAX_MACRO_STEPS)
                            .map(|i| {
                                if i % 2 == 0 {
                                    MacroStep::Keys {
                                        combo: keys(&["KEY_LEFTSHIFT", "KEY_A"]),
                                    }
                                } else {
                                    MacroStep::WaitMs { ms: 5 }
                                }
                            })
                            .collect(),
                    },
                )],
            ),
            layout: None,
        },
    ];
    // Gestures: every GestureAction variant in every slot, at both limits.
    for threshold in [10, 1000] {
        let t = if threshold == 10 { "10" } else { "1000" };
        v.push(Case {
            name: Box::leak(format!("gesture_keys_click_original_t{t}").into_boxed_str()),
            profile: profile(
                COBRA_ID,
                vec![(
                    "BTN_SIDE",
                    gesture(
                        threshold,
                        [
                            super_ctrl("KEY_UP"),
                            super_ctrl("KEY_DOWN"),
                            super_ctrl("KEY_LEFT"),
                            super_ctrl("KEY_RIGHT"),
                            Original,
                        ],
                    ),
                )],
            ),
            layout: None,
        });
        v.push(Case {
            name: Box::leak(format!("gesture_all_original_t{t}").into_boxed_str()),
            profile: profile(
                COBRA_ID,
                vec![(
                    "BTN_EXTRA",
                    gesture(
                        threshold,
                        [Original, Original, Original, Original, Original],
                    ),
                )],
            ),
            layout: None,
        });
        v.push(Case {
            name: Box::leak(format!("gesture_all_nothing_t{t}").into_boxed_str()),
            profile: profile(
                COBRA_ID,
                vec![(
                    "BTN_MIDDLE",
                    gesture(threshold, [Nothing, Nothing, Nothing, Nothing, Nothing]),
                )],
            ),
            layout: None,
        });
        v.push(Case {
            name: Box::leak(format!("gesture_mixed_t{t}").into_boxed_str()),
            profile: profile(
                COBRA_ID,
                vec![(
                    "BTN_SIDE",
                    gesture(
                        threshold,
                        [
                            ga(&["KEY_PAGEUP"]),
                            Nothing,
                            ga(&["BTN_MIDDLE"]),
                            ga(&["KEY_LEFTCTRL", "BTN_LEFT"]),
                            ga(&["KEY_LEFTALT", "KEY_TAB"]),
                        ],
                    ),
                )],
            ),
            layout: None,
        });
    }
    v.push(Case {
        name: "gesture_click_mouse_button",
        profile: profile(
            COBRA_ID,
            vec![(
                "BTN_SIDE",
                gesture(
                    DEFAULT_GESTURE_THRESHOLD,
                    [
                        ga(&["KEY_LEFTMETA", "KEY_UP"]),
                        ga(&["KEY_LEFTMETA", "KEY_DOWN"]),
                        Nothing,
                        Nothing,
                        ga(&["BTN_RIGHT"]),
                    ],
                ),
            )],
        ),
        layout: None,
    });
    v.push(Case {
        name: "gesture_keys_only",
        profile: profile(
            COBRA_ID,
            vec![(
                "BTN_SIDE",
                gesture(
                    DEFAULT_GESTURE_THRESHOLD,
                    [
                        ga(&["KEY_PAGEUP"]),
                        ga(&["KEY_PAGEDOWN"]),
                        Nothing,
                        Nothing,
                        Nothing,
                    ],
                ),
            )],
        ),
        layout: None,
    });
    // Everything at once on the mouse, and a keyboard mix.
    v.push(Case {
        name: "mouse_mix",
        profile: profile(
            COBRA_ID,
            vec![
                (
                    "BTN_SIDE",
                    gesture(
                        DEFAULT_GESTURE_THRESHOLD,
                        [
                            super_ctrl("KEY_UP"),
                            super_ctrl("KEY_DOWN"),
                            super_ctrl("KEY_LEFT"),
                            super_ctrl("KEY_RIGHT"),
                            Original,
                        ],
                    ),
                ),
                ("BTN_EXTRA", k(&["KEY_LEFTCTRL", "KEY_C"])),
                (
                    "BTN_MIDDLE",
                    RemapAction::Macro {
                        steps: vec![
                            MacroStep::Text {
                                text: "año@".into(),
                            },
                            MacroStep::WaitMs { ms: 50 },
                            MacroStep::Keys {
                                combo: keys(&["KEY_ENTER"]),
                            },
                        ],
                    },
                ),
                ("BTN_RIGHT", RemapAction::Disable),
            ],
        ),
        layout: Some(Layout::Es),
    });
    v.push(Case {
        name: "keyboard_mix",
        profile: profile(
            HUNTSMAN_ID,
            vec![
                ("KEY_CAPSLOCK", k(&["KEY_ESC"])),
                ("KEY_ESC", RemapAction::Disable),
                ("KEY_F1", k(&["KEY_LEFTMETA", "KEY_ENTER"])),
                ("KEY_SCROLLLOCK", k(&["BTN_SIDE"])),
                (
                    "KEY_PAUSE",
                    RemapAction::Macro {
                        steps: vec![
                            MacroStep::Text {
                                text: "¿Qué tal, Begoña? 5 €".into(),
                            },
                            MacroStep::Keys {
                                combo: keys(&["KEY_LEFTCTRL", "KEY_LEFTSHIFT", "KEY_V"]),
                            },
                        ],
                    },
                ),
            ],
        ),
        layout: Some(Layout::Es),
    });
    // Exactly at TuxRazer's limit: 450 `á` = 900 tasks, which
    // input-remapper must still parse.
    v.push(Case {
        name: "long_macro_at_limit",
        profile: profile(
            COBRA_ID,
            vec![(
                "BTN_SIDE",
                RemapAction::Macro {
                    steps: vec![MacroStep::Text {
                        text: "á".repeat(MAX_MACRO_TASKS / 2),
                    }],
                },
            )],
        ),
        layout: Some(Layout::Es),
    });
    // Passes the structural checks (one 500-character step), but it
    // expands to 1000 chained macro tasks: input-remapper 2.2.1's recursive
    // parser raises RecursionError above ~986 tasks and Preset.load drops
    // the mapping. TuxRazer now refuses it at compile time, so it is not
    // dumped (validate_presets.py expects any `known_bug_*` to be rejected).
    v.push(Case {
        name: "known_bug_long_macro",
        profile: profile(
            COBRA_ID,
            vec![(
                "BTN_SIDE",
                RemapAction::Macro {
                    steps: vec![MacroStep::Text {
                        text: "á".repeat(MAX_TEXT_CHARS),
                    }],
                },
            )],
        ),
        layout: Some(Layout::Es),
    });
    // The DPI button (`nodes_dpi`): click as a key, hold as a gesture.
    v.push(Case {
        name: "dpi_click_and_hold_gesture",
        profile: profile(
            COBRA_ID,
            vec![
                ("KEY_F23", k(&["KEY_LEFTCTRL", "KEY_C"])),
                (
                    "KEY_F24",
                    gesture(
                        50,
                        [
                            super_ctrl("KEY_UP"),
                            super_ctrl("KEY_DOWN"),
                            super_ctrl("KEY_LEFT"),
                            super_ctrl("KEY_RIGHT"),
                            Original,
                        ],
                    ),
                ),
                ("BTN_SIDE", k(&["KEY_BACK"])),
            ],
        ),
        layout: None,
    });
    v.push(Case {
        name: "dpi_hold_only",
        profile: profile(COBRA_ID, vec![("KEY_F24", k(&["BTN_MIDDLE"]))]),
        layout: None,
    });
    v
}

/// Chained tasks in a compiled macro (`a.b.c` = 3), counting nested ones.
fn macro_tasks(symbol: &str) -> usize {
    ["key(", "wait(", "modify("]
        .iter()
        .map(|t| symbol.matches(t).count())
        .sum()
}

/// input-remapper 2.2.1 parses `a.b.c...` recursively; measured limit with
/// the default recursion limit: 986 chained `key()` tasks.
const IR_MAX_CHAINED_TASKS: usize = 986;

/// Was a bug: the validator capped steps (200) and text (500 chars per
/// step) but not the expanded macro, so a valid profile could compile to a
/// macro input-remapper cannot parse; the daemon dropped it silently and
/// reported RUNNING. Now the compiled task count is limited.
#[test]
fn long_macros_are_rejected_before_input_remapper() {
    let c = cases()
        .into_iter()
        .find(|c| c.name == "known_bug_long_macro")
        .unwrap();
    let n = nodes(&c.profile.device_id);
    let result =
        validate_profile(&c.profile, &n.inputs).and_then(|_| compile(&c.profile, &n, c.layout));
    match result {
        Err(e) => {
            assert_eq!(e.kind, tuxrazer_core::ErrorKind::Invalid, "{e:?}");
            assert!(
                e.message.contains("too long after expansion: 1000 steps"),
                "{}",
                e.message
            );
        }
        Ok(m) => panic!(
            "accepted a macro of {} tasks (limit ~{IR_MAX_CHAINED_TASKS})",
            macro_tasks(&m[0].output_symbol)
        ),
    }
}

fn dump_dir() -> Option<PathBuf> {
    std::env::var_os("TUXRAZER_QA_DUMP_DIR").map(PathBuf::from)
}

fn class(name: &str) -> Value {
    match codes::output_class(name) {
        Some(OutputClass::Keyboard) => json!("keyboard"),
        Some(OutputClass::Mouse) => json!("mouse"),
        None => Value::Null,
    }
}

#[test]
fn matrix_compiles_and_targets_are_minimal() {
    let dir = dump_dir();
    if let Some(d) = &dir {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut index = Vec::new();
    for c in cases() {
        let n = if c.name.starts_with("dpi_") {
            nodes_dpi(&c.profile.device_id)
        } else {
            nodes(&c.profile.device_id)
        };
        if c.name.starts_with("known_bug_") {
            continue;
        }
        let m = compile(&c.profile, &n, c.layout).unwrap();
        for pm in &m {
            assert!(
                macro_tasks(&pm.output_symbol) <= IR_MAX_CHAINED_TASKS,
                "{}: macro too long for input-remapper",
                c.name
            );
        }
        validate_profile(&c.profile, &n.inputs)
            .unwrap_or_else(|e| panic!("{}: invalid profile: {e:?}", c.name));
        let mappings = compile(&c.profile, &n, c.layout)
            .unwrap_or_else(|e| panic!("{}: compile failed: {e:?}", c.name));
        assert!(!mappings.is_empty(), "{}: no mappings", c.name);
        let json = preset_json(&mappings);
        let parsed: Value = serde_json::from_str(&json).unwrap();
        for m in parsed.as_array().unwrap() {
            let sym = m["output_symbol"].as_str().unwrap();
            let target = m["target_uinput"].as_str().unwrap();
            // A gesture that re-emits a mouse button next to keyboard keys
            // needs the combined uinput.
            if sym.starts_with("gesture(") && sym.contains("click=key(BTN_") && sym.contains("KEY_")
            {
                assert_eq!(target, "keyboard + mouse", "{}: {sym}", c.name);
            }
            assert_eq!(m["mapping_type"], "key_macro");
            assert_eq!(m["input_combination"].as_array().unwrap().len(), 1);
        }
        index.push(json!({
            "case": c.name,
            "device": c.profile.device_id,
            "layout": c.layout.map(|l| l.name()),
            "mappings": mappings.len(),
        }));
        if let Some(d) = &dir {
            std::fs::write(d.join(format!("{}.json", c.name)), json).unwrap();
        }
    }
    if let Some(d) = &dir {
        let codes: Vec<Value> = table::NAMES
            .iter()
            .map(|(name, code)| json!({"name": name, "code": code, "class": class(name)}))
            .collect();
        std::fs::write(
            d.join("codes.json"),
            serde_json::to_string_pretty(&codes).unwrap(),
        )
        .unwrap();
        std::fs::write(
            d.join("strokes.json"),
            serde_json::to_string_pretty(&strokes_dump()).unwrap(),
        )
        .unwrap();
        std::fs::write(
            d.join("index.json"),
            serde_json::to_string_pretty(&index).unwrap(),
        )
        .unwrap();
    }
}

/// Characters to check against xkb: the test texts plus all of Latin-1.
fn candidate_chars() -> Vec<char> {
    let mut v: Vec<char> = ES_TEXT.chars().chain(US_TEXT.chars()).collect();
    v.extend(
        (0x20u32..0x7f)
            .chain(0xa1..=0xff)
            .filter_map(char::from_u32),
    );
    v.push('€');
    v.sort_unstable();
    v.dedup();
    v
}

/// `{"es": {"ñ": [["", "KEY_SEMICOLON"]], "日": null, ...}, "us": {...}}`.
fn strokes_dump() -> Value {
    let mut out = serde_json::Map::new();
    for layout in [Layout::Es, Layout::Us] {
        let mut m = serde_json::Map::new();
        for c in candidate_chars() {
            let v = match strokes(layout, c) {
                None => Value::Null,
                Some(s) => s
                    .iter()
                    .map(|(md, key)| {
                        let md = match md {
                            Mod::None => "",
                            Mod::Shift => "shift",
                            Mod::AltGr => "altgr",
                        };
                        json!([md, key])
                    })
                    .collect(),
            };
            m.insert(c.to_string(), v);
        }
        out.insert(layout.name().into(), Value::Object(m));
    }
    Value::Object(out)
}

#[test]
fn every_typeable_latin1_char_compiles() {
    for layout in [Layout::Es, Layout::Us] {
        for c in candidate_chars() {
            if strokes(layout, c).is_some() {
                tuxrazer_remap::compile::expand_text(&c.to_string(), Some(layout))
                    .unwrap_or_else(|e| panic!("{c:?} on {layout:?}: {e:?}"));
            }
        }
    }
}
