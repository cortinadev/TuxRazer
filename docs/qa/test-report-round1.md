# QA test report, round 1

Plain notes for the Docs agent. Branch `test/qa-round1`. Date: 2026-12-26.
Test machine: CachyOS (Arch family), kernel 7.4.0-rc7, Hyprland (Wayland), OpenRazer daemon 3.12.4.

## 1. Tests added

| Area | File | Tests | Notes |
|---|---|---|---|
| Contract / serde | `crates/tuxrazer-core/tests/contract_serde.rs` | 9 | Round-trip of every IPC type, camelCase keys checked recursively, `kind` tags, exact wire shape of some variants, snake_case input rejected |
| Validation | `crates/tuxrazer-core/tests/validate_edges.rs` | 8 | DPI 0 / min-1 / max+1 / `u32::MAX`, stage count and active index, brightness NaN / ±inf / -0.0 / 100.0001, unsupported zone or effect, speed bounds, ids |
| Profiles | `crates/tuxrazer-core/tests/profiles_store.rs` | 14 | Path traversal ids, unicode, corrupt and foreign files skipped, newer `schemaVersion` rejected, atomic write (no temp leftovers, failed write keeps old file), upsert keeps `createdAt`, `diff` writes nothing when the state matches |
| Mock provider | `crates/tuxrazer-mock/tests/mock_behaviour.rs` | 11 (1 ignored as BUG) | Events on connect, disconnect and backend toggle; lagged consumers; backend down blocks writes; 200 concurrent applies on 8 threads; concurrent hotplug |
| OpenRazer provider | `crates/tuxrazer-openrazer/tests/fake_daemon.rs` + `tests/support/mod.rs` | 15 (1 ignored as BUG) | Fake `org.razer` service on a private `dbus-daemon` (details in section 2) |
| App core | `src-tauri/tests/app_core.rs` | 7 | `apply_profile` partial failures, backend down, wrong-device profile, snapshot then re-apply writes nothing, poller across outages, `select_provider` |
| UI | `ui/src/qa.round1.test.tsx` | 16 (2 `it.fails` as BUG) | Apply dedupe, Revert, disconnect during a pending write, BackendDown during load, profile apply report, keyboard-only flow, tracebacks hidden |
| Hardware | `crates/tuxrazer-openrazer/examples/hw_validate.rs` | example | Read-only listing, reversible writes on the Huntsman V2 TKL, daemon restart watch |

Total: 80 new tests. 76 pass and 4 document bugs: 2 Rust tests are `#[ignore = "BUG: ..."]` and 2 UI tests are `it.fails`. The UI suite now has 77 passing tests and 2 expected failures.

Commands checked as green: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, and `pnpm -C ui test`, `lint`, `typecheck` and `format:check`.

## 2. OpenRazer fake daemon

- `tests/support/mod.rs` starts `dbus-daemon --config-file=<tmp> --nofork --print-address=1`. The config has no `<servicedir>` entries, so nothing can be D-Bus activated, and the real `org.razer.service` can never start on the private bus.
- The fake service owns `org.razer` and answers raw method calls. It answers `Introspect` with the real fixtures `huntsman_v2_tkl.introspect.xml` and `mouse_dock_pro.introspect.xml`, plus a synthetic mouse built from research §3.5. It records every call with its body, can inject a D-Bus error name or a delay per method, and emits `device_added` and `device_removed`.
- The provider has no connection-injection seam, so each test sets `DBUS_SESSION_BUS_ADDRESS` to its own private bus. Tests run one at a time through a mutex, each on its own Tokio runtime.
- If `dbus-daemon` is missing, the tests print `SKIP` and pass without running. They never fall back to the user's bus. This was checked by running the test binary with an empty `PATH`. The ubuntu-24.04 runners ship `dbus-daemon`.
- What is covered:
  - Enumeration and capability mapping, including daemon order, cache reuse and read-only enumeration.
  - Bad serials skipped and never used as object paths.
  - All reads, including `getDPIStages` in both the `ya(qq)` and `(ya(qq))` reply forms.
  - Writes: method name, interface, path, argument values and wire signature for 17 changes.
  - Invalid or unsupported writes never reach the bus.
  - Error mapping for 9 D-Bus error names. Tracebacks never appear in `message`, the raw text stays in `detail`, and `detail` is truncated to 4 KiB.
  - Read failures: best effort, all-failed surfaces the error, and `TimeoutError` stops reading after one call.
  - Daemon absent then started.
  - Slow reply.
  - `device_added` and `device_removed`.
  - NameOwnerChanged giving BackendDown then BackendUp with re-enumeration.
  - Clones share one watcher.
  - Stale cache after an unplug.

## 3. Bugs found

Ranked by impact. Each one has a test that fails today and is marked as ignored or `it.fails`.

1. **Slow daemon reply is reported as "Cannot connect to the D-Bus session bus" and drops the connection.** Owner: backend.
   - `crates/tuxrazer-openrazer/src/lib.rs:104` sets zbus `method_timeout(CALL_TIMEOUT)`, and line 138 wraps the call in `tokio::time::timeout(CALL_TIMEOUT)`. Both are 5 s, and zbus fires first with `Error::InputOutput(TimedOut)`.
   - Line 140 then drops the connection, and `mapping.rs:570` maps the error to `BackendUnavailable`.
   - Repro: `fake_daemon.rs::slow_reply_is_reported_as_timeout`, run with `--ignored`. A reply delayed by 8 s gives `TuxError { kind: BackendUnavailable, message: "Cannot connect to the D-Bus session bus", detail: "I/O error: timed out" }`.
   - Suggested fix: map `InputOutput` with `io::ErrorKind::TimedOut` to `Timeout` and don't drop the connection for it, or drop zbus's `method_timeout` and rely on the outer timeout only.
   - The provider recovers on the next call; covered by `slow_reply_is_cut_off_and_provider_recovers`.
2. **A device removed while a write is in flight comes back as "connected".** Owner: frontend.
   - `ui/src/store/appStore.ts:179` sets `connected: true` on every successful write.
   - Repro: start an Apply that stays pending, send a `removed` event, then let the write succeed. The "Device disconnected" overlay disappears.
   - Test: `ui/src/qa.round1.test.tsx:220`.
   - Suggested fix: leave reconnection to the `added` event and the state re-read.
3. **Providers disagree on the error for an unplugged device.** Owner: backend.
   - The mock returns `NotFound` (`crates/tuxrazer-mock/src/lib.rs:143`).
   - The OpenRazer provider returns `Disconnected` (UnknownObject) while its cache still holds the device, then `NotFound` after a refresh (`fake_daemon.rs::stale_cache_after_unplug`).
   - The contract describes `Disconnected` as "device disappeared".
   - Repro: `mock_behaviour.rs::apply_to_disconnected_device_returns_disconnected`, run with `--ignored`.
   - Suggested fix: pick one kind for "was here, now gone" and use it in both providers.
4. **A plain-string rejection is shown verbatim.** Owner: frontend.
   - In `ui/src/api/errors.ts:57`, a non-JSON string becomes the user-facing `message`, so a forwarded traceback would be displayed as is.
   - Tauri's own errors, such as invalid arguments, arrive as strings.
   - Test: `ui/src/qa.round1.test.tsx:421`.
   - Suggested fix: show a generic message and put the string in `detail`.
5. **Testability: no way to point `OpenRazerProvider` at another bus.** Owner: backend.
   - `crates/tuxrazer-openrazer/src/lib.rs:103` hard-codes `zbus::connection::Builder::session()`.
   - The `DBUS_SESSION_BUS_ADDRESS` workaround works, but it forces tests to run one at a time.
   - Minimal seam: `OpenRazerProvider::with_address(addr: &str)`, or `with_connection(conn: zbus::Connection)` that pre-fills `Shared::conn`.

Informational, not bugs:

- On app start each device is introspected and read twice. The UI's `list_devices` and the watcher's seeding `refresh()` run at the same time, before the cache is filled. Observed with `busctl monitor` as 4 `Introspect` calls for 2 devices.
- A NaN brightness cannot cross the JSON boundary, because serde_json writes it as `null`. Covered by `contract_serde.rs::nan_brightness_does_not_survive_json`.
- `-0.0` brightness is accepted as valid.
- A new profile keeps a client-supplied `createdAt` without checking that it is RFC 3339.
- `select_provider` is case-sensitive: `TUXRAZER_PROVIDER=MOCK` selects openrazer.

## 4. Physical hardware validation

Devices: Razer Huntsman V2 Tenkeyless (1532:026B, firmware v1.0) and Razer Mouse Dock Pro (1532:00A4, firmware v2.1). Serials are redacted here; they start with `PM2`.

Read-only results (`cargo run -p tuxrazer-openrazer --example hw_validate`):

| Device | Capabilities reported | State read |
|---|---|---|
| Huntsman V2 TKL | Poll rates 125–8000 (7 values); main zone with all 11 effects and brightness; no DPI or battery | Poll rate 500, brightness 75.0, effect Spectrum (about 1 ms) |
| Mouse Dock Pro | No poll rate; main zone with None, Static, Spectrum, Wave, BreathSingle, BreathDual and BreathRandom, and brightness | Brightness 100.0 (75.0 before the daemon restart), effect Spectrum |

`list_devices` took 9 ms. Capabilities match the fixture-based unit tests.

Reversible writes, on the Huntsman only (`-- huntsman-writes`):

| Device | Feature | Before | During | After | Result | Restored? |
|---|---|---|---|---|---|---|
| Huntsman V2 TKL | Brightness (main) | 75.0 | 65.0 | 75.0 | Pass, read back exactly | Yes, via `SettingChange` |
| Huntsman V2 TKL | Effect (main) | Spectrum | Static (0,128,255) | Spectrum | Pass, read back exactly | Yes, via `SettingChange` (original was representable; `restoreLastEffect` not needed) |

The restored values were checked independently with `busctl`: `getBrightness` gave 75, `getEffect` gave "spectrum", and `getPollRate` gave 500 (unchanged). Nothing was written to the Dock. Poll rate, game mode, macro mode and keyswitch optimization were not touched.

App smoke run with the default provider: `busctl monitor` showed only getters on `org.razer` (`getDevices`, `Introspect`, `get*`, `version`) and no `set*` or `restoreLastEffect` calls.

## 5. Daemon restart

`-- restart-watch` kept the provider's `events()` stream open and ran `systemctl --user restart openrazer-daemon`:

```
systemctl restart -> exit 0 after 0.18 s
[0.18s] Removed PM2<redacted>
[0.18s] Removed PM2<redacted>
[0.18s] BackendDown (detail "The OpenRazer daemon stopped")
[0.25s] BackendUp (version 3.12.4)
[0.26s] Added PM2<redacted>
[0.26s] Added PM2<redacted>
```

Both devices re-enumerated, and `list_devices` afterwards returned both. Device state was readable straight away; the Huntsman was unchanged.

## 6. Diagnostics (`cargo run -p tuxrazer-diag --example diag`)

| Check | Status |
|---|---|
| distro.detected | pass (CachyOS, Arch family) |
| daemon.installed | pass |
| daemon.service | pass |
| daemon.running | pass (3.12.4) |
| user.group | pass |
| driver.dkms | pass (openrazer-driver 3.12.4) |
| modules.loaded | pass (razermouse, razeraccessory, razerkbd) |
| secureboot.state | pass (disabled) |
| devices.usb | pass (4 Razer USB devices) |
| sysfs.permissions | pass |
| devices.supported | **warn**: BlackShark V2 Pro (1532:0528) not supported by this OpenRazer; Kiyo X webcam (1532:0E06) not managed by OpenRazer |
| driver.hid_razer | pass |
| conflict.openrgb | pass |
| conflict.clients | pass |
| session.tray | pass (Wayland, Hyprland, StatusNotifier host present) |

Result: 14 pass, 1 warn. The warning is correct for this machine.

## 7. App smoke

- Build: `pnpm -C ui build`, then `cargo build -p tuxrazer --features tauri/custom-protocol`, which embeds `ui/dist` like a release build. `cargo-tauri` is not installed.
- `TUXRAZER_PROVIDER=mock timeout 15 target/debug/tuxrazer` stayed up until the timeout (exit 124). stderr had only the libayatana-appindicator deprecation warning; there were no panics.
- Default provider (openrazer): same result; no panics, and only reads on the bus.
- Screenshot with the mock provider: `docs/screenshots/devices-mock.png`. It shows the Huntsman (mock) page with the Polling rate and Lighting cards.
