# Remapping: hardware checklist (morning test)

For the owner's machine: CachyOS, Hyprland, layout `es`, Huntsman V2 TKL, Mouse Dock
Pro with the Cobra HyperSpeed docked. Each step lists what to do and what you should
see. If a step fails, write down what happened, run the recovery section and stop.

Recovery, at any point:

```sh
sudo systemctl stop input-remapper   # every remap stops; devices behave normally
```

If even that is hard to reach (for example the keyboard is remapped badly), switch to
a TTY with Ctrl+Alt+F3, log in there and run the same command. Unplugging the device
and plugging it back in also releases input-remapper's grab.

## 1. Install

1. Install the two missing dependencies:
   `sudo pacman -S --needed python-dasbus python-pydbus`
2. Install the patched package (1.2), from the folder that holds it:
   `sudo pacman -U input-remapper-2.2.1-1.2-any.pkg.tar.zst`
3. Check that the gesture task is there:
   `ls /usr/lib/python3*/site-packages/inputremapper/injection/macros/tasks/gesture.py`
   You should see one path.
4. Enable and start the service:
   `sudo systemctl enable --now input-remapper`
5. Check it: `systemctl is-active input-remapper` should print `active`.
6. Optional hardening (see `packaging/input-remapper/README.md`): add the
   `zz-tuxrazer-input-remapper.conf` D-Bus policy with your user name, then
   `sudo systemctl reload dbus`.

Don't install `input-remapper-git` from the AUR: it has no `gesture()` and replaces the
patched package.

## 2. TuxRazer diagnostics

Start TuxRazer, open **Diagnostics** and press **Run again**. The remapping checks should
show:

| Check | Expected |
|---|---|
| input-remapper (button remapping) | Pass: "input-remapper 2.2.1 is installed." |
| input-remapper system service | Pass: "input-remapper.service is active." |
| input-remapper on the system bus | Pass: "inputremapper.Control answers on the system bus." |
| Mouse gestures | Pass: "input-remapper has the gesture() macro." |
| input-remapper D-Bus access | Warn without the hardening, Pass with it |

Any Fail: copy the check's detail and stop.

## 3. Mouse: side button to Ctrl+C

1. Select **Razer Cobra HyperSpeed** (under the Mouse Dock Pro). Open **Buttons**. The
   banner should say input-remapper is ready and gestures are supported.
2. Create a profile named `QA`.
3. Edit **Side button (back)**, choose **Key or combination**, record Ctrl+C, then press
   **Done** and **Save and apply**.
4. You should see the "Active: QA" badge and the message "“QA” is applied".
5. Select some text in a text editor, press the side button, and paste with Ctrl+V.
   The selected text is pasted.
6. The other buttons, the wheel and the cursor still work normally.

## 4. Mouse: macro

1. Edit **Side button (forward)** and choose **Macro** with these steps:
   key Ctrl+L, wait 100 ms, text `Hola @ñá€ ¿?`, key Enter.
2. Press **Save and apply**.
3. Focus the address bar of a browser in a new tab and press the forward button.
   You should see `Hola @ñá€ ¿?` typed and then Enter pressed.
4. Also try typing `´` and `¨` on their own. They should come out as `´` and `¨`
   (QA found `'` and `"`; this is fixed).

## 5. Mouse: gesture on the side button

1. Add the suggested **Lua** binds to `~/.config/hypr/hyprland.lua` (or add the same
   shortcuts to your own keybind setup), then run `hyprctl reload`. The Hyprland helper
   in the Buttons section shows them once the gesture is configured (step 2). For this
   test, the swipe-up line runs a notification in place of the helper's
   `your-overview-command` placeholder:

   ```lua
   hl.bind("SUPER + CTRL + up", hl.dsp.exec_cmd("notify-send 'swipe up'"))
   hl.bind("SUPER + CTRL + down", hl.dsp.window.float({ action = "toggle" }))
   hl.bind("SUPER + CTRL + left", hl.dsp.focus({ workspace = "e-1" }))
   hl.bind("SUPER + CTRL + right", hl.dsp.focus({ workspace = "e+1" }))
   ```

   TuxRazer never writes this file for you.

2. Edit **Side button (back)**, choose **Gesture** with threshold 50. Set up to
   Super+Ctrl+Up, down to Super+Ctrl+Down, left to Super+Ctrl+Left, right to
   Super+Ctrl+Right, and click to **Original click**. Then **Save and apply**.
3. Hold the side button, move the mouse clearly to the right and release. You should
   go to the next workspace, once. Repeat for left, up and down.
4. Hold the button, move far to the right and then also up while still holding. Only
   the first direction fires.
5. Hold the button and move right and back left by the same amount, then release.
   Nothing fires, and "back" (the click) is sent once. In a browser, that is one page
   back.
6. Click the side button without moving it. The browser goes back one page.
7. Hold the side button, press the left button, move and release. Nothing fires and
   there is no click.
8. The cursor keeps moving during every gesture.
9. Double-click the side button quickly. Both clicks should register (the patched
   package 1.2 fixes a second press being lost within about 20 ms of a click).

## 6. Keyboard: Caps Lock to Esc

1. Select the **Huntsman V2 Tenkeyless**, open **Buttons**, and create a profile named
   `QA kbd`.
2. Search for `caps`, edit **Caps Lock**, choose **Key or combination** and record Esc. Then press
   **Save and apply**.
3. In a terminal running `cat`, or in vim, press Caps Lock. It acts as Esc, and
   the Caps Lock LED doesn't toggle.
4. Every other key types normally. Check `ñ`, `@` (AltGr+2) and Shift.

## 7. Stop restores normal behaviour

1. On the Cobra's **Buttons** section press **Stop remapping**. The badge should say
   "Not active".
2. The side buttons go back and forward again, with no gesture and no macro.
3. Do the same on the Huntsman. Caps Lock toggles caps again.
4. Run `systemctl is-active input-remapper`. It should still print `active`: Stop ends
   the remapping, not the service.

## 8. Fixes from QA round 2 to confirm

- **Mouse Dock Pro page:** with the Cobra docked, it shows no editable Buttons section,
  only a link to the Cobra's page.
- **Deleting an applied profile:** remapping stops. Try it with a throwaway profile.
- **Hyprland binds on es:** for keys such as `KEY_SEMICOLON`, `KEY_MINUS`, `KEY_SLASH`
  and `KEY_APOSTROPHE` the helper suggests `code:NN`, which should fire on `es`. Right
  Alt (AltGr) gets a warning and no bind.
- **Long macros:** a macro over 900 compiled steps is refused when you save (on es,
  an accented letter counts 2).

## 9. Recovery

- `sudo systemctl stop input-remapper` stops every remap.
- `journalctl -u input-remapper -b` shows the daemon's log. Look for `failed to
  Validate mapping` or `RecursionError`.
- Presets written by TuxRazer are in
  `~/.config/input-remapper-2/presets/Razer Razer Mouse Dock Pro/` and
  `.../Razer Razer Huntsman V2 Tenkeyless/` (files named `TuxRazer - <profile>.json`).
  You can delete them; TuxRazer rewrites them on the next Save and apply.
- To uninstall: `sudo systemctl disable --now input-remapper`, then
  `sudo pacman -R input-remapper`.
