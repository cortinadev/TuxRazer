// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 2: dumps TuxRazer's view of input-remapper groups and node
//! hashes for *this machine's* real sysfs (read-only), for comparison with
//! input-remapper's own code (`packaging/qa/ir_groups_sysfs.py --compare`).
//! Ignored by default because it depends on the machine.
//!
//!     TUXRAZER_QA_GROUPS_OUT=/tmp/tux-groups.json \
//!         cargo test -p tuxrazer-remap --test qa_real_sysfs -- --ignored

use serde_json::json;
use tuxrazer_remap::sysfs::{Sysfs, groups};

#[test]
#[ignore = "machine-dependent: reads the real /sys"]
fn dump_real_groups() {
    let nodes = Sysfs::default().read_nodes();
    let out: Vec<_> = groups(&nodes)
        .iter()
        .map(|g| {
            json!({
                "key": g.key,
                "name": g.name,
                "paths": g.nodes.iter().map(|n| n.dev_path()).collect::<Vec<_>>(),
                "nodes": g.nodes.iter().map(|n| json!({
                    "event": n.event,
                    "name": n.name,
                    "phys": n.phys,
                    "hash": n.device_hash(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let s = serde_json::to_string_pretty(&out).unwrap();
    match std::env::var_os("TUXRAZER_QA_GROUPS_OUT") {
        Some(p) => std::fs::write(p, s).unwrap(),
        None => println!("{s}"),
    }
}
