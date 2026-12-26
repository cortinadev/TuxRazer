# TuxRazer

An open-source Linux desktop app for configuring Razer peripherals through the [OpenRazer](https://github.com/openrazer/openrazer) daemon. A native app written in Rust with a [Slint](https://slint.dev) UI, with no web engine or Node.js.

> **Status: pre-release / early development. There is no stable release yet.**
> Physical validation is partial: a Huntsman V2 TKL, a Mouse Dock Pro and a Cobra HyperSpeed (wired, and docked with a patched OpenRazer). See [`docs/compatibility.md`](docs/compatibility.md).

TuxRazer is an independent project. "Razer" is a trademark of Razer Inc. This project is not affiliated with or endorsed by Razer. No Razer logos or product images are bundled.

## Features

- **Device detection** through the OpenRazer daemon on the D-Bus session bus (`org.razer`), with hotplug and daemon up/down handling.
- **Capability-driven UI.** Controls appear only for what the daemon exposes for a device (found by D-Bus introspection), never from model-name guesses.
- **Performance:** DPI (X/Y where supported, on-device stage switching), polling rate, battery and power (battery level, charging, idle timeout, low-battery threshold).
- **Live DPI.** The DPI shown for the selected mouse is re-read every second while its Performance tab is on screen; other state is polled every 30 s.
- **Lighting:** per-zone brightness and effects. On multi-zone mice, "All LEDs" is the primary zone and other zones can follow it or keep their own settings.
- **Docked devices** are grouped under their dock. A docked mouse needs a [locally patched, unofficial OpenRazer](docs/install.md#3-docked-mice-and-the-dpi-button-optional-unofficial-patch).
- **Button and key remapping** through input-remapper: keys, combinations, macros, disable and MX-Master-style gestures (gestures need a patched input-remapper, and their shortcuts only do something once you bind them in your compositor). The Buttons tab includes a Hyprland helper. See [remapping](docs/remapping.md).
- **Cobra HyperSpeed DPI button** remappable as separate click and hold inputs (needs the patched OpenRazer; [driver path validated docked; TuxRazer's UI flow pending; wired untested](docs/remapping.md#the-dpi-button-cobra-hyperspeed)).
- **Profiles.** Local JSON profiles; applying one writes only the settings that differ from the device's current state.
- **Diagnostics page.** Read-only checks (daemon, groups, DKMS, modules, sysfs permissions, USB, conflicts, tray, input-remapper) with per-distro fix commands you can copy. TuxRazer never runs them.
- **Optional product images**, off by default.
- **Single instance** and, when a StatusNotifier host is present, a **system tray**; without one, closing the window quits.
- **Mock mode** for demos and testing without hardware.

## Screenshots

Mock mode (fake device fixtures, no hardware). The device drawings are TuxRazer's own line art, not product images.

![TuxRazer in mock mode: the Performance tab of the mock Cobra HyperSpeed](docs/screenshots/devices-mock.png)

| Lighting | Buttons (sample data) |
|---|---|
| ![Lighting tab: All LEDs with a logo override, beside a line-art mouse](docs/screenshots/lighting-mock.png) | ![Buttons tab: remappable inputs around a line-art mouse](docs/screenshots/buttons-mock.png) |
| **Keyboard** | **Dock** |
| ![Huntsman V2 TKL (mock) Performance tab](docs/screenshots/devices-keyboard-mock.png) | ![Mouse Dock Pro (mock) Lighting tab](docs/screenshots/devices-dock-mock.png) |
| **Profiles** | **Diagnostics (sample report)** |
| ![Profiles view with an apply report](docs/screenshots/profiles-mock.png) | ![Diagnostics view with sample checks and fix commands](docs/screenshots/diagnostics-mock.png) |

## Install (from source, Arch/CachyOS)

There are no published packages of the native app yet.

```sh
sudo pacman -S --needed base-devel rust fontconfig freetype2 libxkbcommon wayland libglvnd \
  libx11 libxcursor libxi libxrandr
sudo pacman -S --needed openrazer-daemon openrazer-driver-dkms   # device backend
sudo gpasswd -a $USER openrazer                                  # then log out and back in
git clone https://github.com/cortinadev/TuxRazer.git && cd TuxRazer
cargo run --release -p tuxrazer-gui
```

Full instructions, other distros and troubleshooting: [`docs/install.md`](docs/install.md).

### Mock demo (no hardware, no OpenRazer)

```sh
TUXRAZER_PROVIDER=mock cargo run -p tuxrazer-gui
```

Mock devices are fixtures, not evidence that real hardware works.

## Documentation

- [Install](docs/install.md)
- [Remapping](docs/remapping.md)
- [Architecture](docs/architecture.md)
- [Compatibility](docs/compatibility.md)
- [Roadmap](docs/roadmap.md)
- [Development](docs/development.md)
- [Research notes](docs/research.md) and [project mandate](docs/mandate.md) (Spanish)
- [Contributing](CONTRIBUTING.md), [NOTICE](NOTICE)

## Limitations

- Depends on OpenRazer: a device is usable only if OpenRazer supports it. Support status is source-level until physically validated.
- No DPI stage editing (only switching the active stage) and no custom per-key matrix effects.
- Devices that report DPI only through `availableDPI` are not handled yet.
- Wave direction and the idle/low-battery ranges follow OpenRazer conventions and are not yet confirmed on hardware.
- Daemon restart recovery was validated on hardware; physical USB unplug/replug has not been tested. Hotplug otherwise has been tested against the mock, a fake D-Bus daemon and unit tests.
- Linux only. Arch/CachyOS is the primary target and the only one with a package recipe. There are no `.deb` or AppImage builds yet.

## Privacy and security

- **No telemetry.** No network access unless you turn on product images (off by default). Then TuxRazer downloads each device's official image once, from the address the OpenRazer daemon reports (only `dl.razerzone.com` or `assets.razerzone.com`), and caches it on your computer. The download reveals your IP address to Razer. See [product images](docs/architecture.md#product-images).
- **No root.** The app refuses to run as root and never executes privileged commands. Remapping is done by input-remapper's root service; see its [security hardening](docs/remapping.md#security-hardening-recommended). Diagnostics fix commands are text for you to review and run yourself.
- **Validated input.** Writes are checked against device capabilities. See [security boundaries](docs/architecture.md#security-boundaries).

## License

GPL-3.0-or-later. See [`LICENSE`](LICENSE).

## Credits

TuxRazer talks to the daemon of [OpenRazer](https://github.com/openrazer/openrazer) and would not exist without it. Remapping uses [input-remapper](https://github.com/sezanzeb/input-remapper). Design inspiration, with no code copied (see [NOTICE](NOTICE)):

- [Polychromatic](https://github.com/polychromatic/polychromatic): UX and the troubleshooter checks.
- [RazerGenie](https://github.com/z3ntu/RazerGenie) and libopenrazer: non-Python D-Bus client approach.
- [MacRazer](https://github.com/SorcRR/MacRazer): UX inspiration and the gesture behaviour.
