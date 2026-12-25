# Changelog

All notable changes are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to follow [Semantic Versioning](https://semver.org/). Pre-release versions are not stable.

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
