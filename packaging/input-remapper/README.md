# input-remapper with the `gesture()` macro task

TuxRazer applies button and key remaps through
[input-remapper](https://github.com/sezanzeb/input-remapper) (GPL-3.0-or-later).
Stock input-remapper 2.2.1 can't do MX-Master-style gestures the way MacRazer does.
Its relative-axis triggers react to speed, not distance, can fire several times per
hold, and let the held button's click reach apps. This directory holds a local build
of input-remapper 2.2.1 that adds one macro task, `gesture()`.

- `0001-add-gesture-macro-task.patch`: `git format-patch` against tag `2.2.1`. It adds
  `inputremapper/injection/macros/tasks/gesture.py`, registers it in the macro parser,
  documents it in `readme/macros.md`, and adds `tests/unit/test_macros/test_gesture.py`.
- `PKGBUILD`: the AUR `input-remapper` 2.2.1-1 PKGBUILD plus the patch in `prepare()`.
  It keeps the same package name and conflicts. `pkgrel=1.2` sorts above the AUR's
  2.2.1-1 and TuxRazer's earlier 1.1, and below any newer AUR release.

The gesture semantics follow MacRazer (https://github.com/SorcRR/MacRazer,
GPL-2.0-or-later, `GestureRecognizer.swift` and `ButtonRemapper.swift`). The behaviour
was reimplemented in Python; no MacRazer code was copied. The patch is meant to be
proposed upstream later, once the owner agrees.

## Macro syntax (contract with the TuxRazer backend)

```text
gesture(threshold=50, up=<macro>, down=<macro>, left=<macro>, right=<macro>, click=<macro>)
```

- Every argument is optional. A missing direction does nothing (the hold still counts
  as a swipe, so `click` doesn't run). `click` defaults to nothing, so TuxRazer always
  passes it explicitly, e.g. `click=key(BTN_SIDE)`.
- `threshold` is an int or float > 0, in relative-axis counts. `0` and negative values
  are rejected when the preset is parsed. A `$variable` with a bad value logs an error
  and does nothing.
- The positional order is `threshold, up, down, left, right, click`. TuxRazer should
  use keyword arguments anyway.

Behaviour, per hold of the trigger:

1. The macro stays active while the button is held.
2. It sums the net `REL_X`/`REL_Y` read from the device group's *grabbed* nodes.
   input-remapper only grabs the nodes that hold an input of some mapping
   (`Injector._grab_devices`), so movement on a node with no mapped input is not seen.
   On the Cobra HyperSpeed, `BTN_SIDE`/`BTN_EXTRA` and `REL_X`/`REL_Y` are on the same
   node, so mapping a side button is enough. Going right and back left adds up to zero.
3. When `max(|dx|, |dy|) >= threshold`, the macro of the dominant axis runs, once.
   An exact tie goes horizontal, and up is negative Y. Nothing else fires in that hold.
4. On release, if no direction fired, `click` runs.
5. Pressing any other key or button (any `EV_KEY` press on a grabbed node of the group)
   during the hold cancels it: nothing fires, no click.
6. Movement events are only observed, never consumed, so the cursor keeps moving.
   Wheel axes are ignored.
7. A press that arrives while the previous hold's output is still running (the click
   takes 2 × `macro_key_sleep_ms`, ~20 ms) is tracked as a new hold once that output
   ends. input-remapper doesn't restart a running macro, so the task loops instead.
   Several presses inside that window count as one. (Fixed in pkgrel 1.2; 1.1 lost
   such a press.)

## Mapping in the preset

Use `gesture(...)` as the `output_symbol` of a mapping whose `input_combination` is the
button alone:

```json
{
  "input_combination": [{"type": 1, "code": 275, "origin_hash": "<hash of the node>"}],
  "target_uinput": "keyboard + mouse",
  "output_symbol": "gesture(threshold=50, up=modify(KEY_LEFTMETA, key(KEY_UP)), down=modify(KEY_LEFTMETA, key(KEY_DOWN)), left=modify(KEY_LEFTMETA, key(KEY_LEFT)), right=modify(KEY_LEFTMETA, key(KEY_RIGHT)), click=key(BTN_SIDE))"
}
```

- `target_uinput` must be able to emit every output. `keyboard + mouse` covers `KEY_*`
  and `BTN_LEFT`..`BTN_TASK`. A plain `keyboard` target rejects `key(BTN_SIDE)`.
- `release_combination_keys` does not matter here. input-remapper only forwards
  synthetic releases for combinations of two or more inputs (`_forward_release` in
  `combination_handler.py`). Writing `"release_combination_keys": false` is harmless if
  the backend wants to be explicit. Do **not** put the gesture button in a
  multi-input combination.
- The button's own press and release are consumed by the macro handler and never
  reach apps. `click` re-emits it as a tap on release, as MacRazer does. Dragging with
  the gesture button held is therefore not possible, also as in MacRazer.
- Direction outputs: use `key()` or `modify(MOD, key(X))` for shortcuts bound in
  Hyprland. `hold_keys(...)` would keep the keys down until the button is released.

## Detecting support

The backend checks whether this file exists:

```text
/usr/lib/python3.*/site-packages/inputremapper/injection/macros/tasks/gesture.py
```

`installation_info.py` still says `VERSION = "2.2.1"`, so the version string alone
can't tell a patched build from a stock one.

## Building

Run this from a copy of this directory:

```sh
makepkg -s       # makedepends: python-build python-installer python-wheel python-setuptools gettext
```

The source tarball's sha256 is the one from the AUR PKGBUILD. After changing the patch,
update its checksum (`updpkgsums`) and `.SRCINFO` (`makepkg --printsrcinfo > .SRCINFO`).

## Installing

Every other runtime dependency was already installed on the owner's machine
(2026-12-26), so only these two are missing:

```sh
sudo pacman -S --needed python-dasbus python-pydbus
sudo pacman -U input-remapper-2.2.1-1.2-any.pkg.tar.zst
sudo systemctl enable --now input-remapper
```

## Hardening the D-Bus policy (recommended, manual)

The packaged `/usr/share/dbus-1/system.d/inputremapper.Control.conf` lets **any local
user** call every method of the root daemon. That includes `set_config_dir`, which
makes the daemon load presets (and so type keystrokes) from any directory. On a
single-user PC the risk is low. To restrict it to root and your user, create
`/etc/dbus-1/system.d/zz-tuxrazer-input-remapper.conf` yourself (TuxRazer never writes
it). This is the same drop-in TuxRazer's Diagnostics page suggests
(`tuxrazer_diag::HARDENING_POLICY_TEMPLATE`), on one line, with `YOUR_USER` replaced by
your user name (`id -un`):

```xml
<busconfig><policy context="default"><deny send_destination="inputremapper.Control"/></policy><policy user="root"><allow send_destination="inputremapper.Control"/></policy><policy user="YOUR_USER"><allow send_destination="inputremapper.Control"/></policy></busconfig>
```

For example:

```sh
printf '%s\n' '<busconfig><policy context="default"><deny send_destination="inputremapper.Control"/></policy><policy user="root"><allow send_destination="inputremapper.Control"/></policy><policy user="YOUR_USER"><allow send_destination="inputremapper.Control"/></policy></busconfig>' \
  | sed "s/YOUR_USER/$(id -un)/" | sudo tee /etc/dbus-1/system.d/zz-tuxrazer-input-remapper.conf
sudo systemctl reload dbus
```

To check it, run
`busctl call inputremapper.Control /inputremapper/Control inputremapper.Control hello s x`
as another local user; that call should now be denied.
