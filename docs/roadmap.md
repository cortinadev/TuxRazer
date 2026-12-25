# Roadmap

TuxRazer is pre-release. Status below reflects the repository, not a promise of dates.

## MVP milestones

| Milestone | Status |
|---|---|
| Data contract: core types, provider trait, IPC, ts-rs bindings | Done |
| Vertical slice: OpenRazer and mock providers, Tauri app, devices/profiles UI (DPI, polling, lighting, battery/power, diff-apply profiles) | Done |
| OpenRazer diagnostics with per-distro, non-executed fix commands | Done |
| CI (fmt, clippy, tests, UI lint/typecheck/test/build, bindings drift, bundles, Arch, cargo-deny advisory) | Done |
| Packaging: Arch PKGBUILD, deb/AppImage CI bundles, desktop file and metainfo | Done |
| QA round 1 and its fixes (PRs #5, #6, #7): contract, provider, fake D-Bus daemon, UI and app-core tests | Done |
| Partial physical validation: Huntsman V2 TKL and Mouse Dock Pro, reads and a few reversible writes, daemon restart (see [compatibility](compatibility.md)) | Done |
| Remaining physical validation: poll-rate and other effect writes, Dock writes, USB unplug/replug, wireless mice | In progress |
| Documentation (this set) | In progress |
| v0.1.0-rc.1 (pre-release) | Next, see below. Not a stable release; No stable release before physical validation, licence and security review |

## v0.1.0-rc.1 (pre-release)

- **Included:** device detection and hotplug via OpenRazer, capability-driven DPI, polling rate, lighting, battery and power cards, profiles with diff-apply, diagnostics with copyable fix commands, optional tray, mock mode, deb/AppImage CI bundles and the Arch PKGBUILD.
- **Validated on hardware:** only what [compatibility.md](compatibility.md) lists (Huntsman V2 TKL, Mouse Dock Pro, daemon restart).
- **Known gaps:** those below. In short, no DPI stage editing, no `availableDPI` devices, unconfirmed wave direction and idle/battery ranges, no physical unplug/replug test, no mouse or wireless hardware tested.
- **Not a stable release.** A stable 1.0 needs broader physical validation plus licence and security review.

## Known gaps

- **DPI stage editing:** the UI can switch the active on-device stage but not edit stage values.
- **`availableDPI` devices:** devices that report DPI through an available-DPI list are not mapped yet.
- **Wave direction:** the left/right values (right 1, left 2) follow OpenRazer conventions and are unconfirmed on hardware.
- **Idle and low-battery ranges:** fixed at 60 to 900 s and 5 to 25 %, taken from driver conventions; not confirmed on hardware.
- **Hotplug:** covered by the mock, a fake D-Bus daemon and a real daemon restart; physical USB plug/unplug is not tested.
- **Sleeping wireless devices:** reads can time out; behaviour on real wireless hardware is untested.
- **Fedora and openSUSE builds** are not covered by CI.

## Post-MVP

| Item | Rationale |
|---|---|
| Key remapping and macros | Wayland has no portable global input capture; lessons from input-remapper say this needs a separate privileged evdev/uinput daemon authorised via polkit, never the GUI. Prefer onboard remapping through OpenRazer where available. |
| Advanced effects and custom matrix | Per-key and frame effects (`setCustom`, `setKeyRow`, ripple) need a matrix editor the MVP does not have. |
| Direct HID backend | Possible for devices OpenRazer lacks, but must not compete with OpenRazer for the same device. |
| OpenRGB SDK backend | Lets TuxRazer drive devices through an OpenRGB server over TCP. |
| Cross-device sync | Apply one look across several devices. Out of MVP scope. |
| OpenRazer master features (for example Cobra HyperSpeed) | Becomes usable once a release ships them; capability detection should pick them up without new tables. |
| Kiyo X via V4L2 | OpenRazer does not cover webcams; V4L2 controls would be a separate provider. |
| Headset support (for example BlackShark V2 Pro) | Not supported by OpenRazer today; depends on upstream or an HID backend. |
