# Installing and building TuxRazer

TuxRazer is pre-release. There are no published packages yet; build from source or use the CI artifacts. The device backend is the [OpenRazer](https://openrazer.github.io/) daemon, which you install separately.

## 1. Build dependencies

Toolchain for all distros:

- Rust 1.92 or newer (the Tauri 2.13 MSRV; the workspace itself declares `rust-version = "1.89"`, the zbus 6 floor). Use `rustup` or the distro package.
- Node.js (current LTS) and pnpm (`ui/package.json` pins `packageManager`).
- `tauri-cli` v2: `cargo install tauri-cli --version '^2' --locked` (or the `cargo-tauri` package on Arch).

System libraries:

| Distro | Command |
|---|---|
| Arch / CachyOS | `sudo pacman -S --needed base-devel curl wget file openssl webkit2gtk-4.1 libappindicator-gtk3 librsvg xdotool rust nodejs pnpm` |
| Debian / Ubuntu (22.04+/12+) | `sudo apt install build-essential curl wget file libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev` |
| Fedora | `sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel libxdo-devel && sudo dnf group install "Development Tools"` |

The Debian/Ubuntu list is the one CI uses. The Arch and Fedora lists follow the standard Tauri prerequisites (`docs/research.md` section 2.8); Arch is also built in CI in an `archlinux` container. Fedora is not covered by CI.

## 2. Install OpenRazer

Without a running OpenRazer daemon the app starts but shows no devices. The in-app Diagnostics page prints the matching commands for your distro.

| Distro | Packages |
|---|---|
| Arch / CachyOS | `sudo pacman -S --needed openrazer-daemon openrazer-driver-dkms` plus headers for your kernel (for example `linux-cachyos-headers`) |
| Debian / Ubuntu | Ubuntu: `sudo add-apt-repository ppa:openrazer/stable` first. Then `sudo apt install openrazer-meta` |
| Fedora | Add the `hardware:razer` OBS repository, then `sudo dnf install openrazer-meta`. See the [OpenRazer download page](https://openrazer.github.io/#download) |

### OpenRazer master (needed for Cobra HyperSpeed)

No release supports the Cobra HyperSpeed yet. On Arch, the AUR package `openrazer-git` builds master (for example `paru -S openrazer-git`); validation used commit `d2ef6275`. Master builds may use the `plugdev` group instead of `openrazer`; if the group does not exist, check what the package created and add your user to it.

Then:

1. Add your user to the group OpenRazer uses (`openrazer` on current packages, `plugdev` on some older ones): `sudo gpasswd -a $USER openrazer` (or `plugdev` with `openrazer-git`).
2. Log out and back in so the group applies.
3. Make sure the kernel modules are loaded (`razerkbd`, `razermouse`, `razeraccessory`, `razerkraken`); the packages normally load them at boot. To load them manually: `sudo modprobe -a razerkbd razermouse razeraccessory razerkraken`.
4. The daemon runs as a systemd user service: `systemctl --user enable --now openrazer-daemon.service`.

### Gotcha: modules loaded after the device was plugged in

If the modules were loaded (or just installed) while the devices were already connected, the udev rule never ran for them and the daemon sees no devices. Re-run the rule, restart the daemon, or replug / reboot:

```sh
sudo udevadm trigger --action=add --subsystem-match=hid
systemctl --user restart openrazer-daemon.service
```

TuxRazer's diagnostics detect this (`sysfs.permissions`) and show these commands. They are never executed for you.

## 3. Docked mice (optional, unofficial patch)

Upstream OpenRazer cannot talk to a mouse sitting on the Mouse Dock Pro. TuxRazer's owner runs a **locally patched, unofficial OpenRazer**, which this repository does not distribute:

- OpenRazer master,
- plus the unreviewed pull request [openrazer#2817](https://github.com/openrazer/openrazer/pull/2817), which adds passthrough through the dock (a "get paired devices" query, class `0x00`, id `0xBF`, transaction id `0x3F`, exposed as `paired_slots` and `paired_pid` in sysfs, and "<Mouse> (Docked)" devices in the daemon),
- plus a `RazerCobraHyperSpeedDocked` class (wireless PID `0x00DB`), which the PR does not include,
- plus a fix for the dock lighting regression on master (see [compatibility](compatibility.md)).

Risks of the PR's approach: it scans on module load (which may stall the mouse for about 10 s), the daemon polls every 5 s, the driver claims extra dock interfaces, and it changes effect synchronisation for all devices. Do not expect upstream support for a patched build.

Without the patch, TuxRazer shows the dock with lighting only.

## 4. Remapping (optional)

Install input-remapper and enable its service; gestures need the patched package. See [remapping](remapping.md#installing-input-remapper).

## 5. Build and run

```sh
git clone https://github.com/cortinadev/TuxRazer.git
cd TuxRazer
pnpm -C ui install
cargo tauri dev                          # development, hot reload on port 1420
TUXRAZER_PROVIDER=mock cargo tauri dev   # same, with fake devices (no OpenRazer needed)
cargo tauri build                        # release build and bundles in target/release/bundle/
```

`TUXRAZER_PROVIDER` accepts `openrazer` (default) or `mock`, case-insensitive; anything else falls back to `openrazer` with a warning. Log verbosity follows `RUST_LOG` (default `info`).

`tauri.conf.json` lists `deb`, `rpm` and `appimage` bundle targets. Build one with `cargo tauri build --bundles deb`.

## 6. Other ways to get it

- **Arch PKGBUILD:** `packaging/arch/PKGBUILD` builds from the git tag `v0.1.0-rc.1`. It depends on `webkit2gtk-4.1`, `gtk3`, `libappindicator-gtk3` and lists `openrazer-daemon` as optional. Build it with `cd packaging/arch && makepkg -si`. That tag predates docked devices and remapping.
- **CI artifacts:** the `bundle` job of the CI workflow uploads `tuxrazer-linux-bundles` (a `.deb` and an `.AppImage`) on every PR and push to `main`. Download them from the workflow run in GitHub Actions. They are unsigned development builds.

## 7. Tray note

The tray icon needs a StatusNotifier host. KDE has one; GNOME needs the AppIndicator extension; Hyprland and Sway need a bar with a tray module (for example Waybar `tray`). Without a host the app runs normally and closing the window quits it.

## 8. Troubleshooting

Open the **Diagnostics** page. It checks the daemon, the user group, DKMS, loaded modules, Secure Boot, USB devices, sysfs permissions, conflicting clients (OpenRGB, Polychromatic, RazerGenie) tray support and input-remapper, and offers copyable fix commands.
