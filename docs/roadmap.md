# Roadmap

TuxRazer is pre-release. Status below reflects the repository, not a promise of dates.

## Milestones done

| Milestone | Notes |
|---|---|
| Core data types and `DeviceProvider` trait; OpenRazer and mock providers | |
| Devices, profiles and diff-apply; diagnostics with copyable, non-executed fix commands | |
| CI (fmt, clippy, tests, Arch tests and package, cargo-deny advisory) | |
| Packaging: Arch PKGBUILD, desktop file and metainfo | The PKGBUILD still points at the old tag, see below |
| v0.1.0-rc.1 pre-release | Published; it has the earlier Tauri UI |
| Docked devices: connection kind, dock grouping, paired PID | Needs a patched OpenRazer |
| Button remapping through input-remapper, with gestures | |
| Cobra HyperSpeed DPI button remap (click and hold) | Docked: driver + input-remapper path validated, TuxRazer UI flow pending. Wired: untested |
| UI redesign, new logo, All LEDs as primary zone, opt-in product images | |
| Native Slint app replaces Tauri and React | Single instance, optional tray |
| Live DPI updates | |

Physical validation so far is partial; see [compatibility](compatibility.md).

## Next

1. **Tag a new release candidate** and point the PKGBUILD at it (the current tag predates the native UI). No stable release before broader physical validation and licence and security review.
2. **`.deb` and AppImage builds.** They came from the Tauri bundler and were dropped with it; a `cargo-deb` package or an AppImage script would bring them back.
3. **Fix wired Cobra DPI cycling.** The OpenRazer patch removes the DPI click from the report before `hidraw` sees it, so TuxRazer cannot cycle DPI stages on a wired Cobra.
4. **Hardware validation:** the docked DPI button flow from TuxRazer's UI (assign, Save and apply, driver-mode lifecycle, DPI cycling, Re-apply), other remapping and gestures, the wired DPI button, power settings and profiles on the Cobra, the Cobra dongle, USB unplug/replug, and the live DPI poll's cost on real hardware.
5. Propose the `gesture()` macro to input-remapper upstream.
6. Upstream the Cobra HyperSpeed docked class and report the dock lighting regression to OpenRazer, only with the owner's approval.

## Known gaps

- **Remapping:** no autoload and no per-application profiles.
- **DPI stage editing:** the UI switches the active on-device stage but does not edit stage values.
- **`availableDPI` devices:** devices that report DPI through an available-DPI list are not mapped.
- **Wave direction** (right 1, left 2) and the **idle and low-battery ranges** (60 to 900 s, 5 to 25 %) follow OpenRazer conventions and are unconfirmed on hardware.
- **Hotplug:** covered by the mock, a fake D-Bus daemon and a real daemon restart; physical USB plug/unplug is untested.
- **DPI poll:** pauses when the window is hidden in the tray, but not when it is minimized or on another workspace.
- **Native UI:** key recording follows the keyboard layout rather than physical scancodes; the Hyprland helper's format choice is not saved; remap status is not re-checked when the window regains focus; profile timestamps are shown in UTC.
- **Fedora and openSUSE builds** are not covered by CI.

## Post-MVP

| Item | Rationale |
|---|---|
| Remap autoload and per-application profiles | Remapping v1 applies only on request. |
| Advanced effects and custom matrix | Per-key and frame effects (`setCustom`, `setKeyRow`, ripple) need a matrix editor the MVP does not have. |
| Direct HID backend | Possible for devices OpenRazer lacks, but must not compete with OpenRazer for the same device. |
| OpenRGB SDK backend | Lets TuxRazer drive devices through an OpenRGB server over TCP. |
| Cross-device sync | Apply one look across several devices. Out of MVP scope. |
| OpenRazer releases with master features (for example Cobra HyperSpeed) | Works on master today; capability detection should pick it up from a release without new tables. |
| Kiyo X via V4L2 | OpenRazer does not cover webcams; V4L2 controls would be a separate provider. |
| Headset support (for example BlackShark V2 Pro) | Not supported by OpenRazer today; depends on upstream or an HID backend. |
