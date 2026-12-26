#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""QA round 2: extra edge cases for the patched input-remapper `gesture()` task
(semantics in packaging/input-remapper/README.md), on top of the patch's own
tests/unit/test_macros/test_gesture.py.

Runs against a patched input-remapper 2.2.1 *source tree* (it needs the
tree's `tests/lib`), in a venv with system site-packages:

    cd <patched input-remapper tree>
    <venv>/bin/python -m unittest discover -s <TuxRazer>/packaging/qa \
        -p test_gesture_edges.py -t <TuxRazer>/packaging/qa

or: <venv>/bin/python <TuxRazer>/packaging/qa/test_gesture_edges.py --ir-tree <tree>

Known limitations would be marked `expectedFailure` with a QA note (none left).
"""

import asyncio
import os
import sys
import unittest

if __name__ == "__main__" and "--ir-tree" in sys.argv:
    i = sys.argv.index("--ir-tree")
    tree = sys.argv[i + 1]
    del sys.argv[i : i + 2]
    os.chdir(tree)
    sys.path.insert(0, tree)
elif os.getcwd() not in sys.path:
    sys.path.insert(0, os.getcwd())

from evdev.ecodes import (  # noqa: E402
    BTN_EXTRA,
    BTN_SIDE,
    EV_KEY,
    KEY_D,
    KEY_L,
    KEY_LEFTMETA,
    KEY_R,
    KEY_U,
    KEY_UP,
    REL_HWHEEL,
    REL_X,
    REL_Y,
)

from inputremapper.configs.mapping import Mapping  # noqa: E402
from inputremapper.injection.macros.parse import Parser  # noqa: E402
from inputremapper.input_event import InputEvent  # noqa: E402
from tests.lib.test_setup import test_setup  # noqa: E402
from tests.unit.test_macros.macro_test_base import (  # noqa: E402
    DummyMapping,
    MacroTestBase,
)

GESTURE = (
    "gesture(threshold={t}, up=key(KEY_U), down=key(KEY_D), "
    "left=key(KEY_L), right=key(KEY_R), click=key(BTN_SIDE))"
)
REL_WHEEL_HI_RES = 0x0B
REL_HWHEEL_HI_RES = 0x0C
OTHER_HASH = "f" * 32


def tap(code):
    return [(EV_KEY, code, 1), (EV_KEY, code, 0)]


def side_mapping(symbol):
    """A real Mapping whose trigger is BTN_SIDE, as TuxRazer writes it."""
    return Mapping(
        input_combination=[{"type": EV_KEY, "code": BTN_SIDE, "origin_hash": "0" * 32}],
        target_uinput="keyboard + mouse",
        output_symbol=symbol,
        macro_key_sleep_ms=10,
        release_combination_keys=False,
    )


@test_setup
class TestGestureEdges(MacroTestBase):
    async def release_sequence(self, macro, event):
        # Like MacroTestBase.release_sequence, but iterates a copy: the
        # gesture removes its listener as soon as it decides.
        for listener in self.context.listeners.copy():
            asyncio.ensure_future(listener(event))
            await asyncio.sleep(0)
        macro.release_trigger()

    async def send(self, event):
        for listener in self.context.listeners.copy():
            await listener(event)
        await asyncio.sleep(0)

    async def move(self, dx=0, dy=0, origin_hash=None):
        if dx:
            await self.send(InputEvent.rel(REL_X, dx, origin_hash=origin_hash))
        if dy:
            await self.send(InputEvent.rel(REL_Y, dy, origin_hash=origin_hash))

    async def press(self, macro, wait=0.02):
        await self.trigger_sequence(macro, InputEvent.key(BTN_SIDE, 1))
        await asyncio.sleep(wait)

    async def release(self, macro, wait=0.1):
        await self.release_sequence(macro, InputEvent.key(BTN_SIDE, 0))
        await asyncio.sleep(wait)

    def parse(self, code, mapping=DummyMapping):
        return Parser.parse(code, self.context, mapping)

    async def test_threshold_10_and_1000(self):
        macro = self.parse(GESTURE.format(t=10))
        await self.press(macro)
        await self.move(dx=9)
        await asyncio.sleep(0.03)
        self.assertListEqual(self.result, [])
        await self.move(dx=1)
        await self.release(macro)
        self.assertListEqual(self.result, tap(KEY_R))

        self.result = []
        macro = self.parse(GESTURE.format(t=1000))
        await self.press(macro)
        for _ in range(111):
            await self.move(dy=9)  # 999
        await asyncio.sleep(0.03)
        self.assertListEqual(self.result, [])
        await self.move(dy=1)
        await self.release(macro)
        self.assertListEqual(self.result, tap(KEY_D))

    async def test_single_big_event_fires_once(self):
        macro = self.parse(GESTURE.format(t=50))
        await self.press(macro)
        await self.move(dx=-5000)
        await self.move(dy=-5000)
        await self.release(macro)
        self.assertListEqual(self.result, tap(KEY_L))

    async def test_movement_after_release_does_nothing(self):
        macro = self.parse(GESTURE.format(t=50))
        await self.press(macro)
        await self.move(dx=30)
        await self.release(macro)
        self.assertListEqual(self.result, tap(BTN_SIDE))
        await self.move(dx=500)
        await asyncio.sleep(0.05)
        self.assertListEqual(self.result, tap(BTN_SIDE))
        self.assertEqual(len(self.context.listeners), 0)

    async def test_hi_res_and_horizontal_wheel_ignored(self):
        macro = self.parse(GESTURE.format(t=50))
        await self.press(macro)
        for code in (REL_WHEEL_HI_RES, REL_HWHEEL_HI_RES, REL_HWHEEL):
            for _ in range(5):
                await self.send(InputEvent.rel(code, 120))
        await self.release(macro)
        self.assertListEqual(self.result, tap(BTN_SIDE))

    async def test_own_trigger_does_not_cancel_with_real_mapping(self):
        # With a real Mapping, the trigger (BTN_SIDE) is excluded from the
        # "another button cancels" rule, even if its press reaches the listener.
        macro = self.parse(GESTURE.format(t=50), side_mapping(GESTURE.format(t=50)))
        await self.press(macro)
        await self.send(InputEvent.key(BTN_SIDE, 1))
        await self.move(dy=-60)
        await self.release(macro)
        self.assertListEqual(self.result, tap(KEY_U))

    async def test_events_of_other_nodes_count(self):
        # Listeners see every grabbed node of the group: REL from one node and a
        # button press from another node are treated alike.
        macro = self.parse(GESTURE.format(t=50))
        await self.press(macro)
        await self.move(dx=60, origin_hash=OTHER_HASH)
        await self.release(macro)
        self.assertListEqual(self.result, tap(KEY_R))

        self.result = []
        macro = self.parse(GESTURE.format(t=50))
        await self.press(macro)
        await self.send(InputEvent.key(BTN_EXTRA, 1, origin_hash=OTHER_HASH))
        await self.move(dx=60)
        await self.release(macro)
        self.assertListEqual(self.result, [])

    async def test_release_during_modifier_output_leaves_nothing_held(self):
        sym = (
            "gesture(threshold=50, up=modify(KEY_LEFTMETA, key(KEY_UP)), "
            "click=key(BTN_SIDE))"
        )
        macro = self.parse(sym)
        await self.press(macro)
        await self.move(dy=-50)
        # release while modify() is still sleeping between its events
        await self.release(macro, wait=0.2)
        self.assertListEqual(
            self.result,
            [
                (EV_KEY, KEY_LEFTMETA, 1),
                (EV_KEY, KEY_UP, 1),
                (EV_KEY, KEY_UP, 0),
                (EV_KEY, KEY_LEFTMETA, 0),
            ],
        )
        self.assertFalse(macro.running)

    async def test_quick_second_press_during_click_is_tracked(self):
        # QA round 2, bug 8 (fixed in pkgrel 1.2): the click runs after the
        # release and takes 2 * macro_key_sleep_ms. A second press during that
        # window finds the macro still running, so MacroHandler doesn't restart
        # it; the gesture task now tracks that press as a new hold itself.
        macro = self.parse(GESTURE.format(t=50))
        await self.press(macro)
        await self.release(macro, wait=0.002)
        await self.press(macro, wait=0.05)
        await self.move(dx=80)
        await self.release(macro)
        self.assertListEqual(self.result, tap(BTN_SIDE) + tap(KEY_R))


if __name__ == "__main__":
    unittest.main()
