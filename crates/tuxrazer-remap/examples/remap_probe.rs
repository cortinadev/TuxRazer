// SPDX-License-Identifier: GPL-3.0-or-later
//! Read-only probe for QA: lists OpenRazer devices and prints what TuxRazer
//! computes for input-remapper (group, per-node hash, remappable inputs).
//! Reads the session bus and sysfs only; never talks to input-remapper.
//!
//!     cargo run -p tuxrazer-remap --example remap_probe

use tuxrazer_core::DeviceProvider;
use tuxrazer_remap::devices::match_device;
use tuxrazer_remap::sysfs::Sysfs;

fn redact(id: &str) -> String {
    let keep: String = id.chars().take(3).collect();
    format!("{keep}…")
}

#[tokio::main]
async fn main() {
    let provider = tuxrazer_openrazer::OpenRazerProvider::new();
    let devices = match provider.list_devices().await {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Cannot list devices: {e:?}");
            return;
        }
    };
    let sysfs = Sysfs::default();
    for d in &devices {
        println!(
            "== {} ({:?}, {:?}, id {})",
            d.name,
            d.kind,
            d.connection,
            redact(&d.id)
        );
        match match_device(&sysfs, d, &devices) {
            Ok(Some(n)) => {
                println!("   group key {:?}, name {:?}", n.group.key, n.group.name);
                for node in &n.nodes {
                    println!(
                        "   {} {:?} {:?} hash {}",
                        node.event,
                        node.classify(),
                        node.phys,
                        node.device_hash()
                    );
                }
                for i in &n.inputs {
                    println!(
                        "   input {} {:?} {:?} gesture={}{}",
                        i.code,
                        i.kind,
                        i.label,
                        i.gesture_capable,
                        if i.requires_driver_mode {
                            " (driver mode)"
                        } else {
                            ""
                        }
                    );
                }
                if let Some(d) = &n.dpi {
                    println!(
                        "   DPI button from {} (hidraw {:?}, wired={})",
                        d.source, d.hidraw, d.wired
                    );
                }
            }
            Ok(None) => println!("   no evdev nodes found"),
            Err(e) => println!("   error: {e:?}"),
        }
    }
}
