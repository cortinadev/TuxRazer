# Development

## Repository layout

```
Cargo.toml            workspace: crates/*
assets/icons/         app icon (SVG and PNG sizes; no Razer logos)
crates/
  tuxrazer-core/      contract, provider trait, validation, profiles
  tuxrazer-openrazer/ OpenRazer (zbus) provider
  tuxrazer-mock/      mock provider and fixtures
  tuxrazer-diag/      diagnostics
  tuxrazer-remap/     remap profiles, input-remapper presets and D-Bus client
  tuxrazer-app/       AppCore, background tasks, image cache
  tuxrazer-gui/       native Slint UI, binary `tuxrazer`
packaging/            arch/PKGBUILD, input-remapper/ patch, linux/ desktop + metainfo, deny.toml
docs/                 documentation; research.md and mandate.md are the owner's briefs
.github/workflows/    ci.yml
```

See [architecture.md](architecture.md) for how the pieces fit. Setup of system dependencies: [install.md](install.md).

## Running

```sh
cargo run -p tuxrazer-gui
TUXRAZER_PROVIDER=mock cargo run -p tuxrazer-gui   # fake devices
```

## Tests and checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny --config packaging/deny.toml check
```

Run one crate: `cargo test -p tuxrazer-diag`.

## The mock provider

`tuxrazer-mock` implements `DeviceProvider` in memory with three fixtures (Huntsman V2 TKL, Mouse Dock Pro, Cobra HyperSpeed) and hooks to simulate hotplug, daemon loss and state changes. `AppCore` is testable against it (`crates/tuxrazer-app` tests). Fixtures are not evidence of hardware support.

## OpenRazer provider tests

`OpenRazerProvider::with_address(addr)` connects to a given D-Bus address instead of the session bus, so tests never touch the real one. `crates/tuxrazer-openrazer/tests/fake_daemon.rs` starts a private `dbus-daemon` with a fake `org.razer` service. If `dbus-daemon` is not installed these tests print `SKIP` and pass without running. `TUXRAZER_PROVIDER` is case-insensitive.

A read-only hardware check (plus reversible writes and a daemon restart watch, on real devices only) is available as `cargo run -p tuxrazer-openrazer --example hw_validate`; read the example before running it.

## CI jobs (`.github/workflows/ci.yml`)

| Job | What it does |
|---|---|
| `rust` | fmt, clippy (`-D warnings`), `cargo test --workspace` on Ubuntu 24.04 |
| `arch` | `cargo test --workspace` in an `archlinux` container |
| `cargo-deny` | Licence and advisory check with `packaging/deny.toml`; advisory (`continue-on-error`) |

`.github/workflows/package.yml` (`arch-package`) runs `makepkg` on `packaging/arch/PKGBUILD` from the tested commit and uploads `tuxrazer-arch-package`. It runs on pushes to `main`, on demand, and on pull requests that touch packaging, `assets/`, `Cargo.toml` or `Cargo.lock`.

## Workflow

- Branch from `main` (`feat/...`, `fix/...`, `docs/...`), keep commits small and focused, and open a pull request to `main`. Do not push to `main` directly; do not force-push shared branches.
- Commit subjects are short and imperative with a conventional prefix (`docs:`, `ui:`, `fix:`). Commits made with AI assistance end with a `Co-Authored-By:` trailer naming the assistant. PR descriptions made with Claude Code end with `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.
- CI must be green before merging. Every new source file starts with `// SPDX-License-Identifier: GPL-3.0-or-later` (or `#` in TOML/YAML/shell).
- Never claim hardware support in code, docs or UI text without physical validation ([CONTRIBUTING](../CONTRIBUTING.md)).
