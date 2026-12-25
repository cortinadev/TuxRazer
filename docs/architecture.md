# Architecture

TuxRazer is a Tauri 2 app. A Rust core talks to the OpenRazer daemon over the D-Bus session bus; a React/TypeScript UI renders what the core reports. No code in TuxRazer drives hardware directly.

## Components

```mermaid
flowchart LR
    UI["React UI<br/>ui/src"] <-->|"invoke commands<br/>listen tuxrazer://device-event"| Tauri["Tauri app<br/>src-tauri"]
    Tauri --> Core["AppCore + tuxrazer-core<br/>validation, profiles, contract"]
    Core --> Trait{{"DeviceProvider trait"}}
    Trait --> OR["tuxrazer-openrazer<br/>zbus client"]
    Trait --> Mock["tuxrazer-mock<br/>in-memory fixtures"]
    OR <-->|"session bus: org.razer"| Daemon[("OpenRazer daemon")]
    Tauri --> Diag["tuxrazer-diag<br/>read-only checks"]
    Diag -. "reads system state" .-> Sys[("D-Bus, /sys, /proc, udev, groups")]
    Core --> Disk[("profiles JSON<br/>XDG config dir")]
```

In a plain browser (`pnpm -C ui dev`) the UI uses its own in-memory TypeScript mock (`ui/src/api/mock.ts`) instead of Tauri. `?mock=1` forces it inside the Tauri webview too.

## Crates and directories

| Path | Responsibility |
|---|---|
| `crates/tuxrazer-core` | Data contract (`types.rs`), `DeviceProvider` trait, IPC names (`ipc.rs`), input validation (`validate.rs`), profile storage and diffing (`profiles.rs`). No I/O to devices. Exports TypeScript types via ts-rs. |
| `crates/tuxrazer-openrazer` | `OpenRazerProvider`: zbus client for `org.razer`, introspection-based capability mapping (`mapping.rs`), hotplug watcher. |
| `crates/tuxrazer-mock` | `MockProvider` with fixtures for Huntsman V2 TKL, Mouse Dock Pro and Cobra HyperSpeed, plus test hooks. |
| `crates/tuxrazer-diag` | Diagnostics: probes the system (`SystemProbe` trait, real and fake) and builds a `DiagnosticReport` with per-distro `FixHint`s. Never writes or escalates. |
| `src-tauri` | Tauri shell: `core.rs` (`AppCore`, testable without Tauri), `commands.rs` (thin wrappers), `tray.rs`, background tasks in `lib.rs`. |
| `ui` | React 19 + Vite UI: Devices, Profiles and Diagnostics views, capability-driven cards, API layer with Tauri and mock implementations. |

## Data contract

All types are in `crates/tuxrazer-core/src/types.rs`; JSON is camelCase and enums with data use a `{"kind": ...}` tag. Summary:

- `Device`: id (the OpenRazer serial), name, `DeviceKind`, optional `VidPid` and firmware, backend name, `Capabilities`.
- `Capabilities`: optional DPI (min, max, step, separate X/Y, max stages), poll rates, battery and charging flags, optional idle-time and low-battery ranges, and per-zone lighting (supported effects, brightness).
- `DeviceState`: every field optional (DPI, DPI stages, poll rate, battery, idle time, low-battery threshold, per-zone brightness and effect). Absent means unsupported or unreadable right now.
- `SettingChange`: one write (`dpi`, `dpiStages`, `pollRate`, `brightness`, `effect`, `idleTime`, `lowBatteryThreshold`).
- `Effect`: none, static, spectrum, wave, breath (single/dual/random), reactive, starlight (single/dual/random).
- `Profile` (schema version 1), `ApplyReport` (applied / unchanged / failed), `DeviceEvent`, `BackendStatus`, `TuxError`, `DiagnosticReport`.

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

Event `tuxrazer://device-event` carries a `DeviceEvent`: `added`, `removed`, `stateChanged`, `backendDown`, `backendUp`. Backend selection: env `TUXRAZER_PROVIDER` = `openrazer` (default) or `mock`, case-insensitive.

### TypeScript bindings

ts-rs generates `ui/src/bindings/*.ts` from the Rust types. `.cargo/config.toml` sets `TS_RS_EXPORT_DIR`, and `cargo test -p tuxrazer-core` regenerates them. The `bindings-drift` CI job runs that test and fails if `git diff` shows changes under `ui/src/bindings`, so Rust type changes must be committed together with their regenerated bindings.

## Capability detection

For each device object (`/org/razer/device/<serial>`) the provider calls D-Bus introspection and records which interfaces and methods exist. Capabilities are derived only from that: for example DPI exists if the DPI getter/setter pair is present, an effect is offered for a zone only if its `set*` method exists. There are no per-model tables. Where OpenRazer does not report a range, the mapping uses fixed conventions (`mapping.rs`): DPI floor 100 with step 50, at most 5 DPI stages, idle time 60 to 900 s, low-battery threshold 5 to 25 %. Wave direction uses OpenRazer's values (1 right, 2 left). These conventions are not yet confirmed on hardware.

## Error model

Every failure crosses the boundary as `TuxError { kind, message, detail }`. `message` is user-presentable; raw daemon output (such as Python tracebacks) goes to `detail`. Kinds: `backendUnavailable` (daemon not on the bus), `permissionDenied`, `unsupported`, `disconnected` (device unplugged or asleep; also returned for a device that was seen and has since been removed), `invalid` (validation failure), `notFound` (only for an id that was never seen), `timeout`, `io`, `internal`. D-Bus calls time out after 5 s and the connection after 3 s.

## Event flow

1. **Hotplug.** The OpenRazer watcher subscribes to the daemon's `device_added` and `device_removed` signals. They carry no arguments, so on each signal the provider re-lists devices and diffs against the last list to emit `Added`/`Removed`.
2. **Daemon lifecycle.** It also watches `NameOwnerChanged` for `org.razer`: when the daemon disappears it emits `Removed` for known devices and `BackendDown`; when it returns, `BackendUp` and a resync. If a subscription breaks, it reconnects with a 1 s to 30 s backoff.
3. **Polling.** OpenRazer has no change signals, so the app layer runs a read-only poller every 30 s. It reads each device's state and emits `StateChanged` only when the state differs from the last one seen (the first sighting only sets the baseline).
4. **Apply.** `apply_setting` validates, writes, re-reads and returns the fresh state. `apply_profile` emits a `StateChanged` when it wrote anything.

The provider does not poll; polling is an app-layer concern (`provider.rs`).

## Profiles

Profiles are one JSON file each in `$XDG_CONFIG_HOME/tuxrazer/profiles/` (falling back to `~/.config`), with a `schemaVersion` (currently 1). A migration hook exists but no migrations are needed yet; files from a newer version are rejected as unsupported. Limits: 1 MiB per file, 128-character names, 256 settings. Ids are `[A-Za-z0-9_-]`, 1 to 64 characters, so they cannot form paths. Unreadable files are skipped with a warning rather than failing the list.

A profile holds the desired settings and the device it targets (serial, falling back to VID:PID model). **Diff-apply:** `apply_profile` reads the device's current state and splits the profile's settings into those that must be written and those already in effect (`unchanged`, brightness compared with a 0.5 tolerance). Only the first group is written, each one validated first. Failures are reported per setting in `ApplyReport.failed` without aborting the rest. `profile_from_device` builds a profile from the current state without saving it.

## Security model

- **No root.** The app never runs privileged and never asks for elevation. Device access goes through the user's membership of the OpenRazer group.
- **Fixes are never executed.** Diagnostics only return `FixHint { summary, commands, requiresRoot }` text; the UI offers to copy it. Probes are read-only and do not activate the daemon.
- **Input validation.** Device and profile ids are charset- and length-checked; `validate_change` checks every write against the device's capabilities (DPI range and X/Y support, poll rate in the supported list, brightness 0 to 100 and finite, effect supported for the zone, effect speed ranges, idle/battery ranges). Providers also re-check defensively.
- **Webview hardening.** Strict CSP in `tauri.conf.json` (`default-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`, `form-action 'none'`, connections only to `self` and the Tauri IPC) and `freezePrototype`.
- **Least-privilege capabilities.** The main window gets only `core:event:allow-listen` and `core:event:allow-unlisten`. App commands are registered by the app itself.
- **No telemetry**, and the app has no network client of its own.

## Tray

At startup `tray.rs` asks the session bus whether `org.kde.StatusNotifierWatcher` has an owner (2 s timeout). Only if it does is the tray icon built (menu: Show/Hide, Quit); the build is also guarded against libappindicator failing to load. With a tray, closing the window hides it; without one, closing the window quits so the app cannot become unreachable.
