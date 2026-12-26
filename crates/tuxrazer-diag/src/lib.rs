// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer diagnostics: read-only, unprivileged checks that explain why
//! OpenRazer devices are or are not usable on this system, and whether
//! input-remapper (used for button/key remapping) is ready.
//!
//! [`run`] gathers session-bus facts and runs every check against the real
//! system. [`run_with`] runs the same checks against any [`SystemProbe`],
//! which is how the unit tests exercise each check with a fake system.
//!
//! Nothing here writes to the system, escalates privileges or activates the
//! OpenRazer daemon. Fix hints are text for the user, never executed.

mod checks;
mod hints;
pub mod probe;
mod remap_checks;
mod time;

pub use probe::{BusFacts, CmdOutcome, DaemonDevice, FileMeta, RealProbe, SystemProbe};
pub use remap_checks::{
    DROP_IN as HARDENING_DROP_IN, HARDENING_POLICY_TEMPLATE, POLICY_USER_PLACEHOLDER,
    hardening_policy,
};
use tuxrazer_core::DiagnosticReport;

/// Runs every check against the real system.
pub async fn run() -> DiagnosticReport {
    let probe = RealProbe::collect().await;
    // Checks do blocking file I/O and short-lived commands; keep them off
    // the async worker threads.
    match tokio::task::spawn_blocking(move || run_with(&probe)).await {
        Ok(report) => report,
        Err(_) => run_with(&RealProbe::default()),
    }
}

/// Runs every check against `env`. Synchronous and side-effect free.
pub fn run_with(env: &dyn SystemProbe) -> DiagnosticReport {
    let ctx = checks::Ctx::gather(env);
    DiagnosticReport {
        distro: ctx.distro,
        checks: checks::all(env, &ctx),
        generated_at: time::now_rfc3339(),
    }
}
