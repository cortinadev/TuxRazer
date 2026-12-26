# QA test report, round 2 (remapping, docked devices)

Plain notes for the Docs agent. Branch `test/qa-round2` from `aeba675`. Date: 2026-12-26.
Machine: CachyOS, kernel 7.4.0-rc7, Hyprland, layout `es(winkeys)`, OpenRazer master + PR #2817.
input-remapper is **not installed**. Its Python code was used from the built package
(`input-remapper-2.2.1-1.1-any.pkg.tar.zst`, extracted with bsdtar), in a venv with system
site-packages (python-evdev 2.0.0, pydantic 2.14 with the `pydantic.v1` shim). The gesture tests
ran against the patched source tree at tag 2.2.1 plus `0001-add-gesture-macro-task.patch`. No
daemon was started, `/dev/input` was not opened (the user isn't in `input`), and nothing was
written to any device.

## 1. Tests and scripts added

| Area | File | Result |
|---|---|---|
| Preset matrix (dump + invariants) | `crates/tuxrazer-remap/tests/qa_preset_matrix.rs` | 2 pass, 1 `#[ignore = "BUG"]` |
| es text expansion | `crates/tuxrazer-remap/tests/qa_text_es.rs` | 6 pass, 1 BUG |
| Remap backend, fake `inputremapper.Control` + store | `crates/tuxrazer-remap/tests/qa_remap_backend.rs` | 5 pass, 3 BUG |
| Real-sysfs group dump (machine-dependent) | `crates/tuxrazer-remap/tests/qa_real_sysfs.rs` | ignored by default |
| Docked topology end to end | `crates/tuxrazer-openrazer/tests/qa_topology.rs` | 4 pass, 1 BUG |
| UI | `ui/src/qa.round2.test.tsx` | 6 pass, 3 `it.fails` |
| Cross-validation against input-remapper | `packaging/qa/validate_presets.py` | 82 mappings accepted, 1 known-bug case rejected |
| Text vs xkbcommon | `packaging/qa/check_layout_xkb.py` | es: 146 OK, 2 wrong; us: 95 OK |
| Group/hash vs input-remapper | `packaging/qa/ir_groups_sysfs.py` | 3 groups, 10 nodes, 0 differences |
| Gesture edge cases | `packaging/qa/test_gesture_edges.py` | 7 pass, 1 `expectedFailure` |
| Morning checklist | `docs/qa/remap-hardware-checklist.md` | — |

Green: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, and `pnpm typecheck`, `lint`, `format:check` and `test` (217 pass,
3 expected fail).

How to rerun the cross-checks:

```sh
TUXRAZER_QA_DUMP_DIR=/tmp/qa cargo test -p tuxrazer-remap --test qa_preset_matrix
python -m venv --system-site-packages /tmp/qa-venv
/tmp/qa-venv/bin/python -I packaging/qa/validate_presets.py --ir-site <pkg>/usr/lib/python3.14/site-packages /tmp/qa
python3 -I packaging/qa/check_layout_xkb.py /tmp/qa
TUXRAZER_QA_GROUPS_OUT=/tmp/tux-groups.json cargo test -p tuxrazer-remap --test qa_real_sysfs -- --ignored
/tmp/qa-venv/bin/python -I packaging/qa/ir_groups_sysfs.py --ir-site <site-packages> --compare /tmp/tux-groups.json
cd <patched tree> && /tmp/qa-venv/bin/python <TuxRazer>/packaging/qa/test_gesture_edges.py --ir-tree "$PWD"
```

## 2. Compiler cross-validation (task 1)

- **The matrix** has 23 profiles compiled for the captured desk fixture (whose hashes are
  identical to the real machine's):
  - a single key and combos up to 6 keys;
  - mouse-button outputs, also from keyboard keys;
  - macros with waits of 1 ms and 10 000 ms, es and us text (every character in the tables),
    and 200 steps;
  - disable, on the mouse and on the keyboard;
  - gestures with every `GestureAction` in every slot at thresholds 10 and 1000, `click` as a
    mouse button, and keys only;
  - mouse and keyboard mixes.
- **Strict loading.** Each mapping went through `Mapping(**d)` and was then parsed again with
  `Parser.parse(symbol, None, mapping)`, as `MacroHandler` does. `Preset(path).load()` also had
  to keep every mapping. The script ran as `input-remapper-service`, so `keyboard_layout` uses
  evdev names only, as in the daemon.
- **Result.** All 82 mappings were accepted and none were dropped. Four negative controls were
  rejected as expected:
  - a gesture with `click=key(BTN_SIDE)` on a `keyboard` target;
  - `threshold=0`;
  - an unknown key;
  - `BTN_LEFT` on `keyboard`.
- **`target_uinput`.** Every gesture with `click=key(BTN_*)` plus `KEY_*` outputs is
  `"keyboard + mouse"`, and the Rust test asserts this. A gesture with keys only is
  `"keyboard"`, and one with `Original` only is `"mouse"`. All were accepted.
- **Output codes.** All 648 names in `codes_table.rs` agree with input-remapper's
  `keyboard_layout` and `DEFAULT_UINPUTS`: 0 mismatches. The only code input-remapper can emit
  that TuxRazer has no name for is `KEY_RESERVED` (0).
- **Rejected preset (backend bug).** `known_bug_long_macro.json` is one valid text step of 500
  `á`, which compiles to 1000 chained tasks. input-remapper rejects it with
  `RecursionError: maximum recursion depth exceeded`. The parser's measured limit is 986
  chained `key()` tasks.

## 3. Group key and origin_hash (task 2)

- **Method.** `/dev/input/event*` is `root:input 0660`, so input-remapper's unmodified
  `_FindGroups.run()`, `classify()` and `get_device_hash()` ran on a sysfs-backed `InputDevice`.
  That object reproduces python-evdev 2.0.0 `ioctl_capabilities`:
  - it reads the types in `EVIOCGBIT(0)` below `EV_MAX`;
  - for each type it reads `EVIOCGBIT(type, KEY_MAX/8+1)` and keeps codes below `KEY_MAX`;
  - for EV_SYN it uses the type bitmap itself;
  - `_capabilities()` drops types with no codes.
- **Result.** It matches `remap_probe` and `qa_real_sysfs.rs` exactly. That covers 3 groups
  (Huntsman, BlackShark V2 Pro, Mouse Dock Pro) and 10 nodes, with the same keys, names, paths,
  discovery order and hashes:
  - Dock: event2 `cbb4f6ae…`, event21 `1bf455d4…`, event6 `6c20fc37…`.
  - Huntsman: event11 `0137de46…`, event17 `653e0223…`, event5 `910f9141…`,
    event7 `e69de12e…`.
- **EV_REP (20).** It is set in the `ev` bitmap of event6, event7, event17 and event21.
  The kernel's `handle_eviocgbit` answers only EV_SYN, KEY, REL, ABS, MSC, LED, SND, FF and SW.
  For EV_REP it returns `-EINVAL`, so the list stays empty and python-evdev drops the type.
  TuxRazer's `TYPE_FILES` does the same, so there is no mismatch.
- **Bitmap order.** Sysfs prints `unsigned long` words, most significant first. Both sides
  read them as 64-bit words in reverse order.
- **Limit.** The sysfs-to-capabilities model is shared by both sides. If the owner wants a
  fully independent check, `ir_groups_sysfs.py --real` does it once `/dev/input` is readable.

## 4. Bugs found (ranked)

| # | Sev | Owner | Where | What / repro |
|---|---|---|---|---|
| 1 | High | backend | `crates/tuxrazer-remap/src/validate.rs:14-16` | Macros longer than ~986 tasks pass validation, but input-remapper's parser hits RecursionError. `Preset.load` only logs it and drops the mapping, so the daemon reports RUNNING and the button stays unmapped. One 500-character text step of accented letters is enough. Repro: `qa_preset_matrix::long_macros_are_rejected_before_input_remapper`. |
| 2 | Med | backend | `crates/tuxrazer-remap/src/service.rs:202` | `delete()` of the applied profile doesn't call `stop_injecting`. The UI dialog says "It is applied now, so remapping stops". The mock does stop it (`ui/src/api/mock.ts:869`), so the mock and the backend diverge. Repro: `qa_remap_backend::deleting_the_applied_profile_stops_remapping`. |
| 3 | Med | backend | `crates/tuxrazer-remap/src/devices.rs:122-135`, `service.rs` active map | The dock and the docked Cobra map to one input-remapper group, and both get the 5 mouse buttons (real `remap_probe` output). The mock hides the dock's Buttons section, but the real app will show it. Applying on the dock silently replaces the Cobra's injection, while the Cobra still reports its profile as active. The dock page shows "Active" and Stop for the Cobra's remap. Repro: `qa_remap_backend::dock_and_docked_mouse_share_one_injection`, UI `it.fails` in `qa.round2.test.tsx`. |
| 4 | Med | frontend | `ui/src/lib/evdev.ts:384-394, 362` | The Hyprland helper uses US keysyms. On es, `semicolon`, `minus`, `slash` and `apostrophe` binds never fire, because those keys produce ñ, `'`, `-` and dead_acute. Layout-independent `code:<evdev+8>` binds would work. `KEY_RIGHTALT` is suggested as `ALT`, but on es it is AltGr (Mod5). Repro: 2 `it.fails`. |
| 5 | Low | backend | `crates/tuxrazer-remap/src/layout.rs:186-187` | `´` and `¨` are typed as dead key + space. In the Compose table that gives `'` and `"`. xkb lists `dead_acute dead_acute` and `dead_diaeresis dead_diaeresis` instead. Found by `check_layout_xkb.py`. Repro: `qa_text_es::standalone_acute_and_diaeresis`. |
| 6 | Low | backend | `crates/tuxrazer-openrazer/src/lib.rs:758` | `sync_devices` emits `added` only for new ids. When a docked mouse's `parentId` or `vidPid` changes (dock listed later, or paired_pid changing after re-pairing), no event is sent, so the UI keeps a stale group and VID:PID until a reload. Re-emitting `added` for changed devices would be enough, because the store replaces the device in place (shown in `qa.round2.test.tsx`). |
| 7 | Low | backend | `crates/tuxrazer-remap/src/service.rs:115-128` | With the README's hardened D-Bus policy, a user outside `wheel` gets AccessDenied on `hello`. `status()` says "service is not running" and suggests `systemctl enable`. Repro: `qa_remap_backend::status_explains_access_denied`. |
| 8 | Low | linux | patch `gesture.py` (`run`) + upstream `macro_handler.notify` | A press within the click window (2 × `macro_key_sleep_ms`, ~20 ms) after a release is swallowed: no swipe and no click. Repro: `test_gesture_edges.py::test_quick_second_press_during_click_is_tracked` (`expectedFailure`). |
| 9 | Low | linux | `packaging/input-remapper/README.md` §Behaviour 2 | It says movement is summed over "every evdev node of the device group". In fact only *grabbed* nodes are read: nodes holding a mapped input (`injector._grab_devices`). On the Cobra, BTN_SIDE and REL_X are both on event2, so it works, but the wording is wrong. |
| 10 | Low | backend | `crates/tuxrazer-remap/src/service.rs:28` and the diag `remap.installed` fix | Both suggest `paru -S input-remapper-git`. That build has no `gesture()`, would replace the patched package, and isn't the 2.2.1 API the client targets. |
| 11 | V.low | backend | `crates/tuxrazer-openrazer/src/topology.rs:77` | A docked accessory whose name contains "dock" becomes its own parent. The input is contrived, and the UI tolerates it. Repro: `qa_topology::self_parenting_is_impossible`. |

Notes, not bugs:

- If the injector stays in STARTING, `apply` returns Ok with state STARTING after 3 s.
- `Layout::from_xkb` ignores the variant. `es(nodeadkeys)` would break accented letters.
- Characters typeable directly on es but refused: `¢«±µ¶»ßæðøþ`.
- The TKL lists keypad keys because Razer's interface advertises them.

## 5. Gesture task (task 3)

The patch's 20 tests pass: fire once, each direction, dominant axis, tie goes horizontal at
the decision rule, threshold edge, net movement, click on release, cancel on a mouse or keyboard
key, releases don't cancel, wheel ignored, listener removed, next hold starts over,
float/`$variable` threshold, invalid variable, parse errors, and REL forwarded through
`EventReader`.

The QA file adds:

- thresholds 10 and 1000 at their exact edges;
- one huge event fires once;
- movement after the release does nothing;
- hi-res and horizontal wheels are ignored;
- the trigger's own press doesn't cancel when the mapping is real;
- REL or button events from another node of the group count;
- releasing during `modify()` leaves nothing held.

All pass except the documented double-press limitation (bug 8). One note on the test harness:
upstream `MacroTestBase.release_sequence` iterates `context.listeners` without copying it,
which races with the gesture removing its listener. The QA file overrides it.

## 6. Remap backend, store, validator (task 4)

- **Fake daemon flow.** Covered:
  - apply → stop → apply again (`set_config_dir` before `start_injecting` every time);
  - daemon gone (name released): stop is BackendUnavailable or Timeout, state is None, and
    status is not running;
  - STARTING forever;
  - AccessDenied on `set_config_dir` gives PermissionDenied with no `start_injecting`.

  The existing `fake_control.rs` already covers NO_GRAB, FAILED, `start_injecting=false`,
  refusing gestures when unsupported, and the daemon being absent.
- **Store.** Ids with `../`, `/`, `\`, `.json`, `ñ`, NUL or 200 characters are refused for
  save, load and delete. Unicode names are kept verbatim, and the preset name is ASCII-only.
  The 128-character limit counts characters, not bytes. Corrupt, empty, `[]`, newer-schema
  (Unsupported) and files over 1 MiB are skipped, and directories and foreign files are
  ignored.
- **Validator.** Limits are covered by `store_validate.rs`. The gap is bug 1.
- **es text.** ñ/Ñ, uppercase, `@ € # \ {` (AltGr), `¿? ¡! -_ .:,; <>` and dead-key vowels
  were checked against xkb. Untypeable characters are Invalid, and an unknown layout is
  Unsupported.

## 7. Docked devices (task 5)

- **Topology.** Covered:
  - 0 docks: no parent, and the misleading dock PID is cleared;
  - 1 dock with paired_pid `00db`, `00DB`, `ffff`, `0000`, garbage, empty and missing, with
    the mouse listed before the dock;
  - 2 docks: no parent and no PID;
  - 2 docked mice: no query;
  - a wired mouse loses a stale parent.
- **UI.** Grouping is consistent when the dock arrives after the mouse, as long as the mouse's
  `parentId` is set. It goes stale when the mouse was first listed without it (bug 6).

## 8. UI (task 6)

The existing tests already cover:

- combo capture (including Tab/Esc and six keys max);
- macro editing and limits;
- gesture availability;
- Hyprland helper copy/failure;
- left/right protection;
- Save, Save and apply, Stop and Discard;
- profile CRUD;
- axe on the section and the editor.

Round 2 adds axe on the section with an applied profile and the Hyprland helper visible, axe
on the keyboard key list, gesture suggestions, and the `it.fails` for bugs 3 and 4.

## 9. Read-only hardware checks (task 8)

Serials are redacted (`PM2…`).

`cargo run -p tuxrazer-openrazer --example hw_validate`:

- **Backend.** openrazer 3.12.1, available; 3 devices listed in 44 ms.
- **Huntsman V2 Tenkeyless.** 1532:026b, conn Unknown, poll 500 Hz, Static lighting.
- **Mouse Dock Pro.** 1532:00a4, Accessory, conn Unknown.
- **Razer Cobra HyperSpeed (Docked).**
  - Mouse 1532:00db (paired PID read from the dock), conn Docked, parent is the dock's id.
  - DPI 2100, 5 stages, poll 500 Hz.
  - Battery 60 % and charging.
  - Main and Logo zones.

`cargo run -p tuxrazer-remap --example remap_probe`:

- **Huntsman.** Group `Razer Razer Huntsman V2 Tenkeyless`: event11, event17, event5 and
  event7. 112 standard keys.
- **Dock and Cobra (identical output).** Group `Razer Razer Mouse Dock Pro`: event2 (mouse),
  event21 (mouse) and event6 (keyboard). Inputs BTN_LEFT, BTN_RIGHT, BTN_MIDDLE, BTN_SIDE and
  BTN_EXTRA. Gesture-capable: MIDDLE, SIDE and EXTRA.

`cargo run -p tuxrazer-diag --example diag`: all 5 `remap.*` checks are `skipped` ("not
installed"), as expected before the install.
