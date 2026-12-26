# Development

## Repository layout

```
Cargo.toml              workspace: crates/*
assets/icons/           app icon (SVG and PNG sizes; no Razer logos)
crates/
  tuxrazer-core/        data types, provider trait, validation, profiles
  tuxrazer-openrazer/   OpenRazer (zbus) provider
  tuxrazer-mock/        mock provider and fixtures
  tuxrazer-diag/        diagnostics
  tuxrazer-remap/       remap profiles, input-remapper presets and D-Bus client
  tuxrazer-app/         AppCore, background tasks, DPI cycling, image cache
  tuxrazer-gui/         Slint UI, binary `tuxrazer`
    src/                controller, state, view models, lifecycle
    ui/                 .slint files (tokens.slint: design tokens)
    examples/           snapshot.rs, snapshot_pages.rs
    tests/              headless smoke tests
packaging/              arch/PKGBUILD, input-remapper/, linux/ desktop + metainfo, deny.toml, qa/
docs/                   documentation; qa/ holds dated test reports
.github/workflows/      ci.yml, package.yml
```

See [architecture.md](architecture.md) for how the pieces fit, and [install.md](install.md) for system dependencies.

## Running

```sh
cargo run -p tuxrazer-gui
TUXRAZER_PROVIDER=mock cargo run -p tuxrazer-gui     # fake devices
RUST_LOG=debug cargo run -p tuxrazer-gui             # default log level is info
SLINT_BACKEND=winit-software cargo run -p tuxrazer-gui
```

## Tests and checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny --config packaging/deny.toml check
```

Run one crate: `cargo test -p tuxrazer-diag`.

### GUI tests

View models, forms and state are pure and unit-tested in `crates/tuxrazer-gui/src`. The tests in `crates/tuxrazer-gui/tests` drive the real window headlessly with Slint's testing backend (`i-slint-backend-testing`, pinned to the same version as `slint`) over the mock:

- `smoke.rs`: device selection, performance and lighting controls, hotplug, daemon loss;
- `smoke_pages.rs`: Profiles, Diagnostics and the product-image prompt;
- `smoke_buttons.rs`: assigning and applying a remap against a fake input-remapper on a private D-Bus (skipped when `dbus-daemon` is missing).

Click with real pointer events where you can: an accessible action does not catch input problems such as a control needing two clicks.

### Snapshots (screenshots without a display)

```sh
cargo run -p tuxrazer-gui --example snapshot -- out.png [device-id] [performance|lighting|buttons]
cargo run -p tuxrazer-gui --example snapshot_pages -- profiles|diagnostics|prompt out.png
```

Both render the mock at 1280 x 820 with the software renderer. Device ids are in `crates/tuxrazer-mock/src/fixtures.rs` (for example `MOCKCOBRAHS0001`). `snapshot` reads `SNAPSHOT_HEIGHT`, `SNAPSHOT_STATIC=#rrggbb` (applies a colour to All LEDs), `SNAPSHOT_REMAP=mouse|keys` (sample Buttons tab, no input-remapper), `SNAPSHOT_EDIT=<code>[:kind]` (opens a binding editor) and `SNAPSHOT_PHOTO` / `SNAPSHOT_PHOTO_URL`. The Diagnostics snapshot shows a canned report.

The committed images are in `docs/screenshots/`. **Never commit screenshots that include Razer product photos** (do not set `SNAPSHOT_PHOTO`). Set `XDG_CONFIG_HOME` to an empty directory so your own profiles do not end up in a picture.

## The mock provider

`tuxrazer-mock` implements `DeviceProvider` in memory with fixtures for a Huntsman V2 TKL, a Mouse Dock Pro and a Cobra HyperSpeed (wireless and docked), and hooks to simulate hotplug, daemon loss and state changes. `AppCore` is testable against it. Fixtures are not evidence of hardware support.

## OpenRazer provider tests

`OpenRazerProvider::with_address(addr)` connects to a given D-Bus address instead of the session bus, so tests never touch the real one. `crates/tuxrazer-openrazer/tests/fake_daemon.rs` starts a private `dbus-daemon` with a fake `org.razer` service. If `dbus-daemon` is not installed these tests print `SKIP` and pass without running.

A hardware check (reads, reversible writes and a daemon restart watch, on real devices only) is available as `cargo run -p tuxrazer-openrazer --example hw_validate`; read the example before running it.

## CI

`.github/workflows/ci.yml`:

| Job | What it does |
|---|---|
| `rust` | fmt, clippy (`-D warnings`), `cargo test --workspace` on Ubuntu 24.04 |
| `arch` | `cargo test --workspace` in an `archlinux` container |
| `cargo-deny` | Licence and advisory check with `packaging/deny.toml`; advisory (`continue-on-error`) |

`.github/workflows/package.yml` (job `arch-package`) runs `makepkg` on `packaging/arch/PKGBUILD` pointed at the tested commit, checks the contents and uploads `tuxrazer-arch-package`. It runs on pushes to `main`, on demand, and on pull requests that touch `packaging/arch`, `packaging/linux`, `assets/`, `Cargo.toml`, `Cargo.lock` or the workflow.

## Workflow

- Branch from `main` (`feat/...`, `fix/...`, `docs/...`), keep commits small and focused, and open a pull request to `main`. Do not push to `main` directly; do not force-push shared branches.
- Commit subjects are short and imperative with a conventional prefix (`docs:`, `ui:`, `fix:`). Commits made with AI assistance end with a `Co-Authored-By:` trailer naming the assistant. PR descriptions made with Claude Code end with `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.
- CI must be green before merging. Every new source file starts with `// SPDX-License-Identifier: GPL-3.0-or-later` (or `#` in TOML/YAML/shell).
- Never claim hardware support in code, docs or UI text without physical validation ([CONTRIBUTING](../CONTRIBUTING.md)).
