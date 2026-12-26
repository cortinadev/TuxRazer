// SPDX-License-Identifier: GPL-3.0-or-later
//! Diagnostics view state, ported from ui/src/views/DiagnosticsView.tsx.
//! Fix commands are text for the user to copy; nothing here runs them.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use tuxrazer_core::{BackendStatus, CheckStatus, DiagnosticReport, Distro, FixHint};

/// Produces a report; `tuxrazer_diag::run` unless a test swaps it.
pub type DiagRunner =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = DiagnosticReport> + Send>> + Send + Sync>;

pub fn default_runner() -> DiagRunner {
    Arc::new(|| Box::pin(tuxrazer_diag::run()))
}

#[derive(Debug, Default)]
pub struct DiagState {
    pub report: Option<DiagnosticReport>,
    pub running: bool,
    /// Set when the run itself failed (it never should).
    pub error: Option<String>,
    /// Check whose commands were copied last.
    pub copied: Option<String>,
}

impl DiagState {
    /// Returns false if a run is already going.
    pub fn begin_run(&mut self) -> bool {
        if self.running {
            return false;
        }
        self.running = true;
        self.error = None;
        true
    }

    pub fn finish_run(&mut self, result: Result<DiagnosticReport, String>) {
        self.running = false;
        match result {
            Ok(r) => {
                self.report = Some(r);
                self.copied = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    pub fn mark_copied(&mut self, check_id: &str) {
        if self
            .report
            .as_ref()
            .is_some_and(|r| r.checks.iter().any(|c| c.id == check_id))
        {
            self.copied = Some(check_id.to_owned());
        }
    }
}

pub fn status_label(s: CheckStatus) -> &'static str {
    match s {
        CheckStatus::Pass => "Pass",
        CheckStatus::Warn => "Warning",
        CheckStatus::Fail => "Fail",
        CheckStatus::Skipped => "Skipped",
    }
}

pub fn status_id(s: CheckStatus) -> &'static str {
    match s {
        CheckStatus::Pass => "pass",
        CheckStatus::Warn => "warn",
        CheckStatus::Fail => "fail",
        CheckStatus::Skipped => "skipped",
    }
}

pub fn distro_label(d: Distro) -> &'static str {
    match d {
        Distro::Arch => "Arch Linux (or derivative)",
        Distro::Debian => "Debian / Ubuntu",
        Distro::Fedora => "Fedora",
        Distro::OpenSuse => "openSUSE",
        Distro::Other => "Other / unknown",
    }
}

/// "2 passed, 1 warnings, 2 failed, 1 skipped."
pub fn summary(r: &DiagnosticReport) -> String {
    let n = |s| r.checks.iter().filter(|c| c.status == s).count();
    format!(
        "{} passed, {} warnings, {} failed, {} skipped.",
        n(CheckStatus::Pass),
        n(CheckStatus::Warn),
        n(CheckStatus::Fail),
        n(CheckStatus::Skipped)
    )
}

pub fn backend_fact(b: Option<&BackendStatus>) -> String {
    match b {
        Some(b) => format!(
            "{} {} ({})",
            b.backend,
            b.version.as_deref().unwrap_or(""),
            if b.available {
                "available"
            } else {
                "unavailable"
            }
        ),
        None => "unknown".into(),
    }
}

/// The text the Copy button puts on the clipboard.
pub fn script(fix: &FixHint) -> String {
    fix.commands.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxrazer_core::DiagnosticCheck;

    fn check(id: &str, status: CheckStatus, fix: Option<FixHint>) -> DiagnosticCheck {
        DiagnosticCheck {
            id: id.into(),
            title: id.into(),
            status,
            detail: String::new(),
            fix,
        }
    }

    pub fn sample() -> DiagnosticReport {
        DiagnosticReport {
            distro: Distro::Arch,
            generated_at: "2026-12-26T21:05:03Z".into(),
            checks: vec![
                check("a", CheckStatus::Pass, None),
                check("b", CheckStatus::Pass, None),
                check("c", CheckStatus::Warn, None),
                check(
                    "d",
                    CheckStatus::Fail,
                    Some(FixHint {
                        summary: "Add yourself to plugdev.".into(),
                        commands: vec!["sudo gpasswd -a \"$USER\" plugdev".into(), "reboot".into()],
                        requires_root: true,
                    }),
                ),
                check("e", CheckStatus::Fail, None),
                check("f", CheckStatus::Skipped, None),
            ],
        }
    }

    #[test]
    fn summary_and_labels() {
        assert_eq!(
            summary(&sample()),
            "2 passed, 1 warnings, 2 failed, 1 skipped."
        );
        assert_eq!(status_label(CheckStatus::Warn), "Warning");
        assert_eq!(distro_label(Distro::Debian), "Debian / Ubuntu");
        let fix = sample().checks[3].fix.clone().unwrap();
        assert_eq!(script(&fix), "sudo gpasswd -a \"$USER\" plugdev\nreboot");
    }

    #[test]
    fn backend_facts() {
        assert_eq!(backend_fact(None), "unknown");
        let b = BackendStatus {
            backend: "openrazer".into(),
            available: false,
            version: Some("3.10".into()),
            detail: None,
        };
        assert_eq!(backend_fact(Some(&b)), "openrazer 3.10 (unavailable)");
    }

    #[test]
    fn runs_and_copies() {
        let mut s = DiagState::default();
        assert!(s.begin_run());
        assert!(!s.begin_run(), "one run at a time");
        s.mark_copied("d");
        assert!(s.copied.is_none(), "no report yet");
        s.finish_run(Ok(sample()));
        assert!(!s.running);
        s.mark_copied("d");
        assert_eq!(s.copied.as_deref(), Some("d"));
        s.mark_copied("zzz");
        assert_eq!(s.copied.as_deref(), Some("d"));
        s.begin_run();
        s.finish_run(Ok(sample()));
        assert!(s.copied.is_none(), "a new report resets Copied");
        s.begin_run();
        s.finish_run(Err("crashed".into()));
        assert!(s.report.is_some() && s.error.is_some());
    }
}
