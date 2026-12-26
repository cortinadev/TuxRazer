# Compatibility

> **Physical validation is limited** to the devices and items below (CachyOS, Hyprland/Wayland, December 2026). Everything else is `pending`. The mock and source-level columns are not proof that a device works.

TuxRazer supports a device only if the OpenRazer daemon does. It never talks to hardware itself, and capabilities come from what the daemon reports for each device at runtime.

## Matrix

| Device (VID:PID) | OpenRazer support (source-level, from research) | Mock-tested | Physically validated |
|---|---|---|---|
| Huntsman V2 Tenkeyless (1532:026B) | Supported in v3.12.5 and master. Lighting effects, brightness, poll rate. No DPI, no battery. | Yes (fixture `Huntsman V2 Tenkeyless (mock)`) | **Partial.** Validated: detection, capabilities, state read (poll rate, brightness, effect), brightness write with readback and restore, Static effect write with readback and restore. Not physically tested: poll-rate write, other effects |
| Mouse Dock Pro (1532:00A4) | Supported in v3.12.0+ (not in v3.11.0), **lighting only** upstream. No battery, DPI or pairing. | Yes (fixture) | **Partial.** Validated: detection, capabilities, state read (3.12.4); lighting writes on the locally patched OpenRazer (see the note on the regression below) |
| Cobra HyperSpeed, wired (1532:00DA) | **master only**; absent from v3.12.5. DPI, poll rate, battery/power, logo and main-zone lighting. | Yes (fixture), which says nothing about real firmware | **Partial**, on OpenRazer master `d2ef6275` (AUR `openrazer-git`): detection, DPI, poll rate, lighting (main and logo), battery and charging. Power settings and profiles not validated |
| Cobra HyperSpeed via Mouse Dock Pro (paired PID 00DB) | **Not upstream.** Needs a locally patched, unofficial OpenRazer (open PR #2817 plus a docked class for this mouse) | Yes (fixture) | **Partial**, on the patched build only: the dock reports the paired mouse, "Razer Cobra HyperSpeed (Docked)" appears, DPI, lighting and battery read work |
| Cobra HyperSpeed, dongle (1532:00DB) | **master only**. In wireless mode low-battery commands may time out. | Yes (fixture) | pending |
| BlackShark V2 Pro (1532:0528) | **Not supported** in v3.12.5 or master (no driver or daemon entry; open upstream issue). | No | n/a |
| Kiyo X (1532:0E06) | **Out of scope.** A webcam with no RGB; OpenRazer does not cover it by design. Controls go through V4L2 (`v4l2-ctl`). Possible post-MVP (see roadmap). | No | n/a |

Notes:

- Daemon restart recovery (`BackendDown`, `BackendUp`, re-enumeration of both devices) was validated on real hardware. Physical USB unplug/replug has not been tested.
- Detail and method: [`docs/qa/test-report-round1.md`](qa/test-report-round1.md), section 4 and 5.

- Source: `docs/research.md` section 4 (OpenRazer v3.12.5 and master `d2ef627`). "Source-level" means the driver id table, daemon class and udev rule exist, not that anyone tested it.
- **Docked mice:** upstream OpenRazer (release or master) has no docked-mouse support; the Mouse Dock Pro exposes lighting only. See [install](install.md#3-docked-mice-and-the-dpi-button-optional-unofficial-patch).
- **Dock lighting regression on master:** every Mouse Dock Pro lighting write failed with `ETIMEDOUT`, because commit `2fdd8054` aborts the effect write when the dock does not acknowledge `set_device_mode` (v3.12.5 ignored that error). The patched build fixes it.
- **"All LEDs":** on multi-zone mice the main zone drives every LED, including the logo, while the daemon keeps reporting the logo's old effect. The UI labels it "All LEDs" and treats it as the primary zone. Each other zone either follows it (the default) or keeps its own settings, which TuxRazer re-applies after every All LEDs write. A zone is marked as possibly outdated only when re-applying its settings failed.
- Mock tests run in CI against fixtures in `crates/tuxrazer-mock`. They verify TuxRazer's logic (capability mapping, validation, diff-apply), not hardware behaviour.
- The Cobra fixture mimics an OpenRazer master device; with a released OpenRazer (3.12.x) it will not appear.

## Remapping

Button and key remapping goes through input-remapper, not OpenRazer (see [remapping](remapping.md)). Automated tests use fake sysfs trees, a private test bus and golden preset files.

| Item | Mock/automated-tested | Physically validated |
|---|---|---|
| Huntsman V2 Tenkeyless, standard keys | Yes | pending |
| Cobra HyperSpeed, mouse buttons (wired or docked) | Yes | pending |
| Gestures (patched input-remapper) | Yes | pending |
| Cobra HyperSpeed **DPI click / DPI hold**, docked in a Mouse Dock Pro (patched OpenRazer) | Yes | **Partial** (2026-12-26): driver + input-remapper path validated (driver mode set through the daemon stops firmware DPI cycling; click and hold arrive as `KEY_F23`/`KEY_F24`; a hand-written preset typed its mapped letters with DPI unchanged; mode restored to `0:0`). **TuxRazer UI flow pending** |
| Cobra HyperSpeed DPI click / DPI hold, wired | Yes | pending; DPI stage cycling is known not to work (see [remapping](remapping.md#the-dpi-button-cobra-hyperspeed)) |
| Other devices, whatever inputs sysfs reports | n/a | pending |

### Other devices

Any other device OpenRazer exposes on the session bus will be listed, with controls limited to the methods the daemon reports. Nothing is claimed for them; treat them as unvalidated. The upstream list of supported devices is at <https://openrazer.github.io/#devices>.

## Validation status values

- **pending**: not tested on physical hardware.
- **Partial**: some listed items passed on real hardware; the rest are untested.
- **passed / failed**: set by a QA report that names the OpenRazer version, kernel, desktop session and the exact controls exercised. This file will link to that report.

## How to report a device

Open a GitHub issue with:

1. Device name and VID:PID (`lsusb | grep 1532`). Do not post serial numbers.
2. OpenRazer daemon and driver version, distro, kernel, X11 or Wayland.
3. What the TuxRazer **Diagnostics** page shows (copy the text; check for serials before pasting).
4. What you tried (DPI, polling rate, each lighting effect, battery) and what happened, including whether the device actually changed.
5. If the device is missing, whether `openrazer-daemon` lists it (see [install](install.md), including the udev retrigger gotcha).

Hardware claims in this repo are added only after a physical test with that evidence.
