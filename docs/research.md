# TuxRazer research

TuxRazer is an open-source (GPL-3.0-or-later) Linux desktop app for configuring Razer peripherals through the OpenRazer daemon over D-Bus. It is built with Tauri 2, React/TypeScript and Rust/zbus. It is independent and not affiliated with Razer.

Research date: 2026-12-25. Read-only research; no third-party code was executed.

**Legend.** **[V]** verified from source (file, URL or API field cited). **[U]** unverified: inference, general knowledge or a claim that could not be confirmed. Treat [U] items as open (see section 8).

---

## 1. Summary and decisions

| # | Decision | Basis |
|---|---|---|
| 1 | Stack confirmed: Tauri 2 + zbus 6 talking to `org.razer` on the session bus. | Sections 2.8, 2.9 |
| 2 | MacRazer (SorcRR) is UX inspiration only. No code reuse. | Section 2.1 |
| 3 | Detect capabilities by D-Bus introspection of each device object, as pylib and libopenrazer do. No per-PID tables. | Section 3.4 |
| 4 | Poll battery and DPI. The daemon has no change signals and no D-Bus properties. | Section 3.2 |
| 5 | Target OpenRazer 3.12.x (the release distros ship) and tolerate missing or extra methods, because master and v3.12.5 have diverged. | Sections 2.2, 3.7 |
| 6 | Warn when OpenRGB is running at the same time (the same caution applies to other controllers such as Polychromatic or RazerGenie). | Section 6.3 |
| 7 | The tray is optional. Hyprland has no built-in tray host. | Section 7 |
| 8 | Do not reuse Razer product images or the OpenRazer logo. Take care with the "Razer" mark in the name. | Section 5 |

Support for the target hardware is source-level only (section 4). Of the five target models, only the Huntsman V2 TKL and the Mouse Dock Pro (lighting only) are in OpenRazer v3.12.5. The Cobra HyperSpeed is master-only. The BlackShark V2 Pro and Kiyo X are not supported.

---

## 2. Projects

### 2.1 MacRazer (upstream: SorcRR/MacRazer)

| Item | Finding |
|---|---|
| URL | https://github.com/SorcRR/MacRazer |
| Examined | HEAD `eafaad0c84dc41675b4996470b6b773a534c69eb` (2026-12-25); latest release v0.15.0 (2026-12-24) [V] |
| License | **GPL-2.0-or-later** [V]. Evidence: `LICENSE` is GPLv2 text; every source file has `// SPDX-License-Identifier: GPL-2.0-or-later` (only `BluetoothServiceMemory.swift` has no header); README says "GPL-2.0-or-later ... because its HID protocol is derived from OpenRazer". The GitHub API shows `GPL-2.0` because it only detects the license text. |
| Identity | The original. `fork: false`, earliest MacRazer code repo, most stars (58), most active. Other MacRazer-named repos (keepkeen/MacRazer-Viper-V3-macOS, krsjakb/razer-control-macos, 18 GitHub forks) are forks or detached copies naming it as the original. msmorey/MacRazerKiyo is unrelated. [V] |
| Architecture | Swift 6.1 + SwiftPM, AppKit/SwiftUI, macOS 13+. Userspace HID through IOKit HID Manager (no kext). The protocol is a Swift reimplementation of OpenRazer's driver protocol (`RazerReport.swift` is a port of `struct razer_report`). Button remap is software-only via a macOS CGEvent tap. A Bluetooth LE vendor GATT service (service UUID `52401523-F97C-7F90-0E7F-6C6F4E36DB1C`, Bluetooth vendor ID `0x068E`) was reverse-engineered by a contributor; OpenRazer has no BLE support [U: OpenRazer not audited for BLE]. [V] |
| UX (worth borrowing) | Menu-bar popover with cards: battery (%, charging, learned time-to-empty, usage graph), DPI (slider capped at model max, device stage chips, edit mode), polling rate, lighting (hue/saturation wheel, effects, brightness), buttons and profiles. Controls the model lacks are hidden. Guided "device test" that changes one thing, reads it back and restores it. "Verified on hardware" table in the README. Low-battery notification at 15%. Profiles per device serial. [V] |
| Supported devices | 116 mouse rows (`RazerDevices.swift`) and 27 accessories. About 28 mice hardware-verified. The maintainer's own devices include the Cobra HyperSpeed (0x00DA wired, 0x00DB dongle, 0x00DC BT). [V] |
| Assets and trademarks | Own generated app icon; NOTICE says it does not bundle Razer's logo or marks. The menu-bar icon draws silhouettes of specific Razer models, and a "Razer Green" theme imitates Razer's brand colour. Neither should be copied. Screenshots show Razer product names. [V] |
| Telemetry | Anonymous daily device-model count to a Cloudflare Worker, update checks and crash reporting. TuxRazer must not copy this. [V] |
| Reuse verdict | **UX inspiration only.** Copying GPL-2.0-or-later code into a GPL-3.0-or-later work is legal, but the code is Swift/AppKit/IOKit and TuxRazer uses D-Bus, so it is not useful. The protocol knowledge originates in OpenRazer, which we use directly. If BLE support is ever added outside OpenRazer, the GATT notes are a post-MVP reference. |

### 2.2 OpenRazer

| Item | Finding |
|---|---|
| URL | https://github.com/openrazer/openrazer |
| Examined | master `d2ef6275b0a4b8accc30df10993dd0c2ed7f26dd` (2026-12-08); release **v3.12.5** (2026-11-24), tag commit `f7626d0003e03a43f7ea8b449140c81426dc3eb2` [V] |
| License | **GPL-2.0-or-later** [V]. Driver: `driver/razermouse_driver.c:1`, `razerkbd_driver.c:1`, `razercommon.c:1`. Daemon: `daemon/openrazer_daemon/daemon.py:1`, `daemon/setup.py:2`. pylib: `pylib/openrazer/client/devices/__init__.py:1`. All 70 SPDX tags in driver/, daemon/ and pylib/ are `GPL-2.0-or-later`; some files in `scripts/` and `examples/` have no header. `LICENSES/` holds only GPL-2.0-or-later and CC-BY-SA-4.0. Logos are CC-BY-SA-4.0 (`logo/*.svg.license`, `debian/copyright`). Quirk: `driver/razercommon.h:15` defines `DRIVER_LICENSE "GPL v2"` for `MODULE_LICENSE`; the SPDX headers govern. |
| Architecture | Kernel modules (`razerkbd`, `razermouse`, `razeraccessory`, `razerkraken`) expose sysfs files. A Python daemon (`openrazer-daemon`) reads and writes sysfs and exports D-Bus on the **session bus**. pylib wraps D-Bus. Packaged with a D-Bus activation file and a systemd user unit (section 3.1). [V] |
| Branch divergence | v3.12.5 is on a separate stable line: `compare/v3.12.5...master` is `diverged`, ahead 83, behind 10. Master still reports version `3.12.1` (`daemon.py:8`, `razercommon.h:14`). The two expose different D-Bus APIs and device lists (sections 3.7, 4). [V] |
| Stale metadata | `https://openrazer.github.io/api/latest_version.txt` returns `3.12.1`, older than v3.12.5. Polychromatic's "up to date" check uses it. [V] |
| Reuse verdict | **Use as the backend over D-Bus (IPC, no linking, no copying).** If code were ever copied, GPL-2.0-or-later is usable under GPLv3. |

### 2.3 Polychromatic

| Item | Finding |
|---|---|
| URL | https://github.com/polychromatic/polychromatic |
| Examined | HEAD `2720328887fdb67135dc62a753846ce03b1f6bda` (2026-12-23); release v0.9.8 (2026-08-08) [V] |
| License | **GPL-3.0-or-later** [V]. `LICENSE` is the GPLv3 text; the entry script `polychromatic-controller:3-6` says "either version 3 of the License, or (at your option) any later version". Module files only say "licensed under the GPLv3" (for example `polychromatic/troubleshoot/openrazer.py:1`), which is ambiguous [U]. The GitHub API reports `GPL-3.0`. |
| Architecture | Python/Qt controller app, a separate tray applet (`polychromatic-tray-applet`), a CLI, a helper process. Backend `backends/openrazer.py` uses pylib. [V] |
| Relevant findings | Devices tab (per-device effects and zones, colour pickers, brightness, special controls, DPI stage editor, "Unrecognised device" state with Troubleshoot and Restart OpenRazer buttons). Effects tab with a visual sequence editor and per-device SVG device maps. Preferences incl. OpenRazer daemon config. A 13-check troubleshooter (section 6.1). Unknown-device detection compares present VID 1532 USB PIDs against the daemon's list and ignores non-RGB PIDs `0521, 0511, 9051, 0F2F, 0F30, 48F0, 0E06 (Kiyo X), 0528 (BlackShark V2 Pro), 051F` (`backends/openrazer.py:105-145`). [V] |
| Reuse verdict | **Reference for UX and diagnostics logic.** Code copy is licence-compatible (keep the copyright notice and GPL notice), but re-implement the troubleshooter checks natively in Rust. Do not reuse its SVG device maps without checking their provenance [U]. |

### 2.4 RazerGenie and libopenrazer

| Item | Finding |
|---|---|
| URLs | https://github.com/z3ntu/RazerGenie, https://github.com/z3ntu/libopenrazer |
| Examined | RazerGenie `193fd6d101731bb84135910935539d394639bf89` (2026-06-01), release v1.3.0 (2025-04-29). libopenrazer `2d919637354e1f07e41cef0c88e565e266e05b03` (2026-06-01), no releases. [V] |
| License | **GPL-3.0-or-later** [V]. RazerGenie: `LICENSE.md` is GPLv3, 37 C++ files with `SPDX-License-Identifier: GPL-3.0-or-later`, `REUSE.toml` agrees. libopenrazer: 25 `src/`+`include/` files with the same tag. Both ship BSD-3-Clause and CC0-1.0 texts for auxiliary files. |
| Architecture | C++/Qt. RazerGenie consumes libopenrazer as a meson subproject. libopenrazer uses `QDBusConnection::sessionBus()` (an alternative `razer_test` backend uses the system bus). [V] |
| Relevant findings | Daemon liveness: calls `razer.daemon.version` and checks the reply. Device list: `razer.devices.getDevices` → `/org/razer/device/<serial>`. Capabilities: introspects once per device, flattens to `"iface"` and `"iface;method"` strings. LEDs and zones detected per interface, then each probes `set<Zone><Effect>`. Hotplug: `device_added` and `device_removed` both connect to one slot that refreshes the list. Daemon lifecycle: `QDBusServiceWatcher("org.razer")`, plus `systemctl --user status/enable openrazer-daemon.service`. Errors surface as `DBusException`. Stale API: `Device::getDeviceImageUrl()` still calls `getRazerUrls`, removed on OpenRazer master; use `getDeviceImage` instead. [V] |
| Patterns to copy | (1) Introspect once per device, cache, rebuild on `device_added`/`device_removed`. (2) Watch `NameOwnerChanged` for `org.razer` and rebuild when the daemon returns. (3) Map zones from interface presence and effects from `set<Zone><Effect>` presence. |
| Reuse verdict | **Reference only.** Compatible licence, but different language and toolkit. |

### 2.5 razer-macos / librazermacos (1kc)

| Item | Finding |
|---|---|
| URLs | https://github.com/1kc/razer-macos, https://github.com/1kc/librazermacos |
| Examined | razer-macos HEAD `27f8a770611c4d68d0387a980e55b79711a343f3` (2022-09-22); librazermacos HEAD `556f186b43e88a764571103688c7a9894f6ea471` (2026-04-08). Submodule pin in razer-macos: `325c96a6…`. [V] |
| License | razer-macos: **GPL-2.0-only** (`package.json` `"license": "GPL-2.0-only"`; `LICENSE` is GPLv2; no per-file headers). librazermacos: GPLv2 text, no headers, API `GPL-2.0`; treat as GPL-2.0-only [U: legal nuance, get review before relying on GPLv2 §9]. |
| Architecture | Electron 11 + React 16 app; Node N-API addon built from `librazermacos/src/lib/*.c`, linked against IOKit. librazermacos is a C port of the OpenRazer kernel driver files, using raw USB control transfers. [V] |
| Relevant findings | Device list is 147 declarative JSON files (`src/devices/*.json`: name, productId, mainType, image, features/featuresMissing/featuresConfig), a clean model for a capability overlay. **All 147 `image` fields hotlink Razer-owned images.** Raw report format is in section 6.4. [V] |
| Reuse verdict | **Do not copy code** (GPL-2.0-only is incompatible with GPLv3). **Do not use the images.** Get any protocol logic from OpenRazer upstream. The JSON schema idea is reusable as an idea only. |

### 2.6 OpenRGB

| Item | Finding |
|---|---|
| URL | https://gitlab.com/CalcProgrammer1/OpenRGB |
| Examined | Release `release_1.1` (2026-10-16); master `68d357ca6d6ba8c088170236ca9dfc53f3c5a045` (2026-12-25) [V] |
| License | **GPL-2.0-or-later** [V]. GitLab license field `gpl-2.0+`; `SPDX-License-Identifier: GPL-2.0-or-later` in `Controllers/RazerController/RazerController/RazerController.cpp` and `RazerDeviceGuard.cpp`. |
| Architecture | Talks to Razer devices **directly through hidapi** (`hid_send_feature_report`/`hid_get_feature_report`) with its own `razer_report` struct, CRC and per-device transaction ids. It does not use OpenRazer or D-Bus. `RazerDeviceGuard.cpp` uses a Windows-only named mutex; on Linux the acquire/release calls do nothing. [V] |
| Stale doc | The wiki FAQ still says OpenRGB uses the OpenRazer kernel drivers; current code uses hidapi. Whether hidraw access needs the openrazer module for some devices was not checked [U]. [V for the staleness] |
| SDK server | Binary TCP on port 6742, 16-byte header (`"ORGB"`, device id, packet id, size), protocol versions 0-6 (v6 marked "unreleased" in the doc). Packet ids include 0 `REQUEST_CONTROLLER_COUNT`, 1 `REQUEST_CONTROLLER_DATA`, 40 `REQUEST_PROTOCOL_VERSION`, 50 `SET_CLIENT_NAME`, 100 `DEVICE_LIST_UPDATED`, 140 `REQUEST_RESCAN_DEVICES`, 1050 `UPDATELEDS`, 1100 `SETCUSTOMMODE`. No authentication is documented [U]. [V] |
| Reuse verdict | **Do not copy code.** A Rust client for the SDK protocol could be an optional, user-enabled, lighting-only backend after the MVP (no DPI, battery, polling or remap). The main concern now is the concurrency conflict (section 6.3). |

### 2.7 sezanzeb/input-remapper

| Item | Finding |
|---|---|
| URL | https://github.com/sezanzeb/input-remapper |
| Examined | HEAD `19525f917dfcf34918b76cc9a7a026f40a133125` (2026-12-19) [V] |
| License | **GPL-3.0** [V]: `LICENSE` is the GPLv3 text; API `GPL-3.0`. Whether per-file headers say "or later" was not confirmed [U]. |
| Architecture | Root daemon `input-remapper-service` on the **system bus** (`inputremapper.Control`, via dasbus; methods incl. `start_injecting`, `stop_injecting`, `get_state`, `stop_all`, `autoload`, `get_groups`). Injection: python-evdev `device.grab()` (EVIOCGRAB) on `/dev/input/event*`, re-emission through `evdev.UInput`, forwarding of unmapped events. The GTK GUI is unprivileged. Input recording uses a separate reader service started via pkexec/polkit, or directly if the user can read all event nodes. udev rules autoload on hotplug. The D-Bus policy lets any local user call the root daemon, including `set_config_dir`. [V] |
| Lessons for post-MVP remap and macros | 1. Wayland offers no portable global input capture or synthesis; the compositor-agnostic way is a privileged evdev-grab + uinput daemon, never inside the Tauri GUI. 2. Keep the GUI unprivileged; separate daemon with a narrow API, authorised via polkit. 3. Prefer onboard (firmware) remapping through OpenRazer where available. 4. Per-application profiles are compositor-specific [U: inference]. 5. Macro symbols depend on the XKB layout; `KEY_*` codes do not [V]. 6. Handle hotplug and tag virtual devices (`phys`) to avoid feedback loops [V]. 7. If input-remapper is installed, defer to it rather than grabbing the same nodes; only one EVIOCGRAB wins [U: design recommendation]. |
| Reuse verdict | **Reference for architecture only.** Calling its D-Bus API needs no copying. |

### 2.8 Tauri

| Item | Finding |
|---|---|
| URL | https://github.com/tauri-apps/tauri |
| Examined | crate `tauri` **2.13.1** (2026-12-12), `tauri-build` 2.8.1, MSRV `rust_version 1.92`. `tauri-v3.0.0-alpha.7` exists but is pre-release. [V] |
| License | **Apache-2.0 OR MIT** [V] (crates.io). |
| Linux dependencies [V] | Debian/Ubuntu: `libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`. Arch: `webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg xdotool`. Fedora: `webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel libxdo-devel` plus the `c-development` group. webkit2gtk-4.1 implies Ubuntu 22.04+/Debian 12+ [U]. |
| Tray on Linux [V] | Feature `tray-icon` uses libappindicator by default; `libappindicator-sys` dlopens `libayatana-appindicator3.so.1`, then `libappindicator3.so.1`, so it is a runtime rather than link-time dependency. Optional feature `linux-ksni` switches to the pure-Rust `ksni` StatusNotifierItem implementation; `ksni 0.3.9` depends on **zbus ^5**, so zbus 6 and 5 would both be in the tree. Limits: tray click events are not emitted on Linux by default (with `linux-ksni`, left/middle button-up emit `Click`); right click always opens the menu; `set_tooltip` is unsupported without `linux-ksni`; the icon may not show unless a menu is set; a menu cannot be removed once set; the title shows only alongside an icon. |
| Verdict | **Confirmed.** Linked dependency, licence-compatible. |

### 2.9 zbus

| Item | Finding |
|---|---|
| URL | https://github.com/z-galaxy/zbus (formerly dbus2/zbus, which redirects) |
| Examined | HEAD `917c0c278151353a34b65094baae42c19a85b325`; release **6.8.0** (2026-12-19), MSRV 1.89; 6.0.0 was 2026-10-16 [V] |
| License | **MIT** [V] (crates.io `license`, workspace `Cargo.toml:28`, `LICENSE-MIT`). |
| Breaking changes in 6 [V] | The blocking API is gone (`zbus::blocking`, the `blocking-api` feature); use async or `zbus::block_on`. `zvariant` and `zbus_names` merged into `zbus`; `Value` became `Variant`; codecs moved to `zbus::wire`. Default features: `default-rt`, `proxy`, `service`, `object-manager`, `tracing`. For Tauri/tokio the suggested config is `default-features = false, features = ["tokio", "proxy"]` [U: not compiled]. |
| OpenRazer fit [V] | `#[zbus::proxy(interface, default_service, default_path)]` generates proxies. The default method naming is PascalCase, but OpenRazer uses camelCase (`getDPI`, `setPollRate`, `maxDPI`) and snake_case signals (`device_added`), so **every method and signal needs `#[zbus(name = "...")]`**. Signals come from `#[zbus(signal)]` → `receive_<name>()` streams. Daemon presence via `Proxy::receive_owner_changed()` or `fdo::DBusProxy::receive_name_owner_changed()`. Introspection via `Proxy::introspect() -> String`. OpenRazer exposes no D-Bus properties, so build proxies with `CacheProperties::No` to avoid a useless `GetAll`. |
| Verdict | **Confirmed.** Linked dependency, licence-compatible. |

---

## 3. OpenRazer D-Bus API reference

All items [V] from OpenRazer source unless marked. Master `d2ef627` unless a version is named.

### 3.1 Bus, names and activation

| Item | Value | Evidence |
|---|---|---|
| Bus | **Session bus** | `daemon/openrazer_daemon/dbus_services/service.py:52` |
| Well-known name | `org.razer` | `service.py` `BUS_NAME` |
| Root object | `/org/razer` | `daemon.py:105` |
| Device object | `/org/razer/device/<serial>` | `hardware/device_base.py:31,138` |
| D-Bus activation | `org.razer.service` (`Exec=<prefix>/bin/openrazer-daemon`, `SystemdService=openrazer-daemon.service`) in `share/dbus-1/services/` | `daemon/resources/org.razer.service.in` |
| systemd user unit | `openrazer-daemon.service`: `Type=dbus`, `BusName=org.razer`, `WantedBy=default.target` | `daemon/resources/openrazer-daemon.systemd.service.in` |
| PID file | `$XDG_RUNTIME_DIR/openrazer-daemon.pid` | `daemon/run_openrazer_daemon.py:23,60` |

- The serial is read from sysfs `device_serial` (5 retries). If it does not match `[\dA-Z]+`, the daemon generates `UNKNOWN_{VID:04X}{PID:04X}_{idx:04d}`, with spaces turned into `_`. Generated serials depend on enumeration order.
- Because the name is activatable, a call to `org.razer` auto-starts the daemon if installed. [U: exact behaviour depends on the dbus-broker or dbus-daemon configuration.]

### 3.2 Root object `/org/razer`

| Interface | Member | Kind | In | Out | Notes |
|---|---|---|---|---|---|
| `razer.devices` | `getDevices` | method | - | `as` | Device serials |
| `razer.devices` | `supportedDevices` | method | - | `s` | JSON `{ClassName: [VID, PID], ...}` |
| `razer.devices` | `enableTurnOffOnScreensaver` | method | `b` | - | |
| `razer.devices` | `getOffOnScreensaver` | method | - | `b` | |
| `razer.devices` | `syncEffects` | method | `b` | - | Effect sync across devices |
| `razer.devices` | `getSyncEffects` | method | - | `b` | |
| `razer.daemon` | `version` | method | - | `s` | Daemon `__version__` |
| `razer.daemon` | `stop` | method | - | - | Stops the daemon |
| `razer.devices` | `device_added` | signal | - | - | No arguments; emitted after udev add |
| `razer.devices` | `device_removed` | signal | - | - | No arguments; emitted after udev remove |

- **There are no per-device signals, no `PropertiesChanged` and no D-Bus properties.** Everything is a method. Battery and DPI changes are not pushed, so clients must poll.
- Hotplug: on a udev `add` the daemon collects events for 2 s, then adds each device (0.2 s sleep each). A device without a readable serial is skipped with a warning. On `remove` it closes the device, calls `remove_from_connection()`, persists state and emits `device_removed`.
- Daemon restart: watch `org.freedesktop.DBus.NameOwnerChanged` for `org.razer`.

### 3.3 Base methods on every device object

| Interface | Method | In | Out | Notes |
|---|---|---|---|---|
| `razer.device.misc` | `getSerial` | - | `s` | |
| `razer.device.misc` | `suspendDevice` / `resumeDevice` | - | - | |
| `razer.device.misc` | `getDeviceMode` | - | `s` | e.g. `"0:0"`, `"3:0"` |
| `razer.device.misc` | `setDeviceMode` | `yy` | - | |
| `razer.device.misc` | `getDeviceImage` | - | `s` | URL or `""`; present in v3.12.5 and master. Do not display Razer-hosted images (section 5). |
| `razer.device.misc` | `getVidPid` | - | `ai` | `[VID, PID]` |
| `razer.device.misc` | `getDriverVersion` | - | `s` | |
| `razer.device.misc` | `getFirmware` | - | `s` | |
| `razer.device.misc` | `getMatrixDimensions` | - | `ai` | |
| `razer.device.misc` | `hasMatrix` | - | `b` | |
| `razer.device.misc` | `getDeviceName` | - | `s` | |
| `razer.device.lighting.chroma` | `restoreLastEffect` | - | - | |

`getDeviceType -> s` returns one of `keyboard`, `mouse`, `mousemat`, `core`, `keypad`, `headset`, `accessory`.

### 3.4 Capability model and detection (introspection)

- **How methods attach.** Each hardware class declares `METHODS = [...]`, a list of Python function names from `dbus_services/dbus_methods/*.py`. Each function carries `@endpoint(interface, dbus_name, in_sig, out_sig, byte_arrays)`. `load_methods()` registers only the listed functions. Zone getters (`getLogoEffect`, `getEffect`, and so on) are added only when the zone exists. `RazerDeviceBrightnessSuspend` subclasses automatically get `getBrightness`/`setBrightness`. **The device object's introspection XML therefore lists exactly the methods that device supports.** There is no capability bitmask, version map or property.
- **How pylib detects capabilities** (`pylib/openrazer/client/devices/__init__.py`): `_get_available_features()` calls `org.freedesktop.DBus.Introspectable.Introspect` on the device path and builds `{interface: [methods]}`; `_has_feature(iface, method|tuple|None)` checks interface or method presence. Examples: `dpi` = `razer.device.dpi` has `getDPI`+`setDPI`; `dpi_stages`; `available_dpi` = `availableDPI`; `poll_rate` = `getPollRate`+`setPollRate`; `supported_poll_rates`; `battery` = `razer.device.power.getBattery`; `idle_time`; `low_battery_threshold`; `brightness` = interface `razer.device.lighting.brightness` exists; `lighting` = `razer.device.lighting.chroma` exists. The one exception is `lighting_led_matrix`, which calls `hasMatrix()`.
- **libopenrazer** does the same with a flattened `"iface;method"` string set (section 2.4).
- **Recommendation for TuxRazer.** Call `Proxy::introspect()` per device path, parse the XML (the `zbus_xml` crate or any XML parser), and derive capabilities by interface and method presence. Never hard-code per-PID capability tables. Cache per device and rebuild on `device_added`/`device_removed` and on daemon restart.
- Dbus-python quirk: the method table is per Python class, not per instance, so two devices of the same model share one table. This is harmless.

### 3.5 Per-device interfaces and methods (signatures)

Types: `y` u8, `q` u16, `i` i32, `d` f64, `b` bool, `s` string, `ay` bytes, `ai` i32[], `aq` u16[], `(ya(qq))` struct(u8, array of (u16,u16)). "-" is no argument or no return. A method exists on a device only if its METHODS key is in that class. Colours are always `y` bytes (r,g,b); speed is `y`; wave direction is `i`.

**`razer.device.dpi`**

| Method | In | Out | Notes |
|---|---|---|---|
| `getDPI` | - | `ai` | `[x, y]`; returns cached value if the device is gone |
| `setDPI` | `qq` | - | Error if above max or not in `availableDPI` |
| `maxDPI` | - | `i` | Named `maxDPI`, not `getMaxDPI` |
| `availableDPI` | - | `ai` | `[]` if the class has none |
| `getDPIStages` | - | `(ya(qq))` | (active stage, [(x,y),...]) |
| `setDPIStages` | `ya(qq)` | - | |

**`razer.device.power`**

| Method | In | Out | Notes |
|---|---|---|---|
| `getBattery` | - | `d` | 0-100 percent; `-1.0` if the raw value is negative |
| `isCharging` | - | `b` | |
| `getIdleTime` / `setIdleTime` | - / `q` | `q` / - | Seconds |
| `getLowBatteryThreshold` / `setLowBatteryThreshold` | - / `y` | `y` / - | Percent |

**`razer.device.misc`** (beyond the base methods)

| Method | In | Out | Notes |
|---|---|---|---|
| `getPollRate` | - | `i` | Cached, not a hardware read |
| `setPollRate` | `q` | - | Error if not in the allowed list |
| `getSupportedPollRates` | - | `aq` | Default `[125, 500, 1000]` if the class sets a poll rate without `POLL_RATES` |
| `getKeyboardLayout` | - | `s` | |
| `triggerReactive` | - | - | |
| `setHyperPollingPair` / `setHyperPollingUnpair` | `s` | - | |
| `getHyperPollingLED` / `setHyperPollingLED` | - / `y` | `y` / - | Master only |
| `getHyperPollingMultiLEDModes` / `setHyperPollingMultiLEDModes` | - / `yyy` | `ay` / - | Master only |

**`razer.device.lighting.brightness`**: `getBrightness() -> d`, `setBrightness(d)`. Range 0-100; `getBrightness` returns the cached value.

**`razer.device.lighting.chroma`**

| Method | In | | Method | In |
|---|---|---|---|---|
| `setStatic` | `yyy` | | `setBlinking` | `yyy` |
| `setSpectrum` | - | | `setNone` | - |
| `setWave` | `i` | | `setWheel` | `i` |
| `setReactive` | `yyyy` | | `setCustom` | - |
| `setBreathRandom` | - | | `setKeyRow` | `ay` |
| `setBreathSingle` | `yyy` | | `setStarlightRandom` | `y` |
| `setBreathDual` | `yyyyyy` | | `setStarlightSingle` | `yyyy` |
| `setBreathTriple` | `yyyyyyyyy` | | `setStarlightDual` | `yyyyyyy` |

Plus the getters `getEffect() -> s`, `getEffectColors() -> ay`, `getEffectSpeed() -> i`, `getWaveDir() -> i`, and `restoreLastEffect`.

**`razer.device.lighting.custom`**: `setRipple(yyyd)`, `setRippleRandomColour(d)`.

**Zone interfaces.** Each zone interface follows one pattern, listed by effect (all return `-` except getters). Which effects exist varies by zone and device.

| Interface | Zone prefix | Getters | Setters (In) |
|---|---|---|---|
| `razer.device.lighting.logo` | `Logo` | `getLogoBrightness() -> d`, `getLogoActive() -> b`, plus effect getters (`getLogoEffect -> s`, `getLogoEffectColors -> ay`, `getLogoEffectSpeed -> i`, `getLogoWaveDir -> i`) | `setLogoActive(b)`, `setLogoBrightness(d)`, `setLogoStatic(yyy)`, `setLogoSpectrum()`, `setLogoNone()`, `setLogoOn()`, `setLogoWave(i)`, `setLogoReactive(yyyy)`, `setLogoBlinking(yyy)`, `setLogoBreathMono()`, `setLogoBreathRandom()`, `setLogoBreathSingle(yyy)`, `setLogoBreathDual(yyyyyy)` |
| `razer.device.lighting.scroll` | `Scroll` | `getScrollBrightness() -> d` + effect getters | `setScrollBrightness(d)`, `setScrollStatic(yyy)`, `setScrollSpectrum()`, `setScrollNone()`, `setScrollOn()`, `setScrollWave(i)`, `setScrollReactive(yyyy)`, `setScrollBlinking(yyy)`, `setScrollBreathMono()`, `setScrollBreathRandom()`, `setScrollBreathSingle(yyy)`, `setScrollBreathDual(yyyyyy)` |
| `razer.device.lighting.backlight` | `Backlight` | `getBacklightBrightness() -> d` + effect getters | `setBacklightBrightness(d)`, `setBacklightStatic(yyy)`, `setBacklightSpectrum()`, `setBacklightNone()`, `setBacklightOn()`, `setBacklightWave(i)`, `setBacklightReactive(yyyy)`, `setBacklightBreathRandom()`, `setBacklightBreathSingle(yyy)`, `setBacklightBreathDual(yyyyyy)` |
| `razer.device.lighting.left` / `.right` | `Left` / `Right` | `getLeftBrightness() -> d` / `getRightBrightness() -> d` + effect getters | `set<Z>Brightness(d)`, `set<Z>Static(yyy)`, `set<Z>Spectrum()`, `set<Z>None()`, `set<Z>Wave(i)`, `set<Z>Reactive(yyyy)`, `set<Z>BreathRandom()`, `set<Z>BreathSingle(yyy)`, `set<Z>BreathDual(yyyyyy)` |
| `razer.device.lighting.charging` / `.fast_charging` / `.fully_charged` | `Charging` / `FastCharging` / `FullyCharged` | `get<Z>Brightness() -> d` + effect getters | `set<Z>Brightness(d)`, `set<Z>Static(yyy)`, `set<Z>Spectrum()`, `set<Z>None()`, `set<Z>Wave(i)`, `set<Z>BreathRandom()`, `set<Z>BreathSingle(yyy)`, `set<Z>BreathDual(yyyyyy)` |

**Other interfaces**

| Interface | Methods |
|---|---|
| `razer.device.led.gamemode` | `getGameMode() -> b`, `setGameMode(b)` |
| `razer.device.led.macromode` | `getMacroMode() -> b`, `setMacroMode(b)`, `getMacroEffect() -> i`, `setMacroEffect(y)` |
| `razer.device.misc.keyswitchoptimization` | `getKeyswitchOptimization() -> b`, `setKeyswitchOptimization(b)` |
| `razer.device.scroll` | `getScrollMode() -> y`, `setScrollMode(y)`, `getScrollAcceleration() -> b`, `setScrollAcceleration(b)`, `getScrollSmartReel() -> b`, `setScrollSmartReel(b)` |
| `razer.device.lighting.power` | `setChargeColour(yyy)`, `setChargeEffect(y)` |
| `razer.device.lighting.bw2013` | `setPulsate()`, `setStatic()` |
| `razer.device.lighting.profile_led` | `get{Red,Green,Blue}LED() -> b`, `set{Red,Green,Blue}LED(b)` |
| `razer.device.lighting.channel` (ARGB) | `getNumChannels() -> q`, `getChannelSize(q) -> i`, `setChannelSize(qi)`, `getChannelBrightness(q) -> d`, `setChannelBrightness(qd)` |
| `razer.device.lighting.kraken` | `setCustom(ai)` |
| `razer.device.misc.mug` | `isMugPresent() -> b` |

### 3.6 Semantics and quirks

- `setDPI(qq)` raises `RuntimeError` above `DPI_MAX`; for devices with `availableDPI` the value must be in the list and Y must be 0. The 100 DPI floor is a front-end convention; the daemon checks only the upper bound [U].
- `getPollRate` returns a cached value; `setPollRate` takes `q`, `getPollRate` returns `i`.
- `getBattery` maps the 0-255 `charge_level` to 0-100.
- `getBrightness` returns a cached value; `setBrightness(d)` is clamped to 0-100 and scaled to 0-255.
- Ripple takes `(yyyd)` where `d` is the refresh rate.

### 3.7 Error model

- Methods are plain Python that open sysfs files. Any exception becomes a D-Bus error through dbus-python. The error name is `org.freedesktop.DBus.Python.<ExceptionClass>` and **the message body is the full Python traceback**. Do not show it to users unmodified.
- Observed error names:

| Error name | Cause | Example |
|---|---|---|
| `org.freedesktop.DBus.Python.PermissionError` | sysfs not group-writable (`plugdev` or `openrazer`) | `[Errno 13] Permission denied: '/sys/.../device_idle_time'` (Polychromatic issue 451) |
| `org.freedesktop.DBus.Python.TimeoutError` | Wireless mouse asleep or off behind a present dongle | `[Errno 110] Connection timed out` (OpenRazer issues 2910, 2914) |
| `org.freedesktop.DBus.Python.RuntimeError` | Validation failure (DPI or poll rate out of range) | |
| `org.freedesktop.DBus.Error.ServiceUnknown` | Daemon not running and not activatable | pylib wraps this as `DaemonNotFound` |

- Device fully unplugged: the object is removed and `device_removed` fires. A later call to the old path likely returns `UnknownMethod`/`UnknownObject` [U: exact name not verified].
- Wireless receivers: the dongle PID stays enumerated while the mouse is off, so the object remains but calls time out. **Treat `TimeoutError` as "device asleep", not "gone".**
- `getDPI` on a gone device returns the cached value instead of an error.

### 3.8 Differences between v3.12.5 and master

| Area | v3.12.5 | master |
|---|---|---|
| Versions | `DRIVER_VERSION "3.12.5"` | still `3.12.1` strings; 83 commits ahead, 10 behind |
| `razer.device.macro` interface (`getModeModifier`, `setModeModifier(b)`, `getMacros -> s`, `deleteMacro(s)`, `addMacro(ss)`) | Present | **Removed** |
| `razer.device.misc.hasDedicatedMacroKeys() -> b` | Present | **Removed** |
| `razer.device.misc.getRazerUrls() -> s` (deprecated) | Present | **Removed** (use `getDeviceImage`) |
| `getHyperPollingLED`, `getHyperPollingMultiLEDModes`, `setHyperPollingMultiLEDModes(yyy)` | Absent | Present |
| Huntsman V2 TKL `METHODS` | Also lists `get_macros`, `delete_macro`, `add_macro` | Those removed |
| Cobra HyperSpeed 00DA/00DB | Absent | Present |

Consequence: the client must introspect and tolerate missing and extra methods.

---

## 4. Support status for the target hardware

**This table is source-level support only. No physical validation has been done yet.** "Supported" means the driver id table, daemon class and udev rule exist; it does not mean the feature has been tested on real hardware by this project.

| Device | VID:PID | v3.12.5 | master (`d2ef627`) | Source file(s) |
|---|---|---|---|---|
| Huntsman V2 Tenkeyless | 1532:026B | Supported | Supported | `driver/razerkbd_driver.h:84`, `razerkbd_driver.c:6811`; `daemon/openrazer_daemon/hardware/keyboards.py:543` (v3.12.5: line 534) `RazerHuntsmanV2Tenkeyless`; `install_files/udev/99-razer.rules`; listed in `https://openrazer.github.io/api/devices.json` |
| Mouse Dock Pro | 1532:00A4 | Supported, **lighting only** | Supported, lighting only | `driver/razeraccessory_driver.h:11`, `razeraccessory_driver.c:3158`; `hardware/accessory.py:97` `RazerMouseDockPro`; udev accessories line; PR #2471 (merged 2026-02-20); not in v3.11.0, in v3.12.0 |
| BlackShark V2 Pro (2020, USB dongle) | 1532:0528 | **Not supported** | **Not supported** | No match for `0528` or `blackshark` in driver/, daemon/ or pylib/. Open issue #1280 (2020-10-07). Polychromatic ignores it as non-RGB (`backends/openrazer.py:137`). Related open PRs cover other models: #2862 (V2 Pro 2.4, PID 0555), #2974 (V2 HyperSpeed 0565/056E); none covers 0528 |
| Kiyo X (webcam) | 1532:0E06 | **Not supported (by design)** | **Not supported (by design)** | Issue #2268 closed as completed with no code; the maintainer said V4L2 tools cover the webcam settings and there is no RGB. Polychromatic ignores it (`backends/openrazer.py:136`). Controls go through V4L2 (`v4l2-ctl`) |
| Cobra HyperSpeed, wired | 1532:00DA | **Not supported** | Supported | `driver/razermouse_driver.h:123`, `razermouse_driver.c:9025`; `hardware/mouse.py:1597` `RazerCobraHyperSpeed`. Added by PR #2583 (merged 2026-10-03, merge commit `9bbf13a682afec7204652bfa51f453c193eb446a`). v3.12.5's `mouse.py` and `razermouse_driver.h` contain no `0x00DA` or `0x00DB` |
| Cobra HyperSpeed, wireless dongle | 1532:00DB | **Not supported** | Supported | `driver/razermouse_driver.h:124`, `razermouse_driver.c:9024`; `hardware/mouse.py:1624` `RazerCobraHyperSpeedWireless(RazerCobraHyperSpeed)`, `USB_PID = 0x00DB` |

### 4.1 Effective D-Bus surface per supported device

Base methods (section 3.3) apply to all.

**Huntsman V2 TKL (026B)** [V] (`keyboards.py:543-559`): matrix 6x18, poll rates `[125, 250, 500, 1000, 2000, 4000, 8000]`.
- `razer.device.lighting.chroma`: `setWave(i)`, `setStatic(yyy)`, `setSpectrum()`, `setReactive(yyyy)`, `setNone()`, `setBreathRandom()`, `setBreathSingle(yyy)`, `setBreathDual(yyyyyy)`, `setCustom()`, `setKeyRow(ay)`, `setStarlightRandom(y)`, `setStarlightSingle(yyyy)`, `setStarlightDual(yyyyyyy)`, plus getters.
- `razer.device.lighting.custom`: `setRipple(yyyd)`, `setRippleRandomColour(d)`.
- `razer.device.lighting.brightness`, `razer.device.led.gamemode`, `razer.device.led.macromode`, `razer.device.misc.keyswitchoptimization`.
- `razer.device.misc`: `getPollRate`, `setPollRate(q)`, `getSupportedPollRates`, `getKeyboardLayout`.
- No DPI and no power interface. On v3.12.5 the `razer.device.macro` interface is also present.

**Mouse Dock Pro (00A4)** [V] (`accessory.py:97-107`, identical in v3.12.5): matrix 1x8.
- `razer.device.lighting.chroma`: `setWave(i)`, `setStatic(yyy)`, `setSpectrum()`, `setNone()`, `setBreathRandom()`, `setBreathSingle(yyy)`, `setBreathDual(yyyyyy)`, `setCustom()`, `setKeyRow(ay)`, plus getters.
- `razer.device.lighting.brightness`.
- No battery, DPI or pairing.

**Cobra HyperSpeed (00DA/00DB, master only)** [V] (`mouse.py:1597-1630`): `DPI_MAX = 26000`, `POLL_RATES = [125, 500, 1000]`. Source comments describe "All LEDs (partial support)" and "Logo (partial support)".
- `razer.device.dpi`: `getDPI`, `setDPI(qq)`, `getDPIStages`, `setDPIStages`, `maxDPI`.
- `razer.device.misc`: `getPollRate`, `setPollRate(q)`, `getSupportedPollRates`.
- `razer.device.lighting.brightness`; `razer.device.lighting.chroma`: `setStatic(yyy)`, `setWave(i)`, `setSpectrum()`, `setNone()`; `razer.device.lighting.logo`: `getLogoBrightness`, `setLogoBrightness(d)`, `setLogoWave(i)`, `setLogoStatic(yyy)`, `setLogoSpectrum()`, `setLogoNone()`.
- `razer.device.power`: `getBattery`, `isCharging`, `getIdleTime`, `setIdleTime(q)`, `getLowBatteryThreshold`, `setLowBatteryThreshold(y)`.
- Caveat from PR #2583: in wireless mode with the stock dongle, low-battery-threshold commands time out (`razermouse: Command timed out ... command_class: 07`). Expect `TimeoutError`.

### 4.2 Cobra HyperSpeed through the Mouse Dock Pro: not supported [V]

- On master and v3.12.5 the dock exposes only lighting methods, with no mouse passthrough or pairing.
- Open PR #2817 ("Mouse Dock Pro: pairing, mouse passthrough, and nearby-mice discovery", updated 2026-12-18) adds `Razer*Docked` classes for several mice, including the Cobra Pro, but **no Cobra HyperSpeed docked class**. It adds `scanForNearbyMice()`, `getNearbyMice() -> as`, `pairAnyNearbyMouse() -> s`, `setMouseDockProPair(s)` and `setMouseDockProUnpair(s)`.
- Open PR #3028 would add `setHyperPollingPair/Unpair(s)` to the dock. Open PR #2937 adds 8K polling for docked mice. Open dock issues: #2936, #2982, #2724, #2745, #2755.
- [U] Whether Razer's own firmware allows the Cobra HyperSpeed to pair with the Mouse Dock Pro was not verified.

---

## 5. Licence compatibility and attribution

### 5.1 Compatibility with GPL-3.0-or-later

| Project / component | Effective SPDX | Evidence | Copy code into TuxRazer? | Notes |
|---|---|---|---|---|
| OpenRazer driver, daemon, pylib | GPL-2.0-or-later | SPDX headers (section 2.2) | Yes | We use it over D-Bus (IPC); no copying needed. Not every file was checked for GPL-2.0-only [U]. |
| SorcRR/MacRazer | GPL-2.0-or-later | `LICENSE`, per-file SPDX, README | Yes | Not planned (UX inspiration only). One file lacks a header [U on "or later"]. |
| OpenRGB | GPL-2.0-or-later | GitLab `gpl-2.0+`, SPDX headers | Yes | Speaking its SDK protocol over TCP needs no licence. |
| Polychromatic | GPL-3.0-or-later | Entry-script header; modules say "GPLv3" | Yes | Keep copyright and GPL notices. |
| RazerGenie / libopenrazer | GPL-3.0-or-later | SPDX in every source file | Yes | Reference only. |
| input-remapper | GPL-3.0 (or-later unconfirmed) | `LICENSE` GPLv3 | Yes, but check headers first | If only GPL-3.0-only, copied parts constrain us to v3-only [U]. |
| 1kc/razer-macos | **GPL-2.0-only** | `package.json`, `LICENSE` | **No** | Incompatible with GPLv3. Reference only. |
| 1kc/librazermacos | GPL-2.0 (treat as only) | `LICENSE`, API | **No** | [U] legal nuance; get review. |
| Tauri 2 | Apache-2.0 OR MIT | crates.io | Linked dependency, yes | Apache-2.0 and MIT are GPLv3-compatible. |
| zbus 6 | MIT | crates.io, `LICENSE-MIT` | Linked dependency, yes | |
| hid-razer (kernel) | GPL-2.0+ | `drivers/hid/hid-razer.c` header | n/a | Not used. |
| OpenRazer logos | CC-BY-SA-4.0 | `logo/*.svg.license` | n/a | Do not reuse. |

### 5.2 Attribution rules

- If any third-party code is ever copied: keep SPDX headers and copyright notices, mark modifications, and credit the project in a `NOTICE` file. Distribute the combined work under GPL-3.0-or-later.
- Credit OpenRazer (backend), and any project whose design or code informed TuxRazer (MacRazer by SorcRR and contributors; Polychromatic by Luke Horwell and contributors; RazerGenie by Luca Weiss; OpenRGB by Adam Honse and contributors).
- Include an "unofficial, not affiliated with Razer" notice and use nominative device names only ("for Razer devices").
- **Do not bundle, copy or hotlink Razer product images.** OpenRazer's `DEVICE_IMAGE` values point at `assets.razerzone.com`, and razer-macos hotlinks 147 Razer images. These are Razer's copyright and are not covered by the GPL. Use generic device-class icons instead.
- **Do not reuse the OpenRazer logo** (CC-BY-SA-4.0, and it identifies another project).
- Do not use a Razer-green brand theme, the snake logo, or silhouettes of specific Razer models.
- Do not copy MacRazer's telemetry.

> **Note (2026-12-26):** the project owner explicitly asked for a `#44D62C` accent, so the UI uses it despite the advice above against a Razer-green theme. The rest of this list still applies: no Razer logos or snake logo, and no bundled product images.

---

## 6. Diagnostics inputs

### 6.1 Polychromatic troubleshooter checks [V]

Source: `polychromatic/troubleshoot/openrazer.py`, function `troubleshoot()` (lines 484-525). Checks run in table order. Each returns `{test_name, suggestions[], passed: True|False|None}` where `None` means "could not check". The Secure Boot check runs only if `/sys/firmware/efi` exists. Linux only.

| # | Check | How it tests | Fix hint (gist) |
|---|---|---|---|
| 1 | Daemon installed | `shutil.which("openrazer-daemon")` | Install `openrazer-meta` |
| 2 | Python library installed | `import openrazer.client`; detects custom Python and stale installs for older Python versions | Install `python-openrazer`/`python3-openrazer`; reinstall for the current Python |
| 3 | Kernel sources installed for DKMS | `/var/lib/dkms/openrazer-driver/<version>` exists (None if `/var/lib/dkms` missing) | Install `openrazer-driver-dkms`; some distros use an alternative to DKMS |
| 4 | Module built for this kernel | Glob for `razer*.ko*` under `/lib/modules/$(uname -r)` and `/usr/lib/$(uname -r)`; at least 4 modules | Install matching kernel headers; `sudo dkms install -m openrazer-driver/x.x.x` |
| 5 | Module can be probed | `modprobe -n` for `razerkbd, razermouse, razeraccessory, razerkraken`; passes if any succeeds | `sudo modprobe razerkbd` |
| 6 | Module loaded | `lsmod` contains "razer" | Same hints; restart after a fresh install |
| 7 | Daemon running | PID file in `$XDG_RUNTIME_DIR` (fallback `/run/user/<uid>/`) and `/proc/<pid>` exist | Run `openrazer-daemon -Fv` |
| 8 | Secure Boot (EFI only) | Passes if modules loaded; else `/sys/firmware/efi/efivars/SecureBoot*` byte[4] == 0 | Disable Secure Boot or sign the modules (DKMS modules are usually unsigned) |
| 9 | Razer hardware present | Any `/sys/bus/usb/devices/*/idVendor == 1532` | Try another USB port |
| 10 | User in `plugdev` group | Group is `openrazer` if `/etc/group` has it, else `plugdev`; checks membership | `sudo gpasswd -a $USER <group>`, then log out and in |
| 11 | sysfs permissions | `/sys/bus/hid/drivers/razer*/*/device_*` and `matrix_*` must be group-owned by the expected group | Replug and restart the daemon; check udev rules for a missing PID |
| 12 | Device compatibility | Downloads `https://openrazer.github.io/api/devices.json`, compares connected PIDs to `pid` + `alias_ids` (None if offline) | Check OpenRazer issues and PRs |
| 13 | OpenRazer up to date | Compares `openrazer.client.__version__` with `latest_version.txt` | Update. Note that file is stale (3.12.1 versus released 3.12.5). |

Additional TuxRazer ideas (our suggestions, not Polychromatic code):
- Check `org.freedesktop.DBus.NameHasOwner("org.razer")` and `systemctl --user is-active openrazer-daemon.service`, as RazerGenie does.
- Read the version from `razer.daemon.version()` or `getDriverVersion()` instead of importing pylib. A check on `/sys/module/razerkbd/version` works only if the module exports it [U].
- Map `...Python.PermissionError` to the plugdev hint and `...Python.TimeoutError` to "wireless device asleep".
- Do not rely on `latest_version.txt` or `devices.json` alone for support claims.

### 6.2 In-kernel `hid-razer` facts [V]

- `drivers/hid/hid-razer.c` is in mainline (126 lines), SPDX `GPL-2.0+`, `MODULE_LICENSE("GPL")`, author Jelle van der Waa. It handles gaming keys (M1-M5 mapped to keycodes 191-195) on Blackwidow keyboards. Module parameter `macro_key_remapping`; Kconfig `HID_RAZER`. Added by commit `047b6188b66e` (2022-01-16).
- It covers only three PIDs: `0x010D` (Blackwidow Ultimate), `0x010E` (Blackwidow), `0x011B` (Blackwidow Classic). Its sysfs driver name is `razer`.
- **Conflict with OpenRazer:** `razerkbd` claims the same PIDs. If `hid-razer` binds first, the device sits under `/sys/bus/hid/drivers/razer/` with root:root permissions and the daemon cannot see it (OpenRazer issue #1860, closed). The fix, commit `848408a79f1c`, made `install_files/udev/razer_mount` unbind from either `razer` or `hid-generic`.
- **The target PIDs (026B, 00A4, 00DA/00DB) are not affected.**
- Diagnostics idea: if any entry exists under `/sys/bus/hid/drivers/razer/*1532*` while `razerkbd` is loaded, report a hid-razer binding conflict.

### 6.3 OpenRGB conflict

- OpenRGB drives Razer devices directly through hidapi/hidraw, while OpenRazer writes through its kernel driver via sysfs. On Linux nothing serialises access between them: OpenRGB's guard mutex is Windows-only. [V for mechanism, U for how often it occurs]
- Both can send 90-byte SET_REPORT/GET_REPORT pairs to the same interface, which can return a wrong response or BUSY status. Lighting is last-writer-wins. The OpenRGB FAQ warns that two applications controlling one device "can confuse the device or put it in an invalid state". [V]
- **Action:** detect a running OpenRGB (process or its SDK port 6742 [U: design suggestion]) and warn the user. Never drive one device through both backends at once. The same caution applies to Polychromatic or RazerGenie running alongside TuxRazer. [U: general claim]

### 6.4 Raw protocol notes (context for diagnostics; TuxRazer does not speak HID directly)

- One fixed 90-byte feature report (report ID 0, `wValue 0x0300`): byte 0 status, 1 transaction id, 2-3 remaining packets (big-endian), 4 protocol type, 5 data size, 6 command class, 7 command id (bit 7 = get), 8-87 arguments, 88 CRC (XOR of bytes 2..87), 89 reserved. [V]
- Status: `0x01` busy, `0x02` success, `0x03` failure, `0x04` timeout, `0x05` not supported. Transaction ids vary per device (`0x1F`, `0x3F`, `0xFF` common). Wireless receivers need about 31 ms between set and get. [V]

---

## 7. Decisions and rationale

| Decision | Rationale |
|---|---|
| **Tauri + zbus confirmed.** MacRazer is UX inspiration only. | Tauri 2.13.1 and zbus 6.8.0 are current, with MIT or Apache-2.0 licences compatible with GPL-3.0-or-later. MacRazer is Swift/IOKit and its protocol knowledge comes from OpenRazer, which we reach over D-Bus. Borrow UX patterns only: card layout, hiding missing controls, guided device test, "verified on hardware" table. |
| **Capability detection via introspection.** | The daemon registers only the methods a device supports, so the introspection XML is the capability model. pylib and libopenrazer both rely on it. Hard-coded PID tables would drift from the daemon. |
| **Poll battery and DPI.** | The daemon has no change signals, no `PropertiesChanged` and no D-Bus properties. Only `device_added`/`device_removed` are signals. Note `getPollRate` and `getBrightness` return cached values, so a poll will not see hardware-side changes to them. Polling interval and backoff for asleep wireless devices are open (section 8). |
| **Target OpenRazer 3.12.x; tolerate missing methods.** | Distros ship releases. Master and v3.12.5 diverged: macro methods and `getRazerUrls` are removed on master, hyperpolling getters are master-only, and Cobra HyperSpeed is master-only. Use `getDeviceImage`, never `getRazerUrls`. |
| **Warn about OpenRGB running at the same time.** | No cross-process lock exists on Linux (section 6.3). |
| **The tray is optional.** | The default Tauri tray goes through libappindicator, which needs a StatusNotifier host. Hyprland has no built-in tray, so a host such as Waybar's `tray` module (marked "still in beta") must be running. [V for Waybar beta status; U for the Hyprland behaviour.] Suggested design: check `org.kde.StatusNotifierWatcher` on the session bus and never hide to tray if no host is registered [U: our suggestion]. Tray click events are not emitted by default on Linux. The `linux-ksni` feature adds a zbus 5 dependency. |
| **Trademark note about the name.** | "TuxRazer" contains the "Razer" mark, which is a project-level risk [U; not legal advice]. Mitigate with an "independent, not affiliated with Razer" notice, nominative use only, no Razer logos, imagery or brand-green theme. Revisit the name before wide distribution. |
| **Treat `TimeoutError` as asleep, not gone.** | Wireless dongles stay enumerated while the mouse is off (section 3.7). |
| **Sanitise daemon errors.** | Error bodies are full Python tracebacks. |
| **Post-MVP remap and macros live in a separate privileged daemon.** | Wayland offers no portable input capture. See section 2.7. |

---

## 8. Open questions and unverified items

| # | Item | Status |
|---|---|---|
| 1 | **Physical validation of all five target devices** (Huntsman V2 TKL, Mouse Dock Pro, Cobra HyperSpeed 00DA/00DB, plus the unsupported BlackShark V2 Pro and Kiyo X). Section 4 is source-level only. | Not done |
| 2 | Whether the Cobra HyperSpeed can pair with the Mouse Dock Pro in Razer firmware. | [U] |
| 3 | Exact D-Bus error name for a call to a removed device path (`UnknownMethod` vs `UnknownObject`). | [U] |
| 4 | Behaviour of D-Bus activation of `org.razer` under dbus-broker vs dbus-daemon. | [U] |
| 5 | Whether the 100 DPI floor is enforced anywhere other than front-ends. | [U] |
| 6 | Minimal zbus 6 feature set for Tauri/tokio; the proxy sketch was not compiled. | [U] |
| 7 | Hyprland tray behaviour without a StatusNotifier host. | [U] |
| 8 | Trademark and legal position of the "TuxRazer" name. | [U], not legal advice |
| 9 | Licence nuance of librazermacos (GPLv2 text, no "or later" statement) and whether input-remapper headers say "or later". | [U] |
| 10 | Provenance of Polychromatic's SVG device maps and of razer-macos's non-image assets. | [U] |
| 11 | Whether OpenRazer covers BLE (MacRazer's GATT notes); not audited. | [U] |
| 12 | Whether OpenRGB hidraw access needs the openrazer kernel module for some devices; OpenRGB SDK authentication and header endianness. | [U] |
| 13 | Polling interval for battery and DPI, and backoff behaviour for sleeping wireless devices. | Design, to decide |
| 14 | `/sys/module/razerkbd/version` availability as a driver-version source. | [U] |
| 15 | How soon Cobra HyperSpeed support will appear in an OpenRazer release; master versus release timing is not known. | [U] |

---

## Docked mice and remapping research (2026-12-26)

Added after the sections above; where they differ (for example Cobra HyperSpeed through the dock, or remapping needing a new daemon), this section is current.

### Docked mice

- Upstream OpenRazer (v3.12.5 and master) has no docked-mouse support. The open, unreviewed PR [openrazer#2817](https://github.com/openrazer/openrazer/pull/2817) (head `339707e29916284d5c12379f7817c9ec8c0757e9`) adds passthrough: the dock answers a "get paired devices" query (class `0x00`, id `0xBF`, transaction id `0x3F`), exposed as `paired_slots` and `paired_pid` in sysfs, and the daemon creates "<Mouse> (Docked)" devices. It does not cover the Cobra HyperSpeed.
- A local, unofficial build (master + #2817 + `RazerCobraHyperSpeedDocked`, wireless PID `0x00DB`) was validated: the dock reports `paired_slots 1:1:00db`, the docked mouse appears and DPI, lighting and battery read work, and dock lighting writes work.
- Regression on master: commit `2fdd8054504094fb6e1d391a6aafbe3368c8b222` makes effect writes abort when the dock does not acknowledge `set_device_mode`, so every Mouse Dock Pro lighting write failed with `ETIMEDOUT`. v3.12.5 ignored that error. The local build fixes it.
- Risks of #2817: a scan on module load (may stall the mouse for about 10 s), 5 s daemon polling, claiming extra dock interfaces, effect-sync changes for all devices.

### Remapping through input-remapper

Sources: [input-remapper](https://github.com/sezanzeb/input-remapper) (GPL-3.0-or-later) HEAD `19525f917dfcf34918b76cc9a7a026f40a133125` and tag `2.2.1` = `e9a87d13480c3b1dee654b296578a8f4e2cd31d6`; [MacRazer](https://github.com/SorcRR/MacRazer) `31ff7454f3489a2a3f0cf688d559715559d7a9ab`. Read-only source analysis; nothing was run on hardware.

- **API subset (2.2.1, system bus `inputremapper.Control`, path `/inputremapper/Control`):** `hello`, `set_config_dir`, `start_injecting(group, preset)`, `stop_injecting`, `get_state`, `stop_all`, `autoload`, `autoload_single`. TuxRazer uses the first five. `get_groups` and the signals exist only on HEAD. The CLI cannot start a device unprivileged, so TuxRazer uses D-Bus.
- **Presets:** a JSON array of mappings at `presets/<group name>/<preset>.json`; each has `input_combination` (`type`, `code`, `origin_hash`), `target_uinput` and `output_symbol` (a key name, `A + B`, a macro or `disable`). `config.json` must exist for `set_config_dir`. `origin_hash` is `md5` of the node's capabilities and name; without it, a mouse with two similar nodes is matched arbitrarily.
- **Why stock gestures do not work:** relative-axis triggers compare each event's value (speed, not distance), can fire several times per hold, and let the held button's click reach applications. Hence the `gesture()` patch.
- **MacRazer semantics to match:** any non-left/right button; 50 points of net displacement; four directions, dominant axis, ties horizontal; fires once during movement; click on release without a swipe (default: the original button); the cursor keeps moving; another button cancels. Macros and disable are TuxRazer additions.
- **Security:** the packaged D-Bus policy allows any local user to call every method with no polkit check. `set_config_dir` then allows keystroke injection into another user's session. TuxRazer documents a restrictive drop-in and never installs it.
- **Packaging (AUR, 2026-12-26):** `input-remapper` 2.2.1-1, `-bin` and `-git`; none in the official Arch repositories.
