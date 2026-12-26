#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Cross-validate TuxRazer's compiled presets with the real input-remapper.

Loads every preset dumped by `crates/tuxrazer-remap/tests/qa_preset_matrix.rs`
with input-remapper's own models (``configs.mapping.Mapping``,
``configs.preset.Preset``) and macro parser, in *strict* mode: a mapping that
input-remapper would only log and silently drop is reported as a failure.
It also checks TuxRazer's output-code table (``codes.json``) against
input-remapper's uinput capabilities.

Read-only: never starts the daemon, never opens /dev/input, never writes
outside a temporary config dir.

Usage (venv with system site-packages, so python-evdev/pydantic come from
the system):

    python -m venv --system-site-packages /tmp/qa-venv
    TUXRAZER_QA_DUMP_DIR=/tmp/qa-dump cargo test -p tuxrazer-remap --test qa_preset_matrix
    /tmp/qa-venv/bin/python -I packaging/qa/validate_presets.py \
        --ir-site <extracted pkg>/usr/lib/python3.14/site-packages /tmp/qa-dump

Exit status 0 when everything is accepted.
"""

from __future__ import annotations

import argparse
import asyncio
import glob
import json
import os
import sys
import tempfile
import traceback


def setup(ir_site: str) -> None:
    # Behave like the root daemon: `utils.is_service()` looks at argv[0], and
    # makes keyboard_layout use evdev names only (no xmodmap call, no
    # xmodmap.json written).
    sys.argv[0] = "/usr/bin/input-remapper-service"
    cfg = tempfile.mkdtemp(prefix="tuxrazer-qa-ir-")
    os.environ["XDG_CONFIG_HOME"] = cfg
    os.environ.pop("DISPLAY", None)
    sys.path.insert(0, ir_site)
    import inputremapper  # noqa: F401

    if not os.path.abspath(inputremapper.__file__).startswith(os.path.abspath(ir_site)):
        sys.exit(f"inputremapper imported from {inputremapper.__file__}, not {ir_site}")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--ir-site", required=True, help="site-packages holding inputremapper/")
    ap.add_argument("dump_dir")
    args = ap.parse_args()
    setup(args.ir_site)

    from evdev.ecodes import EV_KEY
    from inputremapper.configs.mapping import Mapping
    from inputremapper.configs.preset import Preset
    from inputremapper.configs.keyboard_layout import keyboard_layout
    from inputremapper.injection.global_uinputs import DEFAULT_UINPUTS, GlobalUInputs
    from inputremapper.injection.macros.parse import Parser

    tasks_dir = os.path.join(args.ir_site, "inputremapper/injection/macros/tasks")
    print(f"input-remapper from {args.ir_site}")
    print(f"gesture task present: {os.path.exists(os.path.join(tasks_dir, 'gesture.py'))}")

    failures: list[str] = []
    checked = 0

    # 1. Every dumped preset, mapping by mapping, strictly.
    for path in sorted(glob.glob(os.path.join(args.dump_dir, "*.json"))):
        base = os.path.basename(path)
        if base in ("codes.json", "index.json", "strokes.json"):
            continue
        with open(path) as f:
            raw = json.load(f)
        known_bug = base.startswith("known_bug_")
        ok = 0
        errors = []
        for i, d in enumerate(raw):
            checked += 1
            try:
                m = Mapping(**d)
                # Parse once more with the validated model, as the injector's
                # MacroHandler does (Parser.parse(symbol, context, mapping)).
                if Parser.is_this_a_macro(m.output_symbol):
                    Parser.parse(m.output_symbol, None, m, verbose=False)
                ok += 1
            except Exception as e:  # noqa: BLE001
                errors.append(f"{base}[{i}] {d.get('name')}: {type(e).__name__}: {str(e)[:300]}")
        # The daemon's own load path must keep every mapping.
        preset = Preset(path)
        preset.load()
        if len(preset) != len(raw):
            errors.append(f"{base}: Preset.load kept {len(preset)} of {len(raw)} mappings")
        print(f"  {base:44} {ok}/{len(raw)} accepted, Preset.load kept {len(preset)}")
        if known_bug:
            # Expected to be rejected until TuxRazer's validator catches it.
            if errors:
                print(f"    known bug still reproduces: {errors[0]}")
            else:
                failures.append(f"{base}: known bug no longer reproduces; update the QA matrix")
        else:
            failures += errors

    # 2. Negative controls: prove the strict path really rejects bad output.
    controls = [
        ("gesture click=BTN on keyboard target", "keyboard",
         "gesture(threshold=50, up=key(KEY_UP), click=key(BTN_SIDE))"),
        ("gesture threshold 0", "keyboard + mouse", "gesture(threshold=0, up=key(KEY_UP))"),
        ("unknown key", "keyboard", "KEY_NOPE"),
        ("mouse button on keyboard target", "keyboard", "BTN_LEFT"),
    ]
    for label, target, sym in controls:
        try:
            Mapping(
                input_combination=[{"type": 1, "code": 275, "origin_hash": "0" * 32}],
                target_uinput=target,
                output_symbol=sym,
                mapping_type="key_macro",
            )
            failures.append(f"negative control accepted: {label}")
        except Exception as e:  # noqa: BLE001
            print(f"  control rejected as expected: {label}: {type(e).__name__}")

    # 3. TuxRazer's output classes vs input-remapper's uinputs.
    codes_path = os.path.join(args.dump_dir, "codes.json")
    if os.path.exists(codes_path):
        with open(codes_path) as f:
            codes = json.load(f)
        mismatches = []
        for c in codes:
            name, code, cls = c["name"], c["code"], c["class"]
            if cls is None:
                continue
            ir_code = keyboard_layout.get(name)
            if ir_code != code:
                mismatches.append(f"{name}: TuxRazer {code}, input-remapper {ir_code}")
                continue
            if not GlobalUInputs.can_default_uinput_emit(cls, EV_KEY, code):
                mismatches.append(f"{name} ({code:#x}): TuxRazer says '{cls}', uinput can't emit it")
        # Codes input-remapper can emit that TuxRazer refuses (informational).
        tux_ok = {c["code"] for c in codes if c["class"]}
        ir_emit = set(DEFAULT_UINPUTS["keyboard"][EV_KEY]) | set(DEFAULT_UINPUTS["mouse"][EV_KEY])
        missing = sorted(ir_emit - tux_ok)
        print(f"  codes.json: {len(codes)} names, {len(mismatches)} mismatches; "
              f"{len(missing)} emittable codes without a TuxRazer name")
        if missing:
            print(f"    (info) e.g. {[hex(x) for x in missing[:12]]}")
        failures += [f"codes.json: {m}" for m in mismatches]

    print(f"\n{checked} mappings checked, {len(failures)} failure(s)")
    for f in failures:
        print(f"FAIL {f}")
    return 1 if failures else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SystemExit:
        raise
    except Exception:  # noqa: BLE001
        traceback.print_exc()
        sys.exit(2)
