# Architecture

TuxRazer is a native Linux app written in Rust, with a [Slint](https://slint.dev) UI. It talks to the OpenRazer daemon over the D-Bus session bus, and the UI renders what that reports. TuxRazer never drives hardware through its own driver. Button and key remapping goes through input-remapper's root service on the system bus.

There is no web engine and no Node.js toolchain. In one measurement on the developer's machine with real devices, the native app used about 70 MB of memory (PSS), against about 250 MB for the earlier WebKitGTK version. This is not a benchmark.

## Components

```mermaid
flowchart TB
    subgraph gui["crates/tuxrazer-gui (binary tuxrazer)"]
        Win["Slint window<br/>ui/*.slint"]
        View["view models<br/>view.rs, *_view.rs"]
        State["AppState<br/>state.rs"]
        Ctrl["Controller<br/>controller.rs"]
        Win -->|callbacks| Ctrl
        Ctrl --> State
        State --> View
        View -->|render| Win
    end
    subgraph app["crates/tuxrazer-app"]
        Core["AppCore"]
        Tasks["forward_events<br/>poll_states, poll_dpi"]
        Img["ImageService"]
        Cyc["dpi_cycle"]
    end
    Ctrl --> Core
    Ctrl --> Img
    Tasks -->|DeviceEvent| Ctrl
    Tasks --> Core
    Core --> Trait{{"DeviceProvider trait"}}
    Trait --> OR["tuxrazer-openrazer"]
    Trait --> Mock["tuxrazer-mock"]
    OR <-->|"session bus: org.razer"| Daemon[("OpenRazer daemon")]
    Core --> Remap["tuxrazer-remap"]
    Remap <-->|"system bus: inputremapper.Control"| IR[("input-remapper service (root)")]
    Core --> Cyc
    Cyc -. "reads hidraw" .-> Sys
    Remap -. "reads sysfs" .-> Sys[("/sys, /dev")]
    Ctrl --> Diag["tuxrazer-diag<br/>read-only checks"]
    Diag -. "reads system state" .-> Sys
    Core --> Disk[("profiles, lighting prefs<br/>XDG config dir")]
    Img -->|"opt-in HTTPS"| Razer[("Razer image hosts")]
```

## Crates

| Path | Responsibility |
|---|---|
| `crates/tuxrazer-core` | Data types (`types.rs`, `remap.rs`), the `DeviceProvider` trait, input validation (`validate.rs`), profile and lighting-preference storage, image URL and content rules (`images.rs`). No device I/O. |
| `crates/tuxrazer-openrazer` | `OpenRazerProvider`: zbus client for `org.razer`, introspection-based capability mapping (`mapping.rs`), hotplug watcher, device topology (`topology.rs`). |
| `crates/tuxrazer-mock` | `MockProvider` with fixtures (Huntsman V2 TKL, Mouse Dock Pro, Cobra HyperSpeed wireless and docked) and test hooks. |
| `crates/tuxrazer-diag` | Diagnostics: probes the system (`SystemProbe` trait, real and fake) and builds a `DiagnosticReport` with per-distro `FixHint`s. Never writes or escalates. |
| `crates/tuxrazer-remap` | Remap profile store and validation, sysfs input discovery, preset compiler, input-remapper D-Bus client (`RemapService`), driver-mode lifecycle (`devmode.rs`). |
| `crates/tuxrazer-app` | UI-agnostic application layer: `AppCore` (`core.rs`), opt-in product images (`images.rs`), DPI cycling (`dpi_cycle.rs`), and the background tasks `forward_events`, `poll_states` and `poll_dpi`. |
| `crates/tuxrazer-gui` | The Slint window, its state and view models, lifecycle (single instance, tray). Builds the `tuxrazer` binary. |
| `assets/icons` | App icon (SVG and PNG), used by the window, the tray and packaging. |

`tuxrazer-app` has no UI dependency, so it is tested on its own against the mock.

## Data flow

1. **Provider.** `DeviceProvider` (in `tuxrazer-core`) lists devices, reads state, applies one setting, reads just the DPI (`dpi_reading`) and exposes a stream of `DeviceEvent`s. `open_default` in `tuxrazer-app` picks OpenRazer or the mock from `TUXRAZER_PROVIDER` (`openrazer` by default, `mock`, case-insensitive; unknown values fall back to `openrazer` with a warning).
2. **AppCore.** Validates every request, calls the provider, remembers the last state per device, and owns the profile store, lighting preferences and remap service. `apply_setting` validates, writes, re-reads and returns the fresh state.
3. **Events and polls.** The background tasks pass `DeviceEvent`s (`added`, `removed`, `stateChanged`, `backendDown`, `backendUp`) to an `EventSink` callback.
4. **Controller.** The sink updates `AppState` (`handle_event` returns follow-up effects such as "refresh this device") and requests a render. UI callbacks enter here too.
5. **View models.** `view.rs` and the `*_view.rs` modules are pure functions from `AppState` to Slint structs. The renderer sets only properties that changed and updates list models row by row, so unchanged elements keep their focus. Card drafts (`forms.rs`) are separate from device state, so an incoming state change does not discard an unsaved edit.

All types are in `crates/tuxrazer-core`. Stored files are JSON with camelCase keys and `{"kind": ...}` tags for enums with data.

- `Device`: id (the OpenRazer serial), name, `DeviceKind`, optional `VidPid` and firmware, backend name, `Capabilities`, `connection` (`wired`, `wireless`, `docked`, `bluetooth`, `unknown`) and optional `parent_id`.
- `Capabilities`: optional DPI (min, max, step, separate X/Y, max stages), poll rates, battery and charging flags, optional idle-time and low-battery ranges, and per-zone lighting (supported effects, brightness).
- `DeviceState`: every field optional. Absent means unsupported or unreadable right now.
- `SettingChange`: one write (`dpi`, `dpiStages`, `pollRate`, `brightness`, `effect`, `idleTime`, `lowBatteryThreshold`).

## Capability detection

For each device object (`/org/razer/device/<serial>`) the provider calls D-Bus introspection and records which interfaces and methods exist. Capabilities are derived only from that: DPI exists if the DPI getter/setter pair is present, an effect is offered for a zone only if its `set*` method exists. There are no per-model tables. Where OpenRazer reports no range, `mapping.rs` uses fixed conventions: DPI floor 100 with step 50, at most 5 DPI stages, idle time 60 to 900 s, low-battery threshold 5 to 25 %. Wave direction uses OpenRazer's values (1 right, 2 left). These conventions are not confirmed on hardware.

## Device topology

`connection` comes from the OpenRazer name suffix, for example "(Docked)". For docked devices (`topology.rs`):

- `parent_id` is set when exactly one dock reports the same VID:PID as the docked device (the daemon reports the dock's `1532:00A4` for it).
- The docked device's real PID (for example `00DB`) is read from the dock driver's `paired_pid` sysfs attribute, read-only and with a time limit. It is used only when exactly one docked device and one matching node exist; otherwise the VID:PID is cleared rather than showing the dock's.

`paired_pid` exists only in the patched OpenRazer ([install](install.md#3-docked-mice-and-the-dpi-button-optional-unofficial-patch)). The UI groups children under their parent.

## Events and polling

- **Hotplug.** The OpenRazer watcher subscribes to the daemon's `device_added` and `device_removed` signals. They carry no arguments, so on each signal the provider re-lists devices and diffs against the last list.
- **Daemon lifecycle.** It also watches `NameOwnerChanged` for `org.razer`: when the daemon disappears it emits `Removed` for known devices and `BackendDown`; when it returns, `BackendUp` and a resync. A broken subscription reconnects with a 1 s to 30 s backoff.
- **Full poll, every 30 s** (`poll_states`, `POLL_INTERVAL`). OpenRazer has no change signals. Each device's state is read, and `StateChanged` is emitted only when it differs from the last one seen (the first sighting sets the baseline).
- **DPI poll, every 1 s** (`poll_dpi`, `DPI_POLL_INTERVAL`). Reads only the DPI and stages of one device: the selected, connected device with DPI whose Performance tab is on screen. It is idle for other tabs and views, and while the window is hidden in the tray. A minimized window, or one on a hidden workspace, is not detected. After a failed read it waits 10 s. A full read that happens while a DPI read is in flight wins.
- **Own changes.** When TuxRazer cycles DPI itself ([remapping](remapping.md#the-dpi-button-cobra-hyperspeed)), it re-reads the state and emits `StateChanged` at once.

## Error model

Failures are `TuxError { kind, message, detail }`. `message` is shown to the user; raw daemon output (such as Python tracebacks) goes to `detail`. Kinds: `backendUnavailable`, `permissionDenied`, `unsupported`, `disconnected` (unplugged or asleep; also a device that was seen and then removed), `invalid` (validation failure), `notFound` (an id never seen, or input nodes that cannot be found), `timeout` (including a device that did not acknowledge a command), `io`, `internal`. D-Bus calls time out after 5 s and the connection after 3 s.

`apply_profile` does not stop at the first failure: each failed setting is listed in `ApplyReport.failed`.

## Threading

- `main` starts a tokio runtime with two worker threads. Device, D-Bus, image and file work runs there.
- The Slint event loop runs on the main thread. Only it touches the window.
- Tasks update `AppState` (behind a mutex) and request a render through `slint::invoke_from_event_loop`; requests are coalesced while one is pending. Callbacks on the UI thread render directly.
- The DPI poll gets its target through a `tokio::sync::watch` channel that the renderer updates.

## Window and lifecycle

- **Backend.** winit with the FemtoVG (OpenGL) renderer, falling back to Slint's software renderer. `SLINT_BACKEND` overrides it, for example `SLINT_BACKEND=winit-software`.
- **App id.** `tuxrazer` (Wayland app_id and X11 WM_CLASS), matching `StartupWMClass` in the desktop file.
- **Single instance.** The app takes the session-bus name `io.github.cortinadev.TuxRazer`. A second launch calls `Activate` on the first, which shows its window (focusing is best effort on Wayland), and exits.
- **Tray.** Built only if `org.kde.StatusNotifierWatcher` has an owner (2 s timeout); menu: Show/Hide and Quit. With a tray, closing the window hides it; without one, closing quits so the app cannot become unreachable.
- **Root.** The binary refuses to run as root.

## Remapping

```mermaid
flowchart LR
    UI["Buttons tab"] --> S["RemapService"]
    S --> Store[("tuxrazer/remaps/*.json")]
    S --> Sys[("/sys: evdev capabilities")]
    S --> Preset[("input-remapper-2/presets")]
    S -->|"set_config_dir, start_injecting,<br/>get_state, stop_injecting"| IR["inputremapper.Control"]
    IR --> Dev["grabbed device → uinput"]
    S -->|"setDeviceMode (DPI button only)"| OR["OpenRazer daemon"]
```

`devices.rs` maps a TuxRazer device (its dock, if docked) to its evdev nodes and input-remapper's device group, and reproduces input-remapper's `origin_hash` from sysfs. `compile.rs` emits one mapping per node that advertises an input. The preset format and D-Bus subset follow input-remapper 2.2.1 (see [research](research.md)); `install.rs` detects the `gesture()` patch by its installed file. Behaviour and limits are in [remapping](remapping.md).

## Profiles

These are settings profiles; remap profiles are separate (`tuxrazer/remaps/`).

One JSON file each in `$XDG_CONFIG_HOME/tuxrazer/profiles/` (falling back to `~/.config`), with `schemaVersion` 1. A migration hook exists but no migrations are needed yet; files from a newer version are rejected. Limits: 1 MiB per file, 128-character names, 256 settings. Ids are `[A-Za-z0-9_-]`, 1 to 64 characters, so they cannot form paths. Unreadable files are skipped with a warning.

A profile holds the desired settings and the device it targets (serial, falling back to VID:PID model). `apply_profile` writes only the settings that differ from the current state (brightness compared with a 0.5 tolerance). `profile_from_device` builds a profile from the current state without saving it.

## Lighting: All LEDs and zone overrides

On multi-zone devices a write to the `main` zone ("All LEDs") repaints every LED while the daemon keeps reporting the other zones' old effects. So All LEDs is the primary zone, and each covered zone either follows it (the default, "Same as All LEDs") or keeps its own settings. After a successful All LEDs write, the UI re-applies each custom zone's own effect, then brightness, in zone order.

`$XDG_CONFIG_HOME/tuxrazer/lighting.json` stores, per device id, which zones follow All LEDs and the settings of those that do not (`schemaVersion` 1, at most 256 KiB, validated by `lighting::check_device_prefs`). Nothing is written to a device on startup.

`apply_profile` writes `main` lighting before the zones it covers, and when it writes `main` it also writes those zones' lighting settings, even ones reported as current (`profiles::plan_apply`). `profile_from_device` captures a custom zone's stored settings, and `main`'s values for a following zone that `main` repainted (`profiles::profile_settings`).

## Product images

TuxRazer bundles no vendor images. The OpenRazer daemon reports each device's official image URL (`razer.device.misc.getDeviceImage`); with the user's consent, `crates/tuxrazer-app/src/images.rs` downloads that image once and caches it.

The choice is **off by default** and asked once with an inline prompt on a device page with an image (Show / Not now); it can be changed under Diagnostics → Product images. It is stored in `$XDG_CONFIG_HOME/tuxrazer/images.json`. While it is off, TuxRazer makes no network request and draws its own line art.

Rules: only `https://dl.razerzone.com/` and `https://assets.razerzone.com/` URLs coming from the daemon (no port, user info or redirects); at most 2 MB within 15 s; only PNG, JPEG or WebP, checked by `Content-Type` and magic bytes; a generic `TuxRazer/<version>` User-Agent. HTTP is `ureq` over rustls. Images are cached in `$XDG_CACHE_HOME/tuxrazer/images/<sha256(url)>.<ext>`. A failed download is not retried until the next start or until images are turned on again.

The photo appears in the device header and the Lighting tab. Calibrations in `crates/tuxrazer-gui/src/art.rs`, keyed by image URL, let the Lighting tab tint individual zones on the photo and let the Buttons diagram place its callouts; without a matching calibration the Buttons diagram keeps the line art.

## Security boundaries

- **No root.** The app never runs privileged, never asks for elevation and refuses to start as root. Device access goes through the user's membership of the OpenRazer group. Remapping is delegated to input-remapper's root service, whose default D-Bus policy is permissive; diagnostics warn and offer a hardening drop-in as text ([remapping](remapping.md#security-hardening-recommended)).
- **Fixes are never executed.** Diagnostics return `FixHint { summary, commands, requires_root }` text that the UI can copy. Probes are read-only and do not activate the daemon.
- **Validation in `tuxrazer-core`.** Device and profile ids are charset- and length-checked; `validate_change` checks every write against the device's capabilities. Providers re-check defensively. Files read from disk are size- and schema-checked.
- **No telemetry.** The only network access is the opt-in product image download above.

## Licensing of the UI toolkit

Slint is used under GPL-3.0-only (see `packaging/deny.toml` and [NOTICE](../NOTICE)), so `tuxrazer` binaries are distributed under GPLv3.
