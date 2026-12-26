# Development

## Repository layout

```
Cargo.toml            workspace: crates/* and src-tauri
.cargo/config.toml    TS_RS_EXPORT_DIR for ts-rs bindings
crates/
  tuxrazer-core/      contract, provider trait, IPC names, validation, profiles
  tuxrazer-openrazer/ OpenRazer (zbus) provider
  tuxrazer-mock/      mock provider and fixtures
  tuxrazer-diag/      diagnostics
  tuxrazer-remap/     remap profiles, input-remapper presets and D-Bus client
src-tauri/            Tauri app (commands, AppCore, tray, background tasks)
ui/                   React + TypeScript + Vite; ui/src/bindings is generated
packaging/            arch/PKGBUILD, input-remapper/ patch, linux/ desktop + metainfo, deny.toml
docs/                 documentation; research.md and mandate.md are the owner's briefs
.github/workflows/    ci.yml
```

See [architecture.md](architecture.md) for how the pieces fit. Setup of system dependencies: [install.md](install.md).

## Running

```sh
pnpm -C ui install
cargo tauri dev                          # needs tauri-cli v2
TUXRAZER_PROVIDER=mock cargo tauri dev   # fake devices
pnpm -C ui dev                           # UI alone in a browser (http://localhost:1420, in-memory mock)
```

## Tests and checks

The Rust workspace embeds `ui/dist` at compile time, so create a placeholder first if you have not built the UI:

```sh
mkdir -p ui/dist && [ -f ui/dist/index.html ] || echo '<!doctype html><title>TuxRazer</title>' > ui/dist/index.html

cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

pnpm -C ui format:check
pnpm -C ui lint
pnpm -C ui typecheck
pnpm -C ui test        # vitest run (React Testing Library, vitest-axe for accessibility)
pnpm -C ui build       # typecheck + vite build
```

Run one crate: `cargo test -p tuxrazer-diag`. `pnpm -C ui format` fixes formatting; `pnpm -C ui test:watch` watches.

## The mock provider

`tuxrazer-mock` implements `DeviceProvider` in memory with three fixtures (Huntsman V2 TKL, Mouse Dock Pro, Cobra HyperSpeed) and hooks to simulate hotplug, daemon loss and state changes. `AppCore` is written to be testable against it without Tauri (`src-tauri/src/core.rs` tests). The UI has its own TypeScript mock (`ui/src/api/mock.ts`) with a developer toolbar. Fixtures are not evidence of hardware support.

## OpenRazer provider tests

`OpenRazerProvider::with_address(addr)` connects to a given D-Bus address instead of the session bus, so tests never touch the real one. `crates/tuxrazer-openrazer/tests/fake_daemon.rs` starts a private `dbus-daemon` with a fake `org.razer` service. If `dbus-daemon` is not installed these tests print `SKIP` and pass without running. `TUXRAZER_PROVIDER` is case-insensitive.

A read-only hardware check (plus reversible writes and a daemon restart watch, on real devices only) is available as `cargo run -p tuxrazer-openrazer --example hw_validate`; read the example before running it.

## Regenerating bindings

After changing any type with `#[ts(export)]` in `tuxrazer-core`:

```sh
cargo test -p tuxrazer-core
git add ui/src/bindings
```

Do not edit `ui/src/bindings` by hand. CI fails if the committed files differ from the generated ones.

## CI jobs (`.github/workflows/ci.yml`)

| Job | What it does |
|---|---|
| `detect` | Checks which parts of the tree exist so jobs can skip |
| `rust` | fmt, clippy (`-D warnings`), `cargo test --workspace` on Ubuntu 24.04 |
| `ui` | format check, eslint, typecheck, vitest, vite build |
| `bindings-drift` | Regenerates ts-rs bindings and fails on any diff |
| `bundle` | `cargo tauri build --bundles deb,appimage`, uploads `tuxrazer-linux-bundles` |
| `arch` | `cargo test --workspace` in an `archlinux` container |
| `cargo-deny` | Licence and advisory check with `packaging/deny.toml`; advisory (`continue-on-error`) |

## Workflow

- Branch from `main` (`feat/...`, `fix/...`, `docs/...`), keep commits small and focused, and open a pull request to `main`. Do not push to `main` directly; do not force-push shared branches.
- Commit subjects are short and imperative with a conventional prefix (`docs:`, `ui:`, `fix:`). Commits made with AI assistance end with a `Co-Authored-By:` trailer naming the assistant. PR descriptions made with Claude Code end with `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.
- CI must be green before merging. Every new source file starts with `// SPDX-License-Identifier: GPL-3.0-or-later` (or `#` in TOML/YAML/shell).
- Never claim hardware support in code, docs or UI text without physical validation ([CONTRIBUTING](../CONTRIBUTING.md)).
