#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Check TuxRazer's text-to-keystroke tables against xkbcommon.

Reads `strokes.json` and `codes.json` dumped by
`crates/tuxrazer-remap/tests/qa_preset_matrix.rs` and asks
`xkbcli how-to-type` (libxkbcommon, an independent oracle) how each
character is typed on the layout. A TuxRazer stroke sequence passes if it is
one of the direct-access or Compose sequences xkb lists.

    python3 packaging/qa/check_layout_xkb.py /tmp/qa-dump [--variant-es winkeys]

Also lists characters xkb can type directly that TuxRazer refuses (info).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys

# Direct rows:  KEYCODE KEYNAME LAYOUT <layout name> LEVEL [ MODS ]
DIRECT = re.compile(r"^(\d+)\s+\S+\s+\d+\s+.+?\s+\d+\s+\[([^\]]*)\]$")
# Compose rows: [NN] KEYSYM KEYCODE KEYNAME LAYOUT <layout name> LEVEL [ MODS ]
COMPOSE = re.compile(r"^(\d+\s+)?\S+\s+(\d+)\s+\S+\s+\d+\s+.+?\s+\d+\s+\[([^\]]*)\]$")


def mods_of(text: str) -> str | None:
    """xkb modifier list -> TuxRazer Mod name; None for combinations TuxRazer
    never produces (Lock, NumLock, ...)."""
    m = set(text.split())
    if m == set():
        return ""
    if m == {"Shift"}:
        return "shift"
    if m == {"Mod5", "LevelThree"}:
        return "altgr"
    return None


def how_to_type(ch: str, layout: str, variant: str) -> tuple[list, list]:
    args = ["xkbcli", "how-to-type", "--layout", layout]
    if variant:
        args += ["--variant", variant]
    out = subprocess.run(
        args + [f"U+{ord(ch):04X}"],
        capture_output=True,
        text=True,
        env={**os.environ, "LC_ALL": os.environ.get("QA_COMPOSE_LOCALE", "es_ES.UTF-8")},
        timeout=10,
    ).stdout
    direct, compose = [], []
    section = None
    current: list = []
    for line in out.splitlines():
        if line.startswith("=== Direct"):
            section = "d"
            continue
        if line.startswith("=== Access via Compose"):
            section = "c"
            continue
        if line.strip() == "---":
            if current:
                compose.append(current)
            current = []
            continue
        line = line.strip()
        if section == "d":
            mt = DIRECT.match(line)
            if mt and mods_of(mt.group(2)) is not None:
                direct.append([(mods_of(mt.group(2)), int(mt.group(1)) - 8)])
        elif section == "c":
            mt = COMPOSE.match(line)
            if not mt:
                continue
            num, keycode, mods = mt.groups()
            stroke = (mods_of(mods), int(keycode) - 8)
            if num is not None and current:
                compose.append(current)
                current = []
            current.append(stroke)
    if current:
        compose.append(current)
    compose = [seq for seq in compose if all(md is not None for md, _ in seq)]
    return direct, compose


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("dump_dir")
    ap.add_argument("--variant-es", default="winkeys")
    args = ap.parse_args()
    with open(os.path.join(args.dump_dir, "strokes.json")) as f:
        strokes = json.load(f)
    with open(os.path.join(args.dump_dir, "codes.json")) as f:
        code_of = {c["name"]: c["code"] for c in json.load(f)}

    failures = []
    for layout, variant in (("es", args.variant_es), ("us", "")):
        ok = refused = 0
        refused_typeable = []
        for ch, seq in strokes[layout].items():
            if ch in "\n\t":
                continue
            direct, compose = how_to_type(ch, layout, variant)
            if seq is None:
                refused += 1
                if direct:
                    refused_typeable.append(ch)
                continue
            mine = [(md, code_of[key]) for md, key in seq]
            if mine in direct or mine in compose:
                ok += 1
            else:
                failures.append(
                    f"{layout}: {ch!r} TuxRazer {seq} not in xkb direct={direct[:3]} compose={compose[:3]}"
                )
        print(f"{layout}({variant or '-'}): {ok} characters match xkb, {refused} refused by TuxRazer")
        if refused_typeable:
            print(f"  (info) typeable directly on {layout} but refused: {''.join(refused_typeable)}")
    for f in failures:
        print(f"FAIL {f}")
    print(f"{len(failures)} failure(s)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
