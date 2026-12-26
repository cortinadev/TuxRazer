# Architecture

TuxRazer is a Tauri 2 app. A Rust core talks to the OpenRazer daemon over the D-Bus session bus; a React/TypeScript UI renders what the core reports. No code in TuxRazer drives hardware directly. Button and key remapping goes through input-remapper's root service on the system bus.

## Components

```mermaid
flowchart LR
    UI["React UI<br/>ui/src"] <-->|"invoke commands<br/>listen tuxrazer://device-event"| Tauri["Tauri app<br/>src-tauri"]
    Tauri --> Core["AppCore + tuxrazer-core<br/>validation, profiles, contract"]
    Core --> Trait{{"DeviceProvider trait"}}
    Trait --> OR["tuxrazer-openrazer<br/>zbus client"]
    Trait --> Mock["tuxrazer-mock<br/>in-memory fixtures"]
    OR <-->|"session bus: org.razer"| Daemon[("OpenRazer daemon")]
    OR -. "read paired_pid" .-> Sys
    Core --> Remap["tuxrazer-remap<br/>presets, device mapping"]
    Remap <-->|"system bus: inputremapper.Control"| IR[("input-remapper service (root)")]
    Remap -. "reads evdev capabilities" .-> Sys
    Remap --> RemapDisk[("remap profiles and<br/>input-remapper presets")]
    Tauri --> Diag["tuxrazer-diag<br/>read-only checks"]
    Diag -. "reads system state" .-> Sys[("D-Bus, /sys, /proc, udev, groups")]
    Core --> Disk[("profiles JSON<br/>XDG config dir")]
```

In a plain browser (`pnpm -C ui dev`) the UI uses its own in-memory TypeScript mock (`ui/src/api/mock.ts`) instead of Tauri. `?mock=1` forces it inside the Tauri webview too.

## Crates and directories

| Path | Responsibility |
|---|---|
| `crates/tuxrazer-core` | Data contract (`types.rs`, `remap.rs`), `DeviceProvider` trait, IPC names (`ipc.rs`), input validation (`validate.rs`), profile storage and diffing (`profiles.rs`). No I/O to devices. Exports TypeScript types via ts-rs. |
| `crates/tuxrazer-openrazer` | `OpenRazerProvider`: zbus client for `org.razer`, introspection-based capability mapping (`mapping.rs`), hotplug watcher, device topology (`topology.rs`). |
| `crates/tuxrazer-remap` | Remap profile store and validation, sysfs input discovery, preset compiler, input-remapper D-Bus client (`RemapService`). |
| `crates/tuxrazer-mock` | `MockProvider` with fixtures for Huntsman V2 TKL, Mouse Dock Pro and Cobra HyperSpeed, plus test hooks. |
| `crates/tuxrazer-diag` | Diagnostics: probes the system (`SystemProbe` trait, real and fake) and builds a `DiagnosticReport` with per-distro `FixHint`s. Never writes or escalates. |
| `crates/tuxrazer-app` | UI-agnostic app layer: `core.rs` (`AppCore`), `images.rs` (opt-in product images), `dpi_cycle.rs`, and the background tasks `forward_events` / `poll_states`, which hand `DeviceEvent`s to a callback. |
| `crates/tuxrazer-gui` | Native UI in Slint (binary `tuxrazer-gui`), in progress; see [Native UI](#native-ui-slint). |
| `src-tauri` | Tauri shell over `tuxrazer-app`: `commands.rs` (thin wrappers), `tray.rs`, and `lib.rs`, which forwards app events to the webview. |
| `ui` | React 19 + Vite UI: Devices, Profiles and Diagnostics views, capability-driven cards, API layer with Tauri and mock implementations. |

## Data contract

All types are in `crates/tuxrazer-core/src/types.rs`; JSON is camelCase and enums with data use a `{"kind": ...}` tag. Summary:

- `Device`: id (the OpenRazer serial), name, `DeviceKind`, optional `VidPid` and firmware, backend name, `Capabilities`, `connection` (`wired`, `wireless`, `docked`, `bluetooth`, `unknown`) and optional `parentId`.
- `Capabilities`: optional DPI (min, max, step, separate X/Y, max stages), poll rates, battery and charging flags, optional idle-time and low-battery ranges, and per-zone lighting (supported effects, brightness).
- `DeviceState`: every field optional (DPI, DPI stages, poll rate, battery, idle time, low-battery threshold, per-zone brightness and effect). Absent means unsupported or unreadable right now.
- `SettingChange`: one write (`dpi`, `dpiStages`, `pollRate`, `brightness`, `effect`, `idleTime`, `lowBatteryThreshold`).
- `Effect`: none, static, spectrum, wave, breath (single/dual/random), reactive, starlight (single/dual/random).
- `Profile` (schema version 1), `ApplyReport` (applied / unchanged / failed), `DeviceEvent`, `BackendStatus`, `TuxError`, `DiagnosticReport`.
- Remapping (`remap.rs`): `RemapProfile` (schema version 1) of `Binding { input, action }`, where `RemapAction` is `keys`, `macro`, `disable` or `gesture`; `RemapInput`, `RemapStatus`, `DeviceRemapState`. Inputs and outputs are Linux evdev names (`BTN_SIDE`, `KEY_LEFTCTRL`).

## IPC

Commands (from `crates/tuxrazer-core/src/ipc.rs`; every command rejects with a serialized `TuxError`):

| command | args | returns |
|---|---|---|
| `backend_status` | none | `BackendStatus` |
| `list_devices` | none | `Device[]` |
| `device_state` | `{ id: string }` | `DeviceState` |
| `apply_setting` | `{ id: string, change: SettingChange }` | `DeviceState` (re-read) |
| `run_diagnostics` | none | `DiagnosticReport` |
| `list_profiles` | none | `Profile[]` |
| `save_profile` | `{ profile: Profile }` | `Profile` |
| `delete_profile` | `{ id: string }` | `null` |
| `apply_profile` | `{ profileId: string, deviceId: string }` | `ApplyReport` |
| `profile_from_device` | `{ deviceId: string, name: string }` | `Profile` (not saved) |
| `remap_status` | none | `RemapStatus` |
| `device_remap_state` | `{ deviceId: string }` | `DeviceRemapState` |
| `list_remap_profiles` | `{ deviceId: string \| null }` | `RemapProfile[]` |
| `save_remap_profile` | `{ profile: RemapProfile }` | `RemapProfile` |
| `delete_remap_profile` | `{ id: string }` | `null` |
| `apply_remap_profile` | `{ id: string }` | `DeviceRemapState` |
| `stop_remap` | `{ deviceId: string }` | `DeviceRemapState` |
| `device_image` | `{ deviceId: string }` | `DeviceImage \| null` |
| `image_prefs` | none | `ImagePrefs` |
| `set_image_prefs` | `{ enabled: boolean }` | `ImagePrefs` |

Event `tuxrazer://device-event` carries a `DeviceEvent`: `added`, `removed`, `stateChanged`, `backendDown`, `backendUp`. Backend selection: env `TUXRAZER_PROVIDER` = `openrazer` (default) or `mock`, case-insensitive.

### TypeScript bindings

ts-rs generates `ui/src/bindings/*.ts` from the Rust types. `.cargo/config.toml` sets `TS_RS_EXPORT_DIR`, and `cargo test -p tuxrazer-core` regenerates them. The `bindings-drift` CI job runs that test and fails if `git diff` shows changes under `ui/src/bindings`, so Rust type changes must be committed together with their regenerated bindings.

## Capability detection

For each device object (`/org/razer/device/<serial>`) the provider calls D-Bus introspection and records which interfaces and methods exist. Capabilities are derived only from that: for example DPI exists if the DPI getter/setter pair is present, an effect is offered for a zone only if its `set*` method exists. There are no per-model tables. Where OpenRazer does not report a range, the mapping uses fixed conventions (`mapping.rs`): DPI floor 100 with step 50, at most 5 DPI stages, idle time 60 to 900 s, low-battery threshold 5 to 25 %. Wave direction uses OpenRazer's values (1 right, 2 left). These conventions are not yet confirmed on hardware.

## Device topology

`connection` comes from the OpenRazer name suffix, for example "(Docked)". For docked devices (`topology.rs`):

- `parentId` is set when exactly one dock reports the same VID:PID as the docked device (the daemon reports the dock's `1532:00A4` for it).
- The docked device's real PID (for example `00DB`) is read from the dock driver's `paired_pid` sysfs attribute, read-only and with a time limit. It is used only when exactly one docked device and one matching node exist; otherwise `vidPid` is cleared rather than showing the dock's.

`paired_pid` exists only in the patched OpenRazer ([install](install.md#3-docked-mice-optional-unofficial-patch)). The UI groups children under their parent and shows the connection.

## Remapping

```mermaid
flowchart LR
    UI["Buttons section"] --> S["RemapService"]
    S --> Store[("tuxrazer/remaps/*.json")]
    S --> Sys[("/sys: evdev capabilities")]
    S --> Preset[("input-remapper-2/presets")]
    S -->|"set_config_dir, start_injecting,<br/>get_state, stop_injecting"| IR["inputremapper.Control"]
    IR --> Dev["grabbed device → uinput"]
```

`devices.rs` maps a TuxRazer device (its dock, if docked) to its evdev nodes and to input-remapper's device group, and reproduces input-remapper's `origin_hash` from sysfs. `compile.rs` emits one mapping per node that advertises an input. The preset format and D-Bus subset follow input-remapper 2.2.1 (see [research](research.md)); `install.rs` detects the `gesture()` patch by its installed file. Behaviour and limits are in [remapping](remapping.md).

## Error model

Every failure crosses the boundary as `TuxError { kind, message, detail }`. `message` is user-presentable; raw daemon output (such as Python tracebacks) goes to `detail`. Kinds: `backendUnavailable` (daemon not on the bus), `permissionDenied`, `unsupported`, `disconnected` (device unplugged or asleep; also returned for a device that was seen and has since been removed), `invalid` (validation failure), `notFound` (for an id that was never seen, or input nodes that cannot be found), `timeout` (including a device that did not acknowledge a command), `io`, `internal`. D-Bus calls time out after 5 s and the connection after 3 s.

## Event flow

1. **Hotplug.** The OpenRazer watcher subscribes to the daemon's `device_added` and `device_removed` signals. They carry no arguments, so on each signal the provider re-lists devices and diffs against the last list to emit `Added`/`Removed`.
2. **Daemon lifecycle.** It also watches `NameOwnerChanged` for `org.razer`: when the daemon disappears it emits `Removed` for known devices and `BackendDown`; when it returns, `BackendUp` and a resync. If a subscription breaks, it reconnects with a 1 s to 30 s backoff.
3. **Polling.** OpenRazer has no change signals, so the app layer runs a read-only poller every 30 s. It reads each device's state and emits `StateChanged` only when the state differs from the last one seen (the first sighting only sets the baseline).
4. **Apply.** `apply_setting` validates, writes, re-reads and returns the fresh state. `apply_profile` emits a `StateChanged` when it wrote anything.

The provider does not poll; polling is an app-layer concern (`provider.rs`).

## Profiles

These are settings profiles; remap profiles are separate (`tuxrazer/remaps/`).

Profiles are one JSON file each in `$XDG_CONFIG_HOME/tuxrazer/profiles/` (falling back to `~/.config`), with a `schemaVersion` (currently 1). A migration hook exists but no migrations are needed yet; files from a newer version are rejected as unsupported. Limits: 1 MiB per file, 128-character names, 256 settings. Ids are `[A-Za-z0-9_-]`, 1 to 64 characters, so they cannot form paths. Unreadable files are skipped with a warning rather than failing the list.

A profile holds the desired settings and the device it targets (serial, falling back to VID:PID model). **Diff-apply:** `apply_profile` reads the device's current state and splits the profile's settings into those that must be written and those already in effect (`unchanged`, brightness compared with a 0.5 tolerance). Only the first group is written, each one validated first. Failures are reported per setting in `ApplyReport.failed` without aborting the rest. `profile_from_device` builds a profile from the current state without saving it.

**All LEDs ordering.** On multi-zone devices a write to `main` repaints every LED while the daemon keeps reporting the other zones' old effects. `apply_profile` therefore writes `main` lighting before the zones it covers, and when it writes `main` it also writes those zones' lighting settings, even ones the daemon reports as current (`profiles::plan_apply`). `profile_from_device` captures a covered zone with its stored own settings if it has an override, with `main`'s values if it follows All LEDs and `main` was written since, and otherwise as reported (`profiles::profile_settings`).

## Lighting overrides

`$XDG_CONFIG_HOME/tuxrazer/lighting.json` holds, per device id, which covered zones follow All LEDs and the own effect and brightness of those that do not (`schemaVersion` 1, at most 256 KiB, input validated by `lighting::check_device_prefs`). The `lighting_prefs` and `save_lighting_prefs` commands only read and write this file; nothing is written to a device on startup. The UI orchestrates the writes: after a successful All LEDs write it re-applies each custom zone's own effect, then brightness, through `apply_setting`, in zone order.

## Product images

TuxRazer bundles no vendor images. The OpenRazer daemon reports each device's official image URL (`razer.device.misc.getDeviceImage`); with the user's consent, `crates/tuxrazer-app/src/images.rs` downloads that image once and caches it. The choice is **off by default** and asked once with an inline prompt on the first device page that has an image (Show / Not now); it can be changed later under Diagnostics → Product images. It is stored in `$XDG_CONFIG_HOME/tuxrazer/images.json`. While it is off, the app makes no network request at all and shows its own line-art.

Rules for the download: only `https://dl.razerzone.com/` and `https://assets.razerzone.com/` URLs coming from the daemon (no port, user info or redirects); at most 2 MB within 15 s; only PNG, JPEG or WebP, checked by `Content-Type` and by magic bytes; a generic `TuxRazer/<version>` User-Agent and no other identifying data. HTTP is `ureq` over rustls (ring provider, Mozilla roots). Images are cached in `$XDG_CACHE_HOME/tuxrazer/images/<sha256(url)>.<ext>` and reach the webview as `data:` URIs, which the CSP already allows (`img-src 'self' data:`), so no external host is added to the CSP. A failed download is not retried until the next start or until images are turned on again.

The Buttons diagram uses the photo only when `PHOTO_CALIBRATIONS` in `ui/src/lib/mouseLayout.ts` has button positions for that exact image URL (currently the Cobra HyperSpeed, which reports the same URL docked); other photos appear in the device header only. The Lighting tab keeps the line-art, since only it can show zone colours.

## Security model

- **No root.** The app never runs privileged and never asks for elevation. Remapping delegates to input-remapper's root service, whose default D-Bus policy is permissive; diagnostics warn and offer a hardening drop-in as text ([remapping](remapping.md#security-hardening-recommended)). Device access goes through the user's membership of the OpenRazer group.
- **Fixes are never executed.** Diagnostics only return `FixHint { summary, commands, requiresRoot }` text; the UI offers to copy it. Probes are read-only and do not activate the daemon.
- **Input validation.** Device and profile ids are charset- and length-checked; `validate_change` checks every write against the device's capabilities (DPI range and X/Y support, poll rate in the supported list, brightness 0 to 100 and finite, effect supported for the zone, effect speed ranges, idle/battery ranges). Providers also re-check defensively.
- **Webview hardening.** Strict CSP in `tauri.conf.json` (`default-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`, `form-action 'none'`, connections only to `self` and the Tauri IPC) and `freezePrototype`.
- **Least-privilege capabilities.** The main window gets only `core:event:allow-listen` and `core:event:allow-unlisten`. App commands are registered by the app itself.
- **No telemetry.** The only network access is the opt-in product image download described in [Product images](#product-images); it is off by default.

## Tray

At startup `tray.rs` asks the session bus whether `org.kde.StatusNotifierWatcher` has an owner (2 s timeout). Only if it does is the tray icon built (menu: Show/Hide, Quit); the build is also guarded against libappindicator failing to load. With a tray, closing the window hides it; without one, closing the window quits so the app cannot become unreachable.

## Native UI (Slint)

`crates/tuxrazer-gui` replaces the webview with a native Slint window that calls `tuxrazer-app` directly, with no IPC. It is being built in phases; until it reaches parity the Tauri app stays the shipped `tuxrazer` binary.

- `ui/*.slint`: the window. `tokens.slint` mirrors `ui/src/styles/tokens.css`.
- `state.rs`: UI state and transitions, ported from `appStore.ts`. `forms.rs`: card drafts (DPI, polling rate, power). `view.rs`: state to Slint structs. All three are pure and unit-tested.
- `controller.rs`: device I/O runs on a tokio runtime; tasks update the shared state and ask the UI thread to render through `slint::invoke_from_event_loop`.
- Backend: winit with FemtoVG, falling back to the software renderer; `SLINT_BACKEND` overrides it. `TUXRAZER_PROVIDER=mock` works as in the Tauri app.
- Slint is used under GPL-3.0-only (see `packaging/deny.toml`), so `tuxrazer-gui` builds are distributed under GPLv3.
