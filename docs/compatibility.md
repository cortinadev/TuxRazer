# Compatibility

> **Physical validation is limited.** Only the Huntsman V2 TKL and the Mouse Dock Pro have been tested on real hardware, and only for the items listed below (QA round 1, 2026-12-26: OpenRazer daemon 3.12.4, CachyOS kernel 7.4-rc, Hyprland/Wayland). Everything else is `pending`. The mock and source-level columns are not proof that a device works.

TuxRazer supports a device only if the OpenRazer daemon does. It never talks to hardware itself, and capabilities come from what the daemon reports for each device at runtime.

## Matrix

| Device (VID:PID) | OpenRazer support (source-level, from research) | Mock-tested | Physically validated |
|---|---|---|---|
| Huntsman V2 Tenkeyless (1532:026B) | Supported in v3.12.5 and master. Lighting effects, brightness, poll rate. No DPI, no battery. | Yes (fixture `Huntsman V2 Tenkeyless (mock)`) | **Partial.** Validated: detection, capabilities, state read (poll rate, brightness, effect), brightness write with readback and restore, Static effect write with readback and restore. Not physically tested: poll-rate write, other effects |
| Mouse Dock Pro (1532:00A4) | Supported in v3.12.0+ (not in v3.11.0), **lighting only**. No battery, DPI or pairing. | Yes (fixture) | **Partial.** Validated: detection, capabilities, state read. No writes tested |
| Cobra HyperSpeed, wired (1532:00DA) and dongle (1532:00DB) | **master only**; absent from v3.12.5. DPI, poll rate, battery/power, logo and main-zone lighting. In wireless mode low-battery commands may time out. | Yes (fixture), which says nothing about real firmware | pending, and needs an OpenRazer master build |
| BlackShark V2 Pro (1532:0528) | **Not supported** in v3.12.5 or master (no driver or daemon entry; open upstream issue). | No | n/a |
| Kiyo X (1532:0E06) | **Out of scope.** A webcam with no RGB; OpenRazer does not cover it by design. Controls go through V4L2 (`v4l2-ctl`). Possible post-MVP (see roadmap). | No | n/a |

Notes:

- Daemon restart recovery (`BackendDown`, `BackendUp`, re-enumeration of both devices) was validated on real hardware. Physical USB unplug/replug has not been tested.
- Detail and method: [`docs/qa/test-report-round1.md`](qa/test-report-round1.md), section 4 and 5.

- Source: `docs/research.md` section 4 (OpenRazer v3.12.5 and master `d2ef627`). "Source-level" means the driver id table, daemon class and udev rule exist, not that anyone tested it.
- The Cobra HyperSpeed is not supported through the Mouse Dock Pro either; the dock exposes lighting only.
- Mock tests run in CI against fixtures in `crates/tuxrazer-mock` and the TypeScript mock. They verify TuxRazer's logic (capability mapping, validation, diff-apply), not hardware behaviour.
- The Cobra fixture mimics an OpenRazer master device; with a released OpenRazer (3.12.x) it will not appear.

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
