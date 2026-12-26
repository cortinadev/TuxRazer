# Changelog

All notable changes are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to follow [Semantic Versioning](https://semver.org/). Pre-release versions are not stable.

## [Unreleased]

### Added

- Button and key remapping through input-remapper: keys and combinations, macros (including typed text for `us` and `es` layouts), disable, and MX-Master-style gestures with MacRazer semantics. **Untested on hardware.**
- A `gesture()` macro patch and PKGBUILD for input-remapper 2.2.1 (`packaging/input-remapper/`).
- Remap diagnostics, including a warning about input-remapper's permissive D-Bus policy with a hardening drop-in shown as text.
- Docked devices: connection kind, grouping under the dock, and the paired PID (with a patched, unofficial OpenRazer).
- Documentation: [remapping](docs/remapping.md).
- Cobra HyperSpeed DPI button remapping as **DPI click** and **DPI hold** (with TuxRazer's patched OpenRazer driver): TuxRazer switches the mouse to driver mode only while a profile uses the button, restores normal mode on stop or delete, sets it again when the mouse reappears, and cycles DPI stages itself on a short press while DPI click is unassigned. The docked keys were checked by hand with input-remapper; TuxRazer's own handling awaits hardware validation, and the wired Cobra is untested.
- A **Re-apply** banner when the applied remap preset no longer matches the device's input nodes (for example after a driver update).
- A Hyprland shortcuts helper with two formats, Lua (`hyprland.lua`, the default) and classic `hyprland.conf`. Layout-dependent keys are suggested as `code:<evdev+8>` and AltGr is never suggested as a modifier. TuxRazer does not write config files.
- Optional product images, **off by default**: when you allow it (a one-time prompt, or Diagnostics → Product images), TuxRazer downloads each device's official image once from the address the OpenRazer daemon reports (only `dl.razerzone.com` or `assets.razerzone.com`) and caches it locally. The photo replaces the line art in the device header, and in the Buttons diagram for calibrated images (Cobra HyperSpeed). No images are bundled.

### Changed

- The app is now a native Rust + Slint binary, still called `tuxrazer`; the Tauri and React UI are removed. It no longer needs WebKitGTK, libappindicator, Node.js or pnpm. The `.deb` and AppImage CI builds are gone; the Arch PKGBUILD is built in CI instead.
- New visual design: a top bar with the sections (Devices, Profiles, Diagnostics), a device sidebar with the OpenRazer daemon status at the bottom, and device pages split into Performance, Lighting and Buttons tabs (only tabs the device supports are shown). Styles come from design tokens (`ui/src/styles/tokens.css`). Device illustrations are original, generic line art; the Buttons tab draws the remappable inputs the backend reports around a mouse outline.
- The main lighting zone is labelled "All LEDs" on multi-zone devices and is the primary lighting zone. Other zones are optional overrides with a "Same as All LEDs" switch (on by default). With the switch off, TuxRazer re-applies the zone's own effect and brightness after every All LEDs write. The choice is stored in `$XDG_CONFIG_HOME/tuxrazer/lighting.json`. Profiles write All LEDs before the zones it covers.
- A device that does not acknowledge a command is reported as a timeout, not as disconnected.
- Macros are limited to 900 compiled steps after text expansion (on es, accented characters count 2).
- Deleting the applied remap profile stops remapping.
- While a mouse is docked, its buttons are remapped on the mouse's page; the dock page links there.
- The D-Bus hardening drop-in is defined once in diagnostics (`HARDENING_POLICY_TEMPLATE`); the packaging README mirrors it.

### Fixed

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
