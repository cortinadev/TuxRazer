// SPDX-License-Identifier: GPL-3.0-or-later
//! Per-distro fix hints. Text only: TuxRazer never runs these commands.

use tuxrazer_core::{Distro, FixHint};

pub const DOWNLOAD_URL: &str = "https://openrazer.github.io/#download";
pub const DEVICES_URL: &str = "https://openrazer.github.io/#devices";

pub fn hint(summary: impl Into<String>, commands: &[&str], requires_root: bool) -> FixHint {
    FixHint {
        summary: summary.into(),
        commands: commands.iter().map(|c| (*c).to_string()).collect(),
        requires_root,
    }
}

/// Text-only advice with no command to run.
pub fn advice(summary: impl Into<String>) -> FixHint {
    hint(summary, &[], false)
}

const OBS_FEDORA_REPO: &str = "sudo dnf config-manager addrepo --from-repofile=https://download.opensuse.org/repositories/hardware:razer/Fedora_$(rpm -E %fedora)/hardware:razer.repo";
const OBS_SUSE_REPO: &str = "sudo zypper addrepo https://download.opensuse.org/repositories/hardware:razer/openSUSE_Tumbleweed/hardware:razer.repo";

pub fn install_daemon(distro: Distro) -> FixHint {
    match distro {
        Distro::Arch => hint(
            "Install the OpenRazer daemon and DKMS driver from the official repositories.",
            &["sudo pacman -S --needed openrazer-daemon openrazer-driver-dkms"],
            true,
        ),
        Distro::Debian => hint(
            "Install OpenRazer (on Ubuntu, first add the PPA: sudo add-apt-repository ppa:openrazer/stable).",
            &["sudo apt install openrazer-meta"],
            true,
        ),
        Distro::Fedora => hint(
            "Add the hardware:razer repository from the openSUSE Build Service, then install OpenRazer.",
            &[OBS_FEDORA_REPO, "sudo dnf install openrazer-meta"],
            true,
        ),
        Distro::OpenSuse => hint(
            "Add the hardware:razer repository (adjust the path for Leap), then install OpenRazer.",
            &[
                OBS_SUSE_REPO,
                "sudo zypper refresh",
                "sudo zypper install openrazer-meta",
            ],
            true,
        ),
        Distro::Other => advice(format!(
            "Install the OpenRazer daemon and driver for your distribution: {DOWNLOAD_URL}"
        )),
    }
}

pub fn build_driver(distro: Distro) -> FixHint {
    match distro {
        Distro::Arch => hint(
            "Install the headers for your running kernel (linux-headers, linux-lts-headers, linux-cachyos-headers, ...) and rebuild the DKMS modules.",
            &[
                "sudo pacman -S --needed linux-headers openrazer-driver-dkms",
                "sudo dkms autoinstall",
            ],
            true,
        ),
        Distro::Debian => hint(
            "Install the headers for your running kernel and rebuild the DKMS modules.",
            &[
                "sudo apt install linux-headers-$(uname -r) openrazer-driver-dkms",
                "sudo dkms autoinstall",
            ],
            true,
        ),
        Distro::Fedora => hint(
            "Install the kernel development files and rebuild the DKMS modules.",
            &[
                "sudo dnf install kernel-devel-$(uname -r) openrazer-kernel-modules-dkms",
                "sudo dkms autoinstall",
            ],
            true,
        ),
        Distro::OpenSuse => hint(
            "Install the kernel development files and rebuild the DKMS modules.",
            &[
                "sudo zypper install kernel-devel openrazer-kernel-modules-dkms",
                "sudo dkms autoinstall",
            ],
            true,
        ),
        Distro::Other => hint(
            format!(
                "Install your kernel headers and the OpenRazer driver ({DOWNLOAD_URL}), then rebuild."
            ),
            &["sudo dkms autoinstall"],
            true,
        ),
    }
}

pub const UDEV_RETRIGGER: &str = "sudo udevadm trigger --action=add --subsystem-match=hid";
pub const RESTART_DAEMON: &str = "systemctl --user restart openrazer-daemon.service";

pub fn load_modules() -> FixHint {
    hint(
        "Load the OpenRazer modules, re-run the udev rules so the sysfs files get the right group, then restart the daemon. A reboot or replugging the devices also works.",
        &[
            "sudo modprobe -a razerkbd razermouse razeraccessory razerkraken",
            UDEV_RETRIGGER,
            RESTART_DAEMON,
        ],
        true,
    )
}

pub fn fix_permissions() -> FixHint {
    hint(
        "The OpenRazer udev rule did not run for these devices (common when the modules were loaded after the devices were plugged in). Re-run the udev rules and restart the daemon, or replug the devices, or reboot.",
        &[UDEV_RETRIGGER, RESTART_DAEMON],
        true,
    )
}

pub fn join_group(group: &str) -> FixHint {
    FixHint {
        summary: format!("Add your user to the '{group}' group, then log out and back in."),
        commands: vec![format!("sudo gpasswd -a $USER {group}")],
        requires_root: true,
    }
}

pub const INPUT_REMAPPER_URL: &str = "https://github.com/sezanzeb/input-remapper";
pub const ENABLE_INPUT_REMAPPER: &str = "sudo systemctl enable --now input-remapper";

pub fn install_input_remapper(distro: Distro) -> FixHint {
    match distro {
        Distro::Arch => hint(
            "Optional, for button/key remapping: install TuxRazer's patched input-remapper (packaging/input-remapper, see docs/remapping.md), which adds gestures. Without gestures, the AUR input-remapper 2.2.1 is enough (not input-remapper-git: it has no gesture() and replaces the patched package). Then enable its service.",
            &["paru -S input-remapper", ENABLE_INPUT_REMAPPER],
            true,
        ),
        Distro::Debian => hint(
            "Optional, for button/key remapping: install input-remapper and enable its service.",
            &["sudo apt install input-remapper", ENABLE_INPUT_REMAPPER],
            true,
        ),
        Distro::Fedora => hint(
            "Optional, for button/key remapping: install input-remapper and enable its service.",
            &["sudo dnf install input-remapper", ENABLE_INPUT_REMAPPER],
            true,
        ),
        Distro::OpenSuse => hint(
            "Optional, for button/key remapping: install input-remapper and enable its service.",
            &["sudo zypper install input-remapper", ENABLE_INPUT_REMAPPER],
            true,
        ),
        Distro::Other => advice(format!(
            "Optional, for button/key remapping: install input-remapper ({INPUT_REMAPPER_URL}) and enable its service."
        )),
    }
}
