# TuxRazer

An open-source Linux desktop app for configuring Razer peripherals through the [OpenRazer](https://github.com/openrazer/openrazer) daemon. Built with Tauri 2, React/TypeScript and Rust (zbus).

> **Status: pre-release / early development. There is no stable release yet.**
> Physical validation is partial: a Huntsman V2 TKL, a Mouse Dock Pro and a Cobra HyperSpeed (wired, and docked with a patched OpenRazer). Button remapping is untested on hardware. See [`docs/compatibility.md`](docs/compatibility.md).

TuxRazer is an independent project. "Razer" is a trademark of Razer Inc. This project is not affiliated with or endorsed by Razer. No Razer logos or product images are used.

## Features (as implemented)

- **Device detection** through the OpenRazer daemon on the D-Bus session bus (`org.razer`), with hotplug and daemon up/down handling.
- **Capability-driven UI.** Controls appear only for what the daemon exposes for a device (found by D-Bus introspection), never from model-name guesses.
- **DPI** (X/Y where supported, on-device stage switching), **polling rate**, **lighting** (per-zone brightness and effects; "All LEDs" on multi-zone mice) and **battery and power** cards (battery level, charging, idle timeout, low-battery threshold).
- **Polling.** A read-only 30 s poll refreshes state such as battery and DPI.
- **Docked devices** are grouped under their dock. A docked mouse needs a [locally patched, unofficial OpenRazer](docs/install.md#3-docked-mice-optional-unofficial-patch).
- **Button and key remapping** through input-remapper: keys, combinations, macros, disable and MX-Master-style gestures (gestures need a patched input-remapper). **Untested on hardware.** See [remapping](docs/remapping.md).
- **Profiles.** Local JSON profiles; applying a profile writes only the settings that differ from the device's current state.
- **OpenRazer diagnostics page.** Read-only checks (daemon, group membership, DKMS, modules, sysfs permissions, USB, conflicts, tray) with per-distro fix commands you can copy. TuxRazer never runs them.
- **System tray** when a StatusNotifier host is present; otherwise the app runs without one and closing the window quits.
- **Mock mode** for demos and testing without hardware.

## Screenshots

Mock mode (fake device fixtures, no hardware). Device illustrations are generic line art drawn for TuxRazer, not product images:

![TuxRazer in mock mode: the Cobra HyperSpeed (mock) Performance tab](docs/screenshots/devices-mock.png)

| Buttons | Lighting |
|---|---|
| ![Buttons tab: remappable inputs around a generic mouse outline](docs/screenshots/buttons-mock.png) | ![Lighting tab of the mock mouse](docs/screenshots/lighting-mock.png) |
| **Keyboard** | **Dock** |
| ![Huntsman V2 TKL (mock) Performance tab](docs/screenshots/devices-keyboard-mock.png) | ![Mouse Dock Pro (mock) Lighting tab](docs/screenshots/devices-dock-mock.png) |

Profiles:

![Profiles view](docs/screenshots/profiles-mock.png)

Real app on the OpenRazer backend with a physical Huntsman V2 TKL (taken before the current visual design):

![TuxRazer on the OpenRazer backend with a Huntsman V2 TKL](docs/screenshots/devices-openrazer.png)

## Quick start (from source, Arch/CachyOS)

```sh
sudo pacman -S --needed base-devel webkit2gtk-4.1 libappindicator-gtk3 librsvg openssl curl wget file xdotool rust nodejs pnpm
sudo pacman -S --needed openrazer-daemon openrazer-driver-dkms   # device backend
sudo gpasswd -a $USER openrazer                                  # then log out and back in
cargo install tauri-cli --version '^2' --locked
pnpm -C ui install
cargo tauri dev
```

Full instructions, other distros and troubleshooting: [`docs/install.md`](docs/install.md).

### Mock demo (no hardware, no OpenRazer)

- Desktop app with fake devices: `TUXRAZER_PROVIDER=mock cargo tauri dev`
- UI only, in a browser: `pnpm -C ui dev`, then open `http://localhost:1420/?mock=1` (the in-memory mock is also used automatically outside the Tauri webview).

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
- Linux only. Arch/CachyOS is the primary target; Debian/Ubuntu and Fedora packages come from CI bundles.

## Privacy and security

- No telemetry. No network access unless you turn on product images (off by default): then TuxRazer downloads each device's official image once from Razer's servers, at the address the OpenRazer daemon reports, and keeps it on your computer. See [`docs/architecture.md`](docs/architecture.md#product-images).
- The app never runs as root and never executes privileged commands. Remapping is done by input-remapper's root service; see its [security hardening](docs/remapping.md#security-hardening-recommended). Diagnostics fix commands are text for you to review and run yourself.
- IPC inputs are validated against device capabilities; the webview runs under a strict CSP with minimal Tauri capabilities. Details in [`docs/architecture.md`](docs/architecture.md#security-model).

## License

GPL-3.0-or-later. See [`LICENSE`](LICENSE).

## Credits

TuxRazer talks to the daemon of [OpenRazer](https://github.com/openrazer/openrazer) and would not exist without it. Remapping uses [input-remapper](https://github.com/sezanzeb/input-remapper). Design inspiration, with no code copied (see [NOTICE](NOTICE)):

- [Polychromatic](https://github.com/polychromatic/polychromatic): UX and the troubleshooter checks.
- [RazerGenie](https://github.com/z3ntu/RazerGenie) and libopenrazer: non-Python D-Bus client approach.
- [MacRazer](https://github.com/SorcRR/MacRazer): UX inspiration and the gesture behaviour.
