// SPDX-License-Identifier: GPL-3.0-or-later
//! input-remapper checks (button/key remapping). Remapping is optional, so
//! a missing input-remapper is `Skipped`, never a failure.
//!
//! Read-only: files, `systemctl is-active/is-enabled`, and the system bus
//! facts gathered beforehand (`NameHasOwner`, then `hello` only if the
//! daemon already runs). Nothing is installed or changed.

use std::path::{Path, PathBuf};

use tuxrazer_core::{CheckStatus, DiagnosticCheck, FixHint};

use crate::checks::{Ctx, check};
use crate::hints::{self, ENABLE_INPUT_REMAPPER, advice, hint};
use crate::probe::{CmdOutcome, SystemProbe};

pub const SERVICE_BIN: &str = "input-remapper-service";
pub const UNIT: &str = "input-remapper";
pub const BUS_NAME: &str = "inputremapper.Control";
pub const GESTURE_TASK: &str = "injection/macros/tasks/gesture.py";
pub const DROP_IN: &str = "/etc/dbus-1/system.d/zz-tuxrazer-input-remapper.conf";
const POLICY_DIRS: [&str; 2] = ["/usr/share/dbus-1/system.d", "/etc/dbus-1/system.d"];

/// `.../site-packages/inputremapper` directories, newest Python first.
fn package_dirs(p: &dyn SystemProbe) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for lib in ["/usr/lib", "/usr/local/lib"] {
        let mut pys: Vec<String> = p
            .list_dir(Path::new(lib))
            .unwrap_or_default()
            .into_iter()
            .filter(|n| n.starts_with("python3"))
            .collect();
        pys.sort();
        pys.reverse();
        for py in pys {
            for sub in ["site-packages", "dist-packages"] {
                let d = Path::new(lib).join(&py).join(sub).join("inputremapper");
                if p.exists(&d) {
                    out.push(d);
                }
            }
        }
    }
    out
}

struct Install {
    installed: bool,
    version: Option<String>,
    gestures: bool,
}

fn install(p: &dyn SystemProbe) -> Install {
    let pkgs = package_dirs(p);
    let bin = p.which(SERVICE_BIN).is_some()
        || p.exists(&Path::new("/usr/bin").join(SERVICE_BIN))
        || p.exists(&Path::new("/usr/local/bin").join(SERVICE_BIN));
    let version = pkgs.first().and_then(|d| {
        p.read_to_string(&d.join("installation_info.py"))?
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == "VERSION")
                    .then(|| v.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
            })
    });
    Install {
        installed: bin || !pkgs.is_empty(),
        version,
        gestures: pkgs.iter().any(|d| p.exists(&d.join(GESTURE_TASK))),
    }
}

fn skipped(id: &str, title: &str) -> DiagnosticCheck {
    check(
        id,
        title,
        CheckStatus::Skipped,
        "input-remapper is not installed.",
        None,
    )
}

pub fn installed(p: &dyn SystemProbe, ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "remap.installed";
    const TITLE: &str = "input-remapper (button remapping)";
    let i = install(p);
    if !i.installed {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            "input-remapper is not installed. It is only needed to remap buttons and keys.",
            Some(hints::install_input_remapper(ctx.distro)),
        );
    }
    let detail = match &i.version {
        Some(v) => format!("input-remapper {v} is installed."),
        None => "input-remapper is installed (version unknown).".to_string(),
    };
    check(ID, TITLE, CheckStatus::Pass, detail, None)
}

pub fn daemon(p: &dyn SystemProbe, _ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "remap.daemon";
    const TITLE: &str = "input-remapper system service";
    if !install(p).installed {
        return skipped(ID, TITLE);
    }
    let state = |verb: &str| match p.run("systemctl", &[verb, UNIT]) {
        CmdOutcome::Finished { stdout, .. } => Ok(stdout.trim().to_string()),
        CmdOutcome::NotFound => {
            Err("systemctl is not available (not a systemd system?)".to_string())
        }
        CmdOutcome::TimedOut => Err("systemctl timed out".to_string()),
        CmdOutcome::Error(e) => Err(format!("systemctl failed: {e}")),
    };
    let active = match state("is-active") {
        Ok(s) => s,
        Err(e) => return check(ID, TITLE, CheckStatus::Skipped, e, None),
    };
    if active == "active" {
        return check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("{UNIT}.service is active."),
            None,
        );
    }
    let enabled = state("is-enabled").unwrap_or_else(|_| "unknown".into());
    let fix = if enabled == "enabled" {
        hint(
            "Start the service and read its log.",
            &[
                "sudo systemctl start input-remapper",
                "journalctl -u input-remapper -b",
            ],
            true,
        )
    } else {
        hint(
            "Enable and start input-remapper's service (it has no D-Bus activation).",
            &[ENABLE_INPUT_REMAPPER],
            true,
        )
    };
    check(
        ID,
        TITLE,
        CheckStatus::Warn,
        format!("{UNIT}.service is {active} and {enabled}. Remapping needs it running."),
        Some(fix),
    )
}

pub fn dbus(p: &dyn SystemProbe, _ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "remap.dbus";
    const TITLE: &str = "input-remapper on the system bus";
    if !install(p).installed {
        return skipped(ID, TITLE);
    }
    let bus = p.bus();
    if let Some(reason) = &bus.system_unreachable {
        return check(
            ID,
            TITLE,
            CheckStatus::Skipped,
            format!("The system bus could not be reached: {reason}"),
            None,
        );
    }
    match (bus.remap_has_owner, bus.remap_hello) {
        (true, Some(true)) => check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("{BUS_NAME} answers on the system bus."),
            None,
        ),
        (true, _) => check(
            ID,
            TITLE,
            CheckStatus::Fail,
            format!("{BUS_NAME} is on the system bus but does not answer."),
            Some(hint(
                "Restart input-remapper's service and read its log.",
                &[
                    "sudo systemctl restart input-remapper",
                    "journalctl -u input-remapper -b",
                ],
                true,
            )),
        ),
        (false, _) => check(
            ID,
            TITLE,
            CheckStatus::Warn,
            format!("{BUS_NAME} is not on the system bus, so remaps cannot be applied."),
            Some(hint(
                "Enable and start input-remapper's service.",
                &[ENABLE_INPUT_REMAPPER],
                true,
            )),
        ),
    }
}

pub fn gestures(p: &dyn SystemProbe, _ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "remap.gestures";
    const TITLE: &str = "Mouse gestures";
    let i = install(p);
    if !i.installed {
        return skipped(ID, TITLE);
    }
    if i.gestures {
        return check(
            ID,
            TITLE,
            CheckStatus::Pass,
            "input-remapper has the gesture() macro.",
            None,
        );
    }
    check(
        ID,
        TITLE,
        CheckStatus::Warn,
        "This input-remapper has no gesture() macro, so gesture buttons cannot be applied. Other remaps work.",
        Some(advice(
            "Install TuxRazer's patched input-remapper package (adds gesture()) to use hold-and-swipe gestures.",
        )),
    )
}

/// Stands for the user name in [`HARDENING_POLICY_TEMPLATE`].
pub const POLICY_USER_PLACEHOLDER: &str = "YOUR_USER";

/// The single source of the hardening drop-in ([`DROP_IN`]): it limits
/// `inputremapper.Control` to root and one user. Diagnostics print it with
/// the user filled in; docs and packaging should reproduce this text.
pub const HARDENING_POLICY_TEMPLATE: &str = "<busconfig>\
<policy context=\"default\"><deny send_destination=\"inputremapper.Control\"/></policy>\
<policy user=\"root\"><allow send_destination=\"inputremapper.Control\"/></policy>\
<policy user=\"YOUR_USER\"><allow send_destination=\"inputremapper.Control\"/></policy>\
</busconfig>";

/// [`HARDENING_POLICY_TEMPLATE`] for `user`.
pub fn hardening_policy(user: &str) -> String {
    HARDENING_POLICY_TEMPLATE.replace(POLICY_USER_PLACEHOLDER, user)
}

fn hardening_hint(p: &dyn SystemProbe) -> FixHint {
    let user = match p.run("id", &["-un"]) {
        CmdOutcome::Finished {
            success: true,
            stdout,
        } if !stdout.trim().is_empty() => stdout.trim().to_string(),
        _ => "YOUR_USER".to_string(),
    };
    let write = format!(
        "printf '%s\\n' '{}' | sudo tee {DROP_IN}",
        hardening_policy(&user)
    );
    FixHint {
        summary: format!(
            "Limit input-remapper's D-Bus interface to root and '{user}' with a policy drop-in, then reload D-Bus. TuxRazer never installs this for you. Verify afterwards that another user gets 'Access denied'."
        ),
        commands: vec![write, "sudo systemctl reload dbus".to_string()],
        requires_root: true,
    }
}

fn is_hardened(p: &dyn SystemProbe) -> bool {
    let needle = format!("deny send_destination=\"{BUS_NAME}\"");
    let dir = Path::new("/etc/dbus-1/system.d");
    p.list_dir(dir).unwrap_or_default().iter().any(|f| {
        p.read_to_string(&dir.join(f))
            .is_some_and(|t| t.contains(&needle))
    })
}

pub fn security(p: &dyn SystemProbe, _ctx: &Ctx) -> DiagnosticCheck {
    const ID: &str = "remap.security";
    const TITLE: &str = "input-remapper D-Bus access";
    if !install(p).installed {
        return skipped(ID, TITLE);
    }
    if is_hardened(p) {
        return check(
            ID,
            TITLE,
            CheckStatus::Pass,
            format!("A local D-Bus policy restricts who can call {BUS_NAME}."),
            None,
        );
    }
    let policy = POLICY_DIRS
        .iter()
        .map(|d| Path::new(d).join(format!("{BUS_NAME}.conf")))
        .find(|f| p.exists(f));
    let found = policy
        .map(|f| f.display().to_string())
        .unwrap_or_else(|| "its packaged policy".to_string());
    check(
        ID,
        TITLE,
        CheckStatus::Warn,
        format!(
            "input-remapper's D-Bus policy ({found}) lets any local user drive its root service: stop or start remapping and load presets from any directory, which can type keystrokes into your session. Low risk on a single-user PC."
        ),
        Some(hardening_hint(p)),
    )
}
