# Contributing

Thanks for helping. TuxRazer is pre-release; small, focused pull requests are easiest to review. Setup and workflow are in [`docs/development.md`](docs/development.md).

## Licensing

- The project is **GPL-3.0-or-later**. By submitting a contribution you agree it is licensed under the same terms (inbound = outbound).
- Add `SPDX-License-Identifier: GPL-3.0-or-later` to new source files.
- Do not paste code from other projects unless its licence is GPL-3.0-or-later compatible, and then keep its copyright notices and list it in [`NOTICE`](NOTICE). GPL-2.0-only code (for example razer-macos) is not compatible.

## No Razer assets

Do not add Razer logos, product images or imagery, or the OpenRazer logo (CC-BY-SA-4.0, a different project). This includes screenshots that show product photos. Use generic icons and line art. The green accent is the owner's choice ([research §5.2](docs/research.md#52-attribution-rules)); do not add further Razer branding. Use "Razer" only to name compatible devices.

## Testing expectations

- Run the checks listed in `docs/development.md` before opening a PR: `cargo fmt`, `cargo clippy`, `cargo test --workspace` and `cargo deny --config packaging/deny.toml check`.
- Add tests with behaviour changes. UI changes can be tested headlessly with Slint's testing backend ([development](docs/development.md#gui-tests)). Use the mock provider or the fake `SystemProbe` for diagnostics; do not require hardware or a running input-remapper in CI.
- Backend and diagnostics code must never run privileged commands; fix hints stay text.

## Hardware claims need physical validation

Mock tests and OpenRazer source reading do not prove a device works. Only state that a device or feature works if it was tested on the real device, and include the evidence (device, OpenRazer and kernel versions, what was exercised) in the PR. Otherwise write "source-level support" or "untested". See [`docs/compatibility.md`](docs/compatibility.md).
