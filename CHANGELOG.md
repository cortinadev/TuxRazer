# Changelog

All notable changes are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to follow [Semantic Versioning](https://semver.org/). Pre-release versions are not stable.

## [Unreleased]

### Added

- Button and key remapping through input-remapper: keys and combinations, macros (including typed text for `us` and `es` layouts), disable, and MX-Master-style gestures with MacRazer semantics. Gestures need the patched input-remapper and a matching shortcut bound in your compositor.
- A `gesture()` macro patch and PKGBUILD for input-remapper 2.2.1 (`packaging/input-remapper/`).
- Remap diagnostics, including a warning about input-remapper's permissive D-Bus policy with a hardening drop-in shown as text.
- Docked devices: connection kind, grouping under the dock, and the paired PID (with a patched, unofficial OpenRazer).
- Cobra HyperSpeed DPI button remapping as **DPI click** (`KEY_F23`) and **DPI hold** (`KEY_F24`), with the patched OpenRazer: driver mode is on only while a profile uses the button, and TuxRazer cycles DPI stages on a short press while DPI click is unassigned. Docked in a Mouse Dock Pro, the driver and input-remapper path is validated and TuxRazer's UI flow is pending; not validated wired (#24).
- A **Re-apply** banner when the applied remap preset no longer matches the device's input nodes.
- A Hyprland shortcuts helper with Lua (`hyprland.lua`) and classic `hyprland.conf` formats. TuxRazer does not write config files.
- Optional product images, **off by default**, downloaded once from the address the OpenRazer daemon reports (only `dl.razerzone.com` or `assets.razerzone.com`) and cached locally; shown in the device header, tinted per zone in the Lighting tab and, for calibrated images, in the Buttons diagram (#26, #27). No images are bundled.
- Live DPI: TuxRazer's own DPI cycling shows at once, and the selected mouse's DPI is re-read every second while its Performance tab is on screen (#34).
- Single instance over the session bus, app id `tuxrazer`, and `SLINT_BACKEND` to choose the renderer (#30).

### Changed

- The app is now a native Rust + Slint binary, still called `tuxrazer` (#29–#33). The Tauri and React UI are removed, along with the WebKitGTK, libappindicator, Node.js and pnpm requirements. The new `tuxrazer-app` crate holds the UI-independent logic.
- The `.deb` and AppImage CI builds are gone; the Arch PKGBUILD is built in CI instead (#33).
- New visual design: a top bar with Devices, Profiles and Diagnostics, a device sidebar with the daemon status, and device pages with Performance, Lighting and Buttons tabs (only those the device supports), with original line-art device drawings (#22). Accent `#44D62C`.
- New app logo (#28).
- The main lighting zone is labelled "All LEDs" on multi-zone devices and is the primary zone. Other zones follow it by default ("Same as All LEDs") or keep their own settings, re-applied after every All LEDs write and stored in `lighting.json`. Profiles write All LEDs first (#25).
- A device that does not acknowledge a command is reported as a timeout, not as disconnected.
- Macros are limited to 900 compiled steps after text expansion (on `es`, accented characters count 2).
- Deleting the applied remap profile stops remapping.
- While a mouse is docked, its buttons are remapped on the mouse's page; the dock page links there.
- The D-Bus hardening drop-in is defined once in diagnostics (`HARDENING_POLICY_TEMPLATE`).

### Fixed

- The device drawing no longer lights zones the device does not report, such as a scroll wheel on the Cobra (#23).
- Navigating in the native UI takes a single click (#32).
- The patched input-remapper (`pkgrel` 1.2) no longer loses a second press made within about 20 ms of a click.

## [0.1.0-rc.1] - 2026-12-26

Pre-release. Not a stable release.

### Added

- Device detection and hotplug through the OpenRazer daemon (D-Bus session bus), including daemon stop/start recovery.
- Capability detection by D-Bus introspection; the UI shows only controls the daemon exposes.
- Cards for DPI (including active stage switching), polling rate, lighting (per-zone brightness and effects), battery and power (idle timeout, low-battery threshold).
- Read-only 30 s state poller.
- Local profiles (JSON, schema version 1) with diff-only apply and "profile from device".
- OpenRazer diagnostics page with per-distro, copyable fix commands that are never executed.
- Optional system tray, enabled only when a StatusNotifier host exists.
- Mock provider (`TUXRAZER_PROVIDER=mock`, case-insensitive) and a browser-only UI mock (`?mock=1`).
- `OpenRazerProvider::with_address` for tests against a private D-Bus daemon.
- Packaging: Arch PKGBUILD, deb and AppImage CI bundles; CI with lint, typecheck, tests, bindings-drift check and cargo-deny.
- Documentation, screenshots and QA round 1 test report.

### Changed

- A device that was seen and then removed now reports `Disconnected`; `NotFound` is reserved for ids that were never seen.

### Fixed

- QA round 1 fixes to the UI and the OpenRazer backend (see `docs/qa/test-report-round1.md`).

### Known limitations

- Physically validated only on a Huntsman V2 TKL and a Mouse Dock Pro, for the items in `docs/compatibility.md`. Poll-rate writes, other effects, Dock writes and USB unplug/replug are untested.
- No DPI stage editing; devices reporting DPI via `availableDPI` are not mapped.
- Wave direction and idle/low-battery ranges are unconfirmed on hardware.
- No key remapping, macros or custom matrix effects.
- Linux only; Arch/CachyOS is the primary target. Fedora and openSUSE are not covered by CI.

[0.1.0-rc.1]: https://github.com/cortinadev/TuxRazer/releases/tag/v0.1.0-rc.1
