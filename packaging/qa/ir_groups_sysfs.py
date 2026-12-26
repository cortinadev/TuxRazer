#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Run input-remapper's own group discovery and device hash on this machine,
read-only, from sysfs.

input-remapper's `_FindGroups.run()` (groups.py) and `get_device_hash()`
(utils.py) open /dev/input/event* with python-evdev. When those nodes are
not readable by the user (no `input` group), this script swaps in a
sysfs-backed `InputDevice` that reproduces python-evdev's
`capabilities(absinfo=False)`:

- python-evdev's C `ioctl_capabilities` loops over the event types set in
  EVIOCGBIT(0) (types < EV_MAX) and calls EVIOCGBIT(type, KEY_MAX/8+1) for
  each, keeping codes < KEY_MAX; for type 0 (EV_SYN) that returns the type
  bitmap itself.
- The kernel's `handle_eviocgbit` only answers for EV_SYN/KEY/REL/ABS/MSC/
  LED/SND/FF/SW; EV_REP, EV_PWR and EV_FF_STATUS give -EINVAL, so the code
  list stays empty.
- `InputDevice._capabilities` drops types with no codes, so EV_REP never
  appears, and dict order is ascending type order.

Then input-remapper's unmodified `_FindGroups.run` and `get_device_hash`
run on those objects. If /dev/input is readable, pass `--real` to use
python-evdev itself (still read-only: no grab, no write).

    <venv>/bin/python -I packaging/qa/ir_groups_sysfs.py --ir-site <site-packages> [--sys /]

Prints JSON: [{key, name, paths, nodes: [{event, name, phys, hash}]}].
"""

from __future__ import annotations

import argparse
import glob
import json
import os
import sys
from collections import namedtuple

EV_MAX = 0x1F
KEY_MAX = 0x2FF
IOCTL_TYPES = {0x00: "ev", 0x01: "key", 0x02: "rel", 0x03: "abs", 0x04: "msc",
               0x05: "sw", 0x11: "led", 0x12: "snd", 0x15: "ff"}
WORD_BITS = 64 if sys.maxsize > 2**32 else 32

DeviceInfo = namedtuple("DeviceInfo", "bustype vendor product version")


def bits(text: str) -> list[int]:
    out = []
    for i, word in enumerate(reversed(text.split())):
        v = int(word, 16)
        out += [i * WORD_BITS + b for b in range(WORD_BITS) if v >> b & 1]
    return out


class SysfsInputDevice:
    """The parts of evdev.InputDevice that groups.py and utils.py use."""

    def __init__(self, path: str, sys_root: str = "/"):
        self.path = path
        event = os.path.basename(path)
        d = os.path.join(sys_root, "sys/class/input", event, "device")
        if not os.path.isdir(d):
            raise FileNotFoundError(path)

        def rd(name: str) -> str:
            try:
                with open(os.path.join(d, name)) as f:
                    return f.read().rstrip("\n")
            except FileNotFoundError:
                return ""

        self.name = rd("name")
        self.phys = rd("phys")
        self.uniq = rd("uniq")
        self.info = DeviceInfo(
            int(rd("id/bustype") or "0", 16),
            int(rd("id/vendor") or "0", 16),
            int(rd("id/product") or "0", 16),
            int(rd("id/version") or "0", 16),
        )
        ev = bits(rd("capabilities/ev"))
        raw = {}
        for t in [t for t in ev if t < EV_MAX]:
            if t == 0:
                codes = ev
            elif t in IOCTL_TYPES:
                codes = bits(rd(f"capabilities/{IOCTL_TYPES[t]}") or "0")
            else:
                codes = []  # EVIOCGBIT fails: no codes
            raw[t] = [c for c in codes if c < KEY_MAX]
        # InputDevice._capabilities: types without codes vanish.
        self._caps = {t: c for t, c in raw.items() if c}

    def capabilities(self, verbose=False, absinfo=True):
        assert not verbose
        return {t: list(c) for t, c in self._caps.items()}

    def close(self):
        pass


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--ir-site", required=True)
    ap.add_argument("--sys", default="/")
    ap.add_argument("--real", action="store_true", help="use python-evdev on /dev/input")
    ap.add_argument("--compare", help="TuxRazer's dump (tests/qa_real_sysfs.rs) to diff against")
    args = ap.parse_args()
    sys.argv[0] = "/usr/bin/input-remapper-service"
    os.environ["XDG_CONFIG_HOME"] = "/nonexistent-tuxrazer-qa"
    sys.path.insert(0, args.ir_site)

    import evdev
    from inputremapper import groups as ir_groups
    from inputremapper.utils import get_device_hash

    if not args.real:
        paths = [
            "/dev/input/" + os.path.basename(p)
            for p in glob.glob(os.path.join(args.sys, "sys/class/input/event*"))
        ]
        evdev.list_devices = lambda *a, **k: paths
        evdev.InputDevice = lambda p: SysfsInputDevice(p, args.sys)

    class Pipe:
        msg = None

        def send(self, m):
            Pipe.msg = m

    ir_groups._FindGroups(Pipe()).run()  # synchronously, no thread
    result = []
    for g in json.loads(Pipe.msg):
        g = json.loads(g)
        nodes = []
        for p in g["paths"]:
            dev = evdev.InputDevice(p)
            nodes.append({
                "event": os.path.basename(p),
                "name": dev.name,
                "phys": dev.phys,
                "hash": get_device_hash(dev),
                "classify": ir_groups.classify(dev).value,
            })
        result.append({"key": g["key"], "name": sorted(g["names"], key=len)[0],
                       "paths": g["paths"], "nodes": nodes})
    if not args.compare:
        print(json.dumps(result, indent=2))
        return 0
    with open(args.compare) as f:
        tux = json.load(f)
    diffs = []
    if [g["key"] for g in tux] != [g["key"] for g in result]:
        diffs.append(f"group keys: TuxRazer {[g['key'] for g in tux]} vs {[g['key'] for g in result]}")
    for a, b in zip(tux, result):
        for field in ("key", "name", "paths"):
            if a[field] != b[field]:
                diffs.append(f"{b['key']}: {field} {a[field]!r} != {b[field]!r}")
        for na, nb in zip(a["nodes"], b["nodes"]):
            if na["hash"] != nb["hash"]:
                diffs.append(f"{nb['event']}: hash {na['hash']} != {nb['hash']}")
    nodes = sum(len(g["nodes"]) for g in result)
    print(f"{len(result)} groups, {nodes} nodes compared, {len(diffs)} difference(s)")
    for d in diffs:
        print(f"DIFF {d}")
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main())
