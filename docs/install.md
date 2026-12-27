# Installing and building TuxRazer

TuxRazer is pre-release. There are no published packages of the native app; build from source. The device backend is the [OpenRazer](https://openrazer.github.io/) daemon, which you install separately.

## 1. Build dependencies

All distros need Rust 1.95 or newer (the Slint 1.19 minimum, declared by `crates/tuxrazer-gui`), from `rustup` or your distro, plus git and a C toolchain.

| Distro | Command | Verified |
|---|---|---|
| Arch / CachyOS | `sudo pacman -S --needed base-devel git rust fontconfig freetype2 libxkbcommon wayland libglvnd libx11 libxcursor libxi libxrandr` | Built in CI (Arch container) |
| Ubuntu / Debian | `sudo apt install build-essential git pkg-config libfontconfig1-dev libxkbcommon-dev libwayland-dev` | Built and tested in CI on Ubuntu 24.04. **Debian and other Ubuntu releases are unverified.** The distro's `rustc` may be older than 1.95; use `rustup`. |
| Fedora | `sudo dnf install git fontconfig-devel libxkbcommon-devel wayland-devel && sudo dnf group install "Development Tools"` | **Unverified.** Not covered by CI. |

At run time the window needs OpenGL (with a software fallback) and Wayland or X11 libraries, which desktop installations normally have.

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

## 3. Docked mice and the DPI button (optional, unofficial patch)

Upstream OpenRazer cannot talk to a mouse sitting on the Mouse Dock Pro. TuxRazer's owner runs a **locally patched, unofficial OpenRazer**, which this repository does not distribute:

- OpenRazer master,
- plus the unreviewed pull request [openrazer#2817](https://github.com/openrazer/openrazer/pull/2817), which adds passthrough through the dock (a "get paired devices" query, class `0x00`, id `0xBF`, transaction id `0x3F`, exposed as `paired_slots` and `paired_pid` in sysfs, and "<Mouse> (Docked)" devices in the daemon),
- plus a `RazerCobraHyperSpeedDocked` class (wireless PID `0x00DB`), which the PR does not include,
- plus a fix for the dock lighting regression on master (see [compatibility](compatibility.md)),
- plus, for [remapping the Cobra HyperSpeed's DPI button](remapping.md#the-dpi-button-cobra-hyperspeed), a local driver patch that reports a DPI button click as `KEY_F23` and a hold as `KEY_F24` in driver mode, and sets driver mode on both the dock and the mouse.

Risks of the PR's approach: it scans on module load (which may stall the mouse for about 10 s), the daemon polls every 5 s, the driver claims extra dock interfaces, and it changes effect synchronisation for all devices. Do not expect upstream support for a patched build.

Without the patch, TuxRazer shows the dock with lighting only and offers no DPI button inputs.

After the driver modules are reloaded, udev may leave the sysfs attributes owned by root, and the daemon can no longer use them. Re-run the udev rules and restart the daemon (see the gotcha above). TuxRazer never runs privileged commands for you.

## 4. Remapping (optional)

Install input-remapper and enable its service; gestures need the patched package. See [remapping](remapping.md#installing-input-remapper).

## 5. Build and run

```sh
git clone https://github.com/cortinadev/TuxRazer.git
cd TuxRazer
cargo run -p tuxrazer-gui                          # development build
TUXRAZER_PROVIDER=mock cargo run -p tuxrazer-gui   # same, with fake devices (no OpenRazer needed)
cargo build --release -p tuxrazer-gui              # release binary: target/release/tuxrazer
```

`TUXRAZER_PROVIDER` accepts `openrazer` (default) or `mock`, case-insensitive; anything else falls back to `openrazer` with a warning. Log verbosity follows `RUST_LOG` (default `info`).

## 6. Arch package

`packaging/arch/PKGBUILD` builds and installs the app with its desktop file, metainfo and icons. It depends on the libraries Slint needs and lists `openrazer-daemon` as optional.

> **Caveat:** the PKGBUILD points at the git tag `v0.1.0-rc.1`, which predates the native UI, docked devices and remapping. **It will not build the current app until a new release candidate is tagged** and `_tag`/`pkgver` are updated.

Until then, the `Package` workflow in GitHub Actions builds the PKGBUILD against the tested commit and uploads `tuxrazer-arch-package` (an unsigned development build) on every push to `main`, and on pull requests that touch packaging. There are no `.deb` or AppImage builds; see the [roadmap](roadmap.md).

## 7. Run options

- `TUXRAZER_PROVIDER=mock` runs with fake devices.
- `SLINT_BACKEND=winit-software` forces the software renderer if the window does not render correctly with OpenGL.
- Only one instance runs per session: launching again shows the running window.

## 8. Tray note

The tray icon needs a StatusNotifier host. KDE has one; GNOME needs the AppIndicator extension; Hyprland and Sway need a bar with a tray module (for example Waybar `tray`). Without a host the app runs normally and closing the window quits it.

## 9. Troubleshooting

Open the **Diagnostics** page. It checks the daemon, the user group, DKMS, loaded modules, Secure Boot, USB devices, sysfs permissions, conflicting clients (OpenRGB, Polychromatic, RazerGenie) tray support and input-remapper, and offers copyable fix commands.
