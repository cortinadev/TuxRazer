# Button and key remapping

> **Mostly untested on hardware.** For the Cobra HyperSpeed's DPI click and hold, docked in a Mouse Dock Pro with a patched OpenRazer, the driver and input-remapper path has been validated by hand: driver mode, the `KEY_F23`/`KEY_F24` events and a hand-written preset. The same flow driven from TuxRazer's UI (assigning in the Buttons tab, Save and apply, the driver-mode lifecycle, TuxRazer's DPI cycling and the Re-apply banner) is **pending**. Everything else on this page is covered by automated tests only (fake sysfs, a private test bus, golden preset files and the gesture task's unit tests). The wired Cobra is untested.

## How it works

OpenRazer cannot remap buttons or keys, so TuxRazer uses [input-remapper](https://github.com/sezanzeb/input-remapper) (GPL-3.0-or-later), an external tool you install yourself. input-remapper runs a root service that grabs the device's input nodes and re-emits events through virtual devices. TuxRazer stays unprivileged:

1. It stores its own remap profiles in `$XDG_CONFIG_HOME/tuxrazer/remaps/<id>.json` (usually `~/.config`).
2. It reads the device's inputs from sysfs, without opening `/dev/input`.
3. On apply, it compiles the profile into an input-remapper preset, `presets/<device group>/TuxRazer - <profile name>.json` under `~/.config/input-remapper-2/`. It creates `config.json` there if missing and never rewrites an existing one.
4. It asks the root service, over the system D-Bus (`inputremapper.Control`), to use that directory and start injecting.

Remaps apply **only when you press Save and apply**. TuxRazer adds no autoload entry, so after a reboot or a replug you apply the profile again. **Stop remapping** restores normal behaviour.

## Using it

Open a device's page and go to the **Buttons** tab. The tab appears when TuxRazer can find the device's input nodes. Create a profile, edit buttons or keys, then press **Save and apply**.

- **Mice (and docked mice):** mouse buttons only. A docked mouse is remapped through the dock's input device, because that is where its events come from. While a mouse is docked, set up its buttons on the mouse's page; the dock's page links there instead of showing its own Buttons tab.
- **Keyboards:** the standard keys (main block, navigation, keypad, common media keys).
- **Cobra HyperSpeed DPI button:** two extra inputs, **DPI button (click)** and **DPI button (hold)**, with TuxRazer's patched OpenRazer driver. See [The DPI button](#the-dpi-button-cobra-hyperspeed).

## Actions

| Action | What it does |
|---|---|
| Key or combination | Send another key, mouse button or shortcut (up to 6 keys, held while the input is held). |
| Macro | Up to 200 steps: keys or combinations, waits (1 to 10 000 ms) and text (up to 500 characters). At most 900 compiled steps after text expansion (see below). |
| Disabled | The input does nothing. |
| Gesture | Hold a mouse button and swipe (see below). |

**Text in macros** is expanded into key presses for your keyboard layout, detected from Hyprland or `localectl`. Only `us` and `es` are supported, and only characters that layout can type with a key, Shift or AltGr (including dead-key sequences).

A macro may compile to at most **900 steps** after text expansion, because input-remapper silently drops longer chains. A key combination counts one per key, a wait counts one and each typed character counts at least one (on `es`, an accented letter counts 2: the dead key and the letter; modifiers add to the count). TuxRazer refuses to save or apply a longer macro.

The UI asks for confirmation before remapping the left button and will not let you disable both the left and right buttons.

## Gestures

A gesture only does something once your compositor binds the shortcut it sends (see [below](#binding-gestures-in-hyprland)). Gestures work like the gesture button of a Logitech MX Master, following the behaviour of [MacRazer](https://github.com/SorcRR/MacRazer):

- Any mouse button except left and right can be the gesture button.
- While it is held, the net movement is summed. The first axis to reach the threshold fires its direction **once**. The dominant axis wins and an exact tie counts as horizontal.
- Release without a swipe runs the **click** action (by default the button's own click).
- Pressing another key or button of the same device during the hold cancels.
- The pointer keeps moving. The gesture button's own press never reaches applications, so dragging with it is not possible.

The threshold is in mouse counts (default 50), so it depends on your DPI.

Gestures need the [patched input-remapper](#installing-input-remapper) with the `gesture()` macro. It is not part of upstream input-remapper. Without it, other actions still work.

### Binding gestures in Hyprland

input-remapper can send keys but cannot run commands, so a gesture sends a shortcut and you bind that shortcut in your compositor. New gestures default to Super+Ctrl+arrow.

The Hyprland helper in the Buttons tab suggests lines to copy, in one of two formats. **TuxRazer never writes your configuration files.**

- **Lua** (`~/.config/hypr/hyprland.lua`, the default):

  ```lua
  hl.bind("SUPER + CTRL + right", hl.dsp.focus({ workspace = "e+1" }))
  hl.bind("SUPER + CTRL + left", hl.dsp.focus({ workspace = "e-1" }))
  hl.bind("SUPER + CTRL + up", hl.dsp.exec_cmd("your-overview-command"))
  hl.bind("SUPER + CTRL + down", hl.dsp.window.float({ action = "toggle" }))
  ```

- **Classic** (`~/.config/hypr/hyprland.conf`):

  ```ini
  bind = SUPER CTRL, right, workspace, e+1
  bind = SUPER CTRL, left, workspace, e-1
  bind = SUPER CTRL, up, togglespecialworkspace
  bind = SUPER CTRL, down, togglefloating
  ```

The actions are starting points; change them as you like, then run `hyprctl reload`.

- Keys other than letters, digits and keys named the same on every layout (arrows, F keys and the like) are suggested as `code:<evdev code + 8>`, so the bind also works on non-US layouts. For example, `KEY_SEMICOLON` becomes `code:47`.
- AltGr (Right Alt) is never suggested as a modifier. The helper shows a warning instead; use Left Alt.

## The DPI button (Cobra HyperSpeed)

The Cobra HyperSpeed's firmware handles its DPI button itself. With a [locally patched OpenRazer driver](install.md#3-docked-mice-and-the-dpi-button-optional-unofficial-patch) (not distributed in this repository), the button reaches Linux in the mouse's **driver mode**: a short press arrives as `KEY_F23` (a ~40 ms pulse sent when the press is *released*) and a long press as `KEY_F24` (down about a second into the hold, up at release). In driver mode the firmware stops cycling DPI.

TuxRazer offers the two inputs only when it detects the patched driver:

- **Docked** (paired PID 0x00DB on a Mouse Dock Pro): the dock's interface-0 input advertises `KEY_F23` and `KEY_F24`. Its HID descriptor has no keyboard usages, so only the patch sets them. The keys are read from the dock's interface 1.
- **Wired** (0x00DA, **not validated on hardware**): the keyboard interface advertises every key anyway, so TuxRazer checks that the loaded razermouse version's DKMS source (`/usr/src/openrazer-driver-<version>/driver/razermouse_driver.c`) carries the patch.

DPI click cannot be a gesture button (nothing arrives until the press is over). DPI hold can, but the gesture only starts about a second into the hold.

Driver mode is set through the OpenRazer daemon (`razer.device.misc.setDeviceMode`), unprivileged, and only for profiles that use the DPI button:

- **Save and apply** with a profile that binds DPI click or DPI hold switches the mouse to driver mode (`3:0`), reads it back, then starts remapping. Applying a profile that binds neither returns it to normal mode (`0:0`) if TuxRazer had switched it.
- **Stop remapping**, or deleting the applied profile, returns it to normal mode.
- When the mouse reappears (replug, OpenRazer restart, driver reload) while such a profile is applied, TuxRazer sets driver mode again, because the driver forgets it.
- While TuxRazer runs and **DPI click is left unassigned**, TuxRazer cycles your DPI stages on a short press, reading the button from the interface's `hidraw` node (read-only, through the uaccess ACL). If it cannot read that node, the Buttons tab says so. On the **wired** Cobra this does not work: the patched driver removes the click from the report before `hidraw` sees it (a known issue), and the tab says so too.

If TuxRazer quits while a profile keeps the mouse in driver mode, remapping goes on but nothing cycles DPI on a short press. **Stop remapping** in a later session still returns the mouse to normal mode.

### Stale presets

input-remapper matches each mapping to an input node by a hash of the node's capabilities and name. If those change after you apply a profile (for example a driver update adds keys to a node), input-remapper silently stops matching those mappings. TuxRazer compiles the applied profile again for the current nodes and compares it with the preset on disk. When they differ, the Buttons tab shows **Re-apply**. TuxRazer never re-applies by itself.

## Installing input-remapper

For keys, combinations, macros and disabling, a stock input-remapper is enough in principle (TuxRazer targets the 2.2.1 D-Bus methods). For gestures, on Arch and derivatives, build the patched package from [`packaging/input-remapper`](../packaging/input-remapper/README.md):

```sh
sudo pacman -S --needed base-devel python-dasbus python-pydbus
cd packaging/input-remapper
makepkg -s
sudo pacman -U input-remapper-2.2.1-1.2-any.pkg.tar.zst
sudo systemctl enable --now input-remapper
```

`pkgrel` 1.2 fixes a second press that was lost when it came within about 20 ms of a click (the gesture button's click action). The package has the same name as the AUR `input-remapper`, so it replaces it, and a newer AUR release will supersede it (losing gestures). The service has no D-Bus activation, so it must be enabled. Then press **Check again** in the Buttons tab.

On other distributions, the Diagnostics page shows the package command. Those packages have no `gesture()`.

## Security hardening (recommended)

input-remapper's packaged D-Bus policy lets **any local user** call its root service. That includes pointing it at a preset directory of their choice, which can inject keystrokes into your session. The risk is low on a single-user PC, but you can close it. The **Diagnostics** page warns about it and prints the commands; TuxRazer never installs the policy. The drop-in it proposes, `/etc/dbus-1/system.d/zz-tuxrazer-input-remapper.conf`, allows only root and you:

```xml
<busconfig>
  <policy context="default"><deny send_destination="inputremapper.Control"/></policy>
  <policy user="root"><allow send_destination="inputremapper.Control"/></policy>
  <policy user="YOUR_USER"><allow send_destination="inputremapper.Control"/></policy>
</busconfig>
```

The text is defined once, in TuxRazer's diagnostics (`HARDENING_POLICY_TEMPLATE`); the [packaging README](../packaging/input-remapper/README.md#hardening-the-d-bus-policy-recommended-manual) mirrors it on one line. Replace `YOUR_USER`, then run `sudo systemctl reload dbus`. To check it, run this as another user; it should be denied:

```sh
busctl call inputremapper.Control /inputremapper/Control inputremapper.Control hello s x
```

## Limitations

- Untested on hardware, except the driver and input-remapper path of the docked Cobra's DPI button.
- No autoload and no per-application profiles.
- Profiles are tied to one device.
- The config directory setting of input-remapper's service is global: another tool or user can change it. TuxRazer sets it again right before each apply.
- TuxRazer remembers which profile is active only for the current app session.
- Deleting the applied profile stops remapping. If stopping fails, the profile is still deleted and the error is shown.
- The gesture threshold slider goes from 10 to 300 counts; the number field accepts up to 1000.
- Two identical devices share a preset directory.

## Troubleshooting

Start with the **Diagnostics** page (`remap.installed`, `remap.daemon`, `remap.dbus`, `remap.gestures`, `remap.security`).

| Symptom | What to check |
|---|---|
| "input-remapper is not installed" or "not running" | Install it; `sudo systemctl enable --now input-remapper`. |
| "Gestures are unavailable" | The installed build lacks `gesture()`; install the patched package and restart the service (`sudo systemctl restart input-remapper`). |
| "input-remapper could not apply the remap profile" | `journalctl -u input-remapper -b`. |
| "could not take over the device" (`NO_GRAB`) | Another program grabs the device exclusively (for example keyd or evsieve). |
| DPI button does nothing, or the daemon stops working, after reloading the driver modules | udev may have left sysfs root-owned: run `sudo udevadm trigger --action=add --subsystem-match=hid`, then `systemctl --user restart openrazer-daemon.service`. |
| Access denied on the bus | A D-Bus policy is blocking your user; check the drop-in above. |
| Stuck or wrong behaviour | **Stop remapping**, or `sudo systemctl stop input-remapper`. |

A Hyprland `device:` rule keyed on the Razer device name may stop matching while the device is grabbed, because events then come from input-remapper's virtual devices (not yet verified).
