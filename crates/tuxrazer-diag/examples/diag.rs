// SPDX-License-Identifier: GPL-3.0-or-later
//! Prints the diagnostic report for this machine as JSON.
//!
//! cargo run -p tuxrazer-diag --example diag

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let report = tuxrazer_diag::run().await;
    match serde_json::to_string_pretty(&report) {
        Ok(json) => println!("{json}"),
        Err(e) => {
            eprintln!("failed to serialise report: {e}");
            std::process::exit(1);
        }
    }
}
