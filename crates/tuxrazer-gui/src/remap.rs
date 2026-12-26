// SPDX-License-Identifier: GPL-3.0-or-later
//! Remap profile helpers: limits mirroring the backend's validation,
//! summaries and Hyprland bind suggestions. Ported from ui/src/lib/remap.ts.

use crate::evdev::HyprKeys;
use crate::evdev::{combo_label, hyprland_bind_problem, hyprland_keys, is_known_code, key_label};
use tuxrazer_core::remap::*;

pub mod limits {
    pub const COMBO_MIN: usize = 1;
    pub const COMBO_MAX: usize = 6;
    pub const MACRO_MIN_STEPS: usize = 1;
    pub const MACRO_MAX_STEPS: usize = 200;
    pub const WAIT_MAX_MS: u32 = 10_000;
    pub const TEXT_MAX_CHARS: usize = 500;
    /// input-remapper tasks a macro may compile to (its parser fails near 986).
    pub const MACRO_MAX_TASKS: usize = 900;
    pub const THRESHOLD_MIN: u32 = 10;
    pub const THRESHOLD_MAX: u32 = 1000;
    /// The slider covers the useful range; the field goes up to THRESHOLD_MAX.
    pub const THRESHOLD_SLIDER_MAX: u32 = 300;
    pub const NAME_MAX_CHARS: usize = 128;
}
use limits::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

pub const DIRECTIONS: [Direction; 4] = [
    Direction::Up,
    Direction::Down,
    Direction::Left,
    Direction::Right,
];

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Direction::Up => "Swipe up",
            Direction::Down => "Swipe down",
            Direction::Left => "Swipe left",
            Direction::Right => "Swipe right",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Direction::Up => "up",
            Direction::Down => "down",
            Direction::Left => "left",
            Direction::Right => "right",
        }
    }
    fn arrow(self) -> &'static str {
        match self {
            Direction::Up => "KEY_UP",
            Direction::Down => "KEY_DOWN",
            Direction::Left => "KEY_LEFT",
            Direction::Right => "KEY_RIGHT",
        }
    }
}

pub fn gesture_slot(g: &Gesture, d: Direction) -> &GestureAction {
    match d {
        Direction::Up => &g.up,
        Direction::Down => &g.down,
        Direction::Left => &g.left,
        Direction::Right => &g.right,
    }
}

pub fn gesture_slot_mut(g: &mut Gesture, d: Direction) -> &mut GestureAction {
    match d {
        Direction::Up => &mut g.up,
        Direction::Down => &mut g.down,
        Direction::Left => &mut g.left,
        Direction::Right => &mut g.right,
    }
}

/// Super+Ctrl+arrow per direction; the click keeps the button's own action.
pub fn default_gesture() -> Gesture {
    let keys = |d: Direction| GestureAction::Keys {
        combo: vec![
            "KEY_LEFTMETA".into(),
            "KEY_LEFTCTRL".into(),
            d.arrow().into(),
        ],
    };
    Gesture {
        threshold: DEFAULT_GESTURE_THRESHOLD,
        up: keys(Direction::Up),
        down: keys(Direction::Down),
        left: keys(Direction::Left),
        right: keys(Direction::Right),
        click: GestureAction::Original,
    }
}

pub const LEFT: &str = "BTN_LEFT";
pub const RIGHT: &str = "BTN_RIGHT";

// ---------------------------------------------------------------- validation

pub fn combo_error(combo: &[String]) -> Option<String> {
    if combo.len() < COMBO_MIN {
        return Some("Choose at least one key.".into());
    }
    if combo.len() > COMBO_MAX {
        return Some(format!("A combination can have at most {COMBO_MAX} keys."));
    }
    let mut seen = std::collections::HashSet::new();
    if !combo.iter().all(|c| seen.insert(c)) {
        return Some("A key appears twice in the combination.".into());
    }
    combo
        .iter()
        .find(|c| !is_known_code(c))
        .map(|bad| format!("Unknown key {bad}."))
}

pub fn step_error(step: &MacroStep) -> Option<String> {
    match step {
        MacroStep::Keys { combo } => combo_error(combo),
        MacroStep::WaitMs { ms } => {
            (*ms < 1 || *ms > WAIT_MAX_MS).then(|| format!("Waits must be 1–{WAIT_MAX_MS} ms."))
        }
        MacroStep::Text { text } => {
            let n = text.encode_utf16().count();
            if n == 0 {
                Some("Type the text to send.".into())
            } else if n > TEXT_MAX_CHARS {
                Some(format!("Text can be at most {TEXT_MAX_CHARS} characters."))
            } else {
                None
            }
        }
    }
}

/// Approximate input-remapper tasks to type one character (es layout,
/// erring high; the backend has the exact count).
fn char_tasks(c: char) -> usize {
    const SHIFTED_DEAD: [char; 2] = ['\u{0308}', '\u{0302}'];
    const DEAD: [char; 2] = ['\u{0301}', '\u{0300}'];
    if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ' ' | 'ñ' | 'ç') {
        return 1;
    }
    if c.is_ascii_uppercase() || matches!(c, 'Ñ' | 'Ç') {
        return 2;
    }
    if c == '´' {
        return 2;
    }
    if c == '¨' {
        return 4;
    }
    if let Some((base, marks)) = decompose(c)
        && !marks.is_empty()
        && marks
            .iter()
            .all(|m| DEAD.contains(m) || SHIFTED_DEAD.contains(m))
    {
        let dead: usize = marks
            .iter()
            .map(|m| if SHIFTED_DEAD.contains(m) { 2 } else { 1 })
            .sum();
        return dead + char_tasks(base);
    }
    2
}

/// Canonical decomposition of the accented Latin letters the es layout
/// types with a dead key (enough for the estimate).
fn decompose(c: char) -> Option<(char, Vec<char>)> {
    const TABLE: &[(char, char, char)] = &[
        ('á', 'a', '\u{0301}'),
        ('é', 'e', '\u{0301}'),
        ('í', 'i', '\u{0301}'),
        ('ó', 'o', '\u{0301}'),
        ('ú', 'u', '\u{0301}'),
        ('ý', 'y', '\u{0301}'),
        ('Á', 'A', '\u{0301}'),
        ('É', 'E', '\u{0301}'),
        ('Í', 'I', '\u{0301}'),
        ('Ó', 'O', '\u{0301}'),
        ('Ú', 'U', '\u{0301}'),
        ('Ý', 'Y', '\u{0301}'),
        ('à', 'a', '\u{0300}'),
        ('è', 'e', '\u{0300}'),
        ('ì', 'i', '\u{0300}'),
        ('ò', 'o', '\u{0300}'),
        ('ù', 'u', '\u{0300}'),
        ('À', 'A', '\u{0300}'),
        ('È', 'E', '\u{0300}'),
        ('Ì', 'I', '\u{0300}'),
        ('Ò', 'O', '\u{0300}'),
        ('Ù', 'U', '\u{0300}'),
        ('ä', 'a', '\u{0308}'),
        ('ë', 'e', '\u{0308}'),
        ('ï', 'i', '\u{0308}'),
        ('ö', 'o', '\u{0308}'),
        ('ü', 'u', '\u{0308}'),
        ('ÿ', 'y', '\u{0308}'),
        ('Ä', 'A', '\u{0308}'),
        ('Ë', 'E', '\u{0308}'),
        ('Ï', 'I', '\u{0308}'),
        ('Ö', 'O', '\u{0308}'),
        ('Ü', 'U', '\u{0308}'),
        ('â', 'a', '\u{0302}'),
        ('ê', 'e', '\u{0302}'),
        ('î', 'i', '\u{0302}'),
        ('ô', 'o', '\u{0302}'),
        ('û', 'u', '\u{0302}'),
        ('Â', 'A', '\u{0302}'),
        ('Ê', 'E', '\u{0302}'),
        ('Î', 'I', '\u{0302}'),
        ('Ô', 'O', '\u{0302}'),
        ('Û', 'U', '\u{0302}'),
    ];
    TABLE
        .iter()
        .find(|(x, _, _)| *x == c)
        .map(|(_, b, m)| (*b, vec![*m]))
}

/// Approximate tasks a macro compiles to; compare with MACRO_MAX_TASKS.
pub fn macro_task_estimate(steps: &[MacroStep]) -> usize {
    steps
        .iter()
        .map(|s| match s {
            MacroStep::Keys { combo } => combo.len(),
            MacroStep::WaitMs { .. } => 1,
            MacroStep::Text { text } => text.chars().map(char_tasks).sum(),
        })
        .sum()
}

pub fn macro_length_warning(steps: &[MacroStep]) -> Option<String> {
    let n = macro_task_estimate(steps);
    (n > MACRO_MAX_TASKS).then(|| {
        format!(
            "This macro is too long: it expands to about {n} key presses and waits, and the limit is {MACRO_MAX_TASKS}. Accented letters and capitals count double or more. Shorten the text or split it across buttons, or saving will fail."
        )
    })
}

pub fn macro_error(steps: &[MacroStep]) -> Option<String> {
    if steps.len() < MACRO_MIN_STEPS {
        return Some("Add at least one step.".into());
    }
    if steps.len() > MACRO_MAX_STEPS {
        return Some(format!("A macro can have at most {MACRO_MAX_STEPS} steps."));
    }
    steps
        .iter()
        .enumerate()
        .find_map(|(i, s)| step_error(s).map(|e| format!("Step {}: {e}", i + 1)))
}

fn gesture_action_error(a: &GestureAction) -> Option<String> {
    match a {
        GestureAction::Keys { combo } => combo_error(combo),
        _ => None,
    }
}

pub fn gesture_error(g: &Gesture) -> Option<String> {
    if g.threshold < THRESHOLD_MIN || g.threshold > THRESHOLD_MAX {
        return Some(format!(
            "The threshold must be {THRESHOLD_MIN}–{THRESHOLD_MAX}."
        ));
    }
    for d in DIRECTIONS {
        if let Some(e) = gesture_action_error(gesture_slot(g, d)) {
            return Some(format!("{}: {e}", d.label()));
        }
    }
    gesture_action_error(&g.click).map(|e| format!("Click: {e}"))
}

pub const DPI_TIMING_NOTE: &str = "This mouse reports its DPI button only when a short press is released, or about a second into a hold, so nothing can start the instant you press it. For a gesture that starts at once, use a side button or the wheel click.";
pub const DRIVER_MODE_NOTE: &str = "While a profile uses the DPI button, the mouse is switched to driver mode and stops cycling DPI by itself. If DPI click is left unassigned, TuxRazer cycles your DPI stages on a short press while it is running. Stop remapping returns the mouse to normal.";

pub fn uses_driver_mode(bindings: &[Binding], inputs: &[RemapInput]) -> bool {
    bindings.iter().any(|b| {
        inputs
            .iter()
            .find(|i| i.code == b.input)
            .is_some_and(|i| i.requires_driver_mode)
    })
}

/// Why a gesture cannot be assigned to this input right now.
pub fn gesture_unavailable_reason(
    input: &RemapInput,
    status: Option<&RemapStatus>,
) -> Option<&'static str> {
    if !input.gesture_capable && input.requires_driver_mode {
        return Some(
            "A DPI click is only reported once the press is released, so it cannot be a gesture button. Use DPI hold.",
        );
    }
    if !input.gesture_capable {
        return Some(if input.kind == InputKind::Key {
            "Gestures need a mouse button: keyboard keys cannot be gesture buttons."
        } else {
            "The left and right buttons cannot be gesture buttons."
        });
    }
    if !status.is_some_and(|s| s.installed && s.daemon_running) {
        return Some("Gestures need input-remapper running; see the status above.");
    }
    if !status.is_some_and(|s| s.gestures_supported) {
        return Some(
            "Your input-remapper build has no gesture support, so gestures cannot be used.",
        );
    }
    None
}

pub fn action_error(action: &RemapAction) -> Option<String> {
    match action {
        RemapAction::Keys { combo } => combo_error(combo),
        RemapAction::Macro { steps } => macro_error(steps),
        RemapAction::Disable => None,
        RemapAction::Gesture { gesture } => gesture_error(gesture),
    }
}

/// Disabling `input` would leave neither left nor right click working.
pub fn would_disable_both_clicks(bindings: &[Binding], input: &str) -> bool {
    if input != LEFT && input != RIGHT {
        return false;
    }
    let other = if input == LEFT { RIGHT } else { LEFT };
    bindings
        .iter()
        .any(|b| b.input == other && b.action == RemapAction::Disable)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileIssue {
    pub input: Option<String>,
    pub message: String,
}

/// Every reason the backend would reject the profile.
pub fn profile_issues(
    profile: &RemapProfile,
    inputs: &[RemapInput],
    status: Option<&RemapStatus>,
) -> Vec<ProfileIssue> {
    let mut issues = Vec::new();
    let mut push = |input: Option<&str>, message: String| {
        issues.push(ProfileIssue {
            input: input.map(str::to_owned),
            message,
        })
    };
    if profile.name.trim().is_empty() {
        push(None, "The profile needs a name.".into());
    }
    let mut seen = std::collections::HashSet::new();
    for b in &profile.bindings {
        let input = inputs.iter().find(|i| i.code == b.input);
        let label = input.map_or(b.input.as_str(), |i| i.label.as_str());
        if !seen.insert(b.input.as_str()) {
            push(
                Some(&b.input),
                format!("{label} has more than one binding."),
            );
        }
        let Some(input) = input else {
            push(
                Some(&b.input),
                format!("{} is not an input of this device.", b.input),
            );
            continue;
        };
        if let Some(e) = action_error(&b.action) {
            push(Some(&b.input), format!("{label}: {e}"));
        }
        if matches!(b.action, RemapAction::Gesture { .. })
            && let Some(why) = gesture_unavailable_reason(input, status)
            // A stopped daemon does not make the saved profile invalid.
            && (!input.gesture_capable || status.is_some_and(|s| !s.gestures_supported))
        {
            push(Some(&b.input), format!("{label}: {why}"));
        }
    }
    let disabled = |code: &str| {
        profile
            .bindings
            .iter()
            .any(|b| b.input == code && b.action == RemapAction::Disable)
    };
    if disabled(LEFT) && disabled(RIGHT) {
        push(
            None,
            "The left and right buttons cannot both be disabled.".into(),
        );
    }
    issues
}

// ------------------------------------------------------------------- editing

/// Replaces (or with `None`, removes) the binding of `input`.
pub fn set_binding(bindings: &[Binding], input: &str, action: Option<RemapAction>) -> Vec<Binding> {
    let Some(action) = action else {
        return bindings
            .iter()
            .filter(|b| b.input != input)
            .cloned()
            .collect();
    };
    let next = Binding {
        input: input.to_owned(),
        action,
    };
    match bindings.iter().position(|b| b.input == input) {
        None => bindings.iter().cloned().chain([next]).collect(),
        Some(index) => bindings
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                if b.input != input {
                    Some(b.clone())
                } else if i == index {
                    Some(next.clone())
                } else {
                    None
                }
            })
            .collect(),
    }
}

/// A fresh profile id (`remap-` + time and a counter, charset-safe).
pub fn new_profile_id() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!(
        "remap-{:x}-{:x}-{:x}",
        t.as_secs(),
        t.subsec_nanos(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn new_remap_profile(
    device_id: &str,
    name: &str,
    bindings: Vec<Binding>,
    now: &str,
) -> RemapProfile {
    RemapProfile {
        schema_version: REMAP_SCHEMA_VERSION,
        id: new_profile_id(),
        name: name.trim().to_owned(),
        device_id: device_id.to_owned(),
        bindings,
        created_at: now.to_owned(),
        updated_at: now.to_owned(),
    }
}

/// The profiles differ in what the user edits (name, bindings).
pub fn profile_changed(a: &RemapProfile, b: &RemapProfile) -> bool {
    a.name != b.name || a.bindings != b.bindings
}

// ----------------------------------------------------------------- summaries

fn gesture_action_summary(a: &GestureAction) -> String {
    match a {
        GestureAction::Original => "original click".into(),
        GestureAction::Nothing => "nothing".into(),
        GestureAction::Keys { combo } => combo_label(combo),
    }
}

pub fn action_summary(action: &RemapAction) -> String {
    match action {
        RemapAction::Keys { combo } => combo_label(combo),
        RemapAction::Macro { steps } => format!(
            "Macro ({} step{})",
            steps.len(),
            if steps.len() == 1 { "" } else { "s" }
        ),
        RemapAction::Disable => "Disabled".into(),
        RemapAction::Gesture { gesture } => format!(
            "Gesture: {}",
            DIRECTIONS
                .iter()
                .map(|d| format!(
                    "{} {}",
                    d.id(),
                    gesture_action_summary(gesture_slot(gesture, *d))
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

pub fn input_label(code: &str, inputs: &[RemapInput]) -> String {
    inputs
        .iter()
        .find(|i| i.code == code)
        .map_or_else(|| key_label(code), |i| i.label.clone())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Pending,
    Fail,
    Idle,
}

/// Human text for input-remapper's injection state.
pub fn injection_label(state: Option<&str>) -> (String, Tone) {
    match state {
        Some("RUNNING") => ("Active".into(), Tone::Ok),
        Some("STARTING") => ("Starting…".into(), Tone::Ok),
        Some("NO_GRAB") => ("Could not grab the device".into(), Tone::Fail),
        Some("FAILED" | "UPGRADE_EVDEV") => ("Failed".into(), Tone::Fail),
        Some("STOPPED" | "UNKNOWN") | None => ("Not active".into(), Tone::Idle),
        Some(other) => (other.into(), Tone::Pending),
    }
}

// ------------------------------------------------------------------ Hyprland

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HyprFormat {
    #[default]
    Lua,
    Conf,
}

impl HyprFormat {
    pub fn file(self) -> &'static str {
        match self {
            HyprFormat::Lua => "~/.config/hypr/hyprland.lua",
            HyprFormat::Conf => "~/.config/hypr/hyprland.conf",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HyprAction {
    WorkspaceNext,
    WorkspacePrev,
    Overview,
    Exec,
    ToggleSpecial,
    ToggleFloating,
}

pub const HYPR_PRESETS: [(HyprAction, &str); 4] = [
    (HyprAction::WorkspaceNext, "Next workspace"),
    (HyprAction::WorkspacePrev, "Previous workspace"),
    (HyprAction::Overview, "Toggle overview (your command)"),
    (HyprAction::Exec, "Run a command"),
];

pub fn hyprland_dispatcher(format: HyprFormat, action: HyprAction) -> &'static str {
    match (format, action) {
        (HyprFormat::Conf, HyprAction::WorkspaceNext) => "workspace, e+1",
        (HyprFormat::Conf, HyprAction::WorkspacePrev) => "workspace, e-1",
        (HyprFormat::Conf, HyprAction::Overview) => "exec, your-overview-command",
        (HyprFormat::Conf, HyprAction::Exec) => "exec, your-command",
        (HyprFormat::Conf, HyprAction::ToggleSpecial) => "togglespecialworkspace",
        (HyprFormat::Conf, HyprAction::ToggleFloating) => "togglefloating",
        (HyprFormat::Lua, HyprAction::WorkspaceNext) => r#"hl.dsp.focus({ workspace = "e+1" })"#,
        (HyprFormat::Lua, HyprAction::WorkspacePrev) => r#"hl.dsp.focus({ workspace = "e-1" })"#,
        (HyprFormat::Lua, HyprAction::Overview | HyprAction::ToggleSpecial) => {
            r#"hl.dsp.exec_cmd("your-overview-command")"#
        }
        (HyprFormat::Lua, HyprAction::Exec) => r#"hl.dsp.exec_cmd("your-command")"#,
        (HyprFormat::Lua, HyprAction::ToggleFloating) => {
            r#"hl.dsp.window.float({ action = "toggle" })"#
        }
    }
}

pub fn hyprland_line(format: HyprFormat, keys: &HyprKeys, action: HyprAction) -> String {
    let d = hyprland_dispatcher(format, action);
    match format {
        HyprFormat::Conf => format!("bind = {}, {}, {d}", keys.mods, keys.key),
        HyprFormat::Lua => {
            let parts: Vec<&str> = keys
                .mods
                .split(' ')
                .filter(|s| !s.is_empty())
                .chain([keys.key.as_str()])
                .collect();
            format!("hl.bind(\"{}\", {d})", parts.join(" + "))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HyprSuggestion {
    /// Input + slot + combo, so edits reset when the combo changes.
    pub key: String,
    pub source: String,
    pub keys: HyprKeys,
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HyprWarning {
    pub key: String,
    pub source: String,
    pub message: String,
}

struct Candidate {
    key: String,
    source: String,
    combo: Vec<String>,
    action: HyprAction,
}

fn direction_action(d: Direction) -> HyprAction {
    match d {
        Direction::Right => HyprAction::WorkspaceNext,
        Direction::Left => HyprAction::WorkspacePrev,
        Direction::Up => HyprAction::ToggleSpecial,
        Direction::Down => HyprAction::ToggleFloating,
    }
}

/// Worth binding: has a modifier, or is a spare key (F13–F24).
fn bindable(combo: &[String]) -> bool {
    combo.len() > 1
        || combo.iter().any(|c| {
            c.strip_prefix("KEY_F")
                .and_then(|n| n.parse::<u32>().ok())
                .is_some_and(|n| (13..=24).contains(&n))
        })
}

fn candidates(bindings: &[Binding], inputs: &[RemapInput]) -> Vec<Candidate> {
    let mut out = Vec::new();
    for b in bindings {
        let label = input_label(&b.input, inputs);
        match &b.action {
            RemapAction::Keys { combo } if bindable(combo) => out.push(Candidate {
                key: b.input.clone(),
                source: label,
                combo: combo.clone(),
                action: HyprAction::Exec,
            }),
            RemapAction::Gesture { gesture: g } => {
                for d in DIRECTIONS {
                    if let GestureAction::Keys { combo } = gesture_slot(g, d) {
                        out.push(Candidate {
                            key: format!("{}:{}", b.input, d.id()),
                            source: format!("{label} · {}", d.label().to_lowercase()),
                            combo: combo.clone(),
                            action: direction_action(d),
                        });
                    }
                }
                if let GestureAction::Keys { combo } = &g.click
                    && bindable(combo)
                {
                    out.push(Candidate {
                        key: format!("{}:click", b.input),
                        source: format!("{label} · click"),
                        combo: combo.clone(),
                        action: HyprAction::Exec,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

pub fn hyprland_suggestions(
    bindings: &[Binding],
    inputs: &[RemapInput],
    format: HyprFormat,
) -> Vec<HyprSuggestion> {
    candidates(bindings, inputs)
        .into_iter()
        .filter_map(|c| {
            let k = hyprland_keys(&c.combo)?;
            Some(HyprSuggestion {
                key: format!("{}:{}", c.key, c.combo.join("+")),
                line: hyprland_line(format, &k, c.action),
                source: c.source,
                keys: k,
            })
        })
        .collect()
}

pub fn hyprland_warnings(bindings: &[Binding], inputs: &[RemapInput]) -> Vec<HyprWarning> {
    candidates(bindings, inputs)
        .into_iter()
        .filter_map(|c| {
            hyprland_bind_problem(&c.combo).map(|m| HyprWarning {
                key: format!("{}:{}", c.key, c.combo.join("+")),
                source: c.source,
                message: m.into(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(code: &str, label: &str, gesture: bool) -> RemapInput {
        RemapInput {
            code: code.into(),
            kind: InputKind::MouseButton,
            label: label.into(),
            gesture_capable: gesture,
            requires_driver_mode: false,
        }
    }

    fn inputs() -> Vec<RemapInput> {
        vec![
            input("BTN_LEFT", "Left button", false),
            input("BTN_RIGHT", "Right button", false),
            input("BTN_SIDE", "Side button", true),
            input("BTN_EXTRA", "Forward button", true),
        ]
    }

    fn ready() -> RemapStatus {
        RemapStatus {
            installed: true,
            daemon_running: true,
            version: Some("2.2.1".into()),
            gestures_supported: true,
            detail: None,
        }
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    fn keys(v: &[&str]) -> RemapAction {
        RemapAction::Keys { combo: s(v) }
    }

    fn text(t: &str) -> MacroStep {
        MacroStep::Text { text: t.into() }
    }

    fn b(input: &str, action: RemapAction) -> Binding {
        Binding {
            input: input.into(),
            action,
        }
    }

    fn profile(name: &str, bindings: Vec<Binding>) -> RemapProfile {
        new_remap_profile("dev", name, bindings, "2026-01-01T00:00:00Z")
    }

    #[test]
    fn accepts_one_to_six_keys_per_combo() {
        assert!(action_error(&keys(&[])).unwrap().contains("at least one"));
        assert_eq!(action_error(&keys(&["KEY_A"])), None);
        let six = [
            "KEY_LEFTCTRL",
            "KEY_LEFTSHIFT",
            "KEY_LEFTALT",
            "KEY_LEFTMETA",
            "KEY_A",
            "KEY_B",
        ];
        assert_eq!(action_error(&keys(&six)), None);
        let mut seven = six.to_vec();
        seven.push("KEY_C");
        assert!(action_error(&keys(&seven)).unwrap().contains("at most 6"));
        assert!(
            action_error(&keys(&["KEY_A", "KEY_A"]))
                .unwrap()
                .contains("twice")
        );
        assert!(
            action_error(&keys(&["oops"]))
                .unwrap()
                .contains("Unknown key")
        );
    }

    #[test]
    fn estimates_macro_tasks_like_the_backend() {
        assert_eq!(macro_task_estimate(&[text("hola mundo 1")]), 12);
        assert_eq!(macro_task_estimate(&[text("Añ")]), 3);
        assert_eq!(macro_task_estimate(&[text("á")]), 2);
        assert_eq!(macro_task_estimate(&[text("Á")]), 3);
        assert_eq!(macro_task_estimate(&[text("ü")]), 3);
        assert_eq!(macro_task_estimate(&[text("´")]), 2);
        assert_eq!(
            macro_task_estimate(&[
                MacroStep::Keys {
                    combo: s(&["KEY_LEFTCTRL", "KEY_LEFTSHIFT", "KEY_T"])
                },
                MacroStep::WaitMs { ms: 10 },
            ]),
            4
        );
        let w = macro_length_warning(&[text(&"á".repeat(500))]).unwrap();
        assert!(w.contains("about 1000") && w.contains("limit is 900"));
        assert_eq!(macro_length_warning(&[text(&"a".repeat(500))]), None);
        let longest = vec![text(&"a".repeat(450)), text(&"a".repeat(450))];
        assert_eq!(macro_length_warning(&longest), None);
        let mut over = longest;
        over.push(MacroStep::WaitMs { ms: 1 });
        assert!(macro_length_warning(&over).is_some());
    }

    #[test]
    fn limits_macro_steps_waits_and_text() {
        assert!(macro_error(&[]).unwrap().contains("at least one"));
        let wait = MacroStep::WaitMs { ms: 10 };
        assert_eq!(macro_error(&vec![wait.clone(); MACRO_MAX_STEPS]), None);
        assert!(
            macro_error(&vec![wait; MACRO_MAX_STEPS + 1])
                .unwrap()
                .contains("at most 200")
        );
        assert_eq!(macro_error(&[MacroStep::WaitMs { ms: 10_000 }]), None);
        assert!(
            macro_error(&[MacroStep::WaitMs { ms: 10_001 }])
                .unwrap()
                .starts_with("Step 1: Waits")
        );
        assert!(macro_error(&[MacroStep::WaitMs { ms: 0 }]).is_some());
        assert_eq!(macro_error(&[text(&"x".repeat(500))]), None);
        assert!(
            macro_error(&[text(&"x".repeat(501))])
                .unwrap()
                .contains("at most 500")
        );
        assert!(macro_error(&[text("")]).unwrap().contains("Type the text"));
    }

    #[test]
    fn checks_gesture_threshold_and_slots() {
        let g = default_gesture();
        assert_eq!(g.threshold, 50);
        let act = |g: Gesture| action_error(&RemapAction::Gesture { gesture: g });
        assert_eq!(act(g.clone()), None);
        assert!(
            act(Gesture {
                threshold: 9,
                ..g.clone()
            })
            .unwrap()
            .contains("10–1000")
        );
        assert_eq!(
            act(Gesture {
                threshold: 1000,
                ..g.clone()
            }),
            None
        );
        assert!(
            act(Gesture {
                threshold: 1001,
                ..g.clone()
            })
            .unwrap()
            .contains("10–1000")
        );
        let bad = Gesture {
            up: GestureAction::Keys { combo: vec![] },
            ..g.clone()
        };
        assert!(act(bad).unwrap().contains("Swipe up"));
        let bad_click = Gesture {
            click: GestureAction::Keys { combo: vec![] },
            ..g
        };
        assert!(act(bad_click).unwrap().starts_with("Click:"));
    }

    #[test]
    fn gesture_needs_capable_input_and_input_remapper() {
        let i = inputs();
        let st = ready();
        assert_eq!(gesture_unavailable_reason(&i[2], Some(&st)), None);
        assert!(
            gesture_unavailable_reason(&i[0], Some(&st))
                .unwrap()
                .contains("left and right")
        );
        let no_g = RemapStatus {
            gestures_supported: false,
            ..ready()
        };
        assert!(
            gesture_unavailable_reason(&i[2], Some(&no_g))
                .unwrap()
                .contains("no gesture support")
        );
        let stopped = RemapStatus {
            daemon_running: false,
            ..ready()
        };
        assert!(
            gesture_unavailable_reason(&i[2], Some(&stopped))
                .unwrap()
                .contains("running")
        );
        assert!(
            gesture_unavailable_reason(&i[2], None)
                .unwrap()
                .contains("running")
        );
        let key = RemapInput {
            kind: InputKind::Key,
            gesture_capable: false,
            ..i[2].clone()
        };
        assert!(
            gesture_unavailable_reason(&key, Some(&st))
                .unwrap()
                .contains("keyboard keys")
        );
        let dpi_click = RemapInput {
            gesture_capable: false,
            requires_driver_mode: true,
            ..i[2].clone()
        };
        assert!(
            gesture_unavailable_reason(&dpi_click, Some(&st))
                .unwrap()
                .contains("DPI hold")
        );
    }

    #[test]
    fn keeps_one_binding_per_input() {
        let mut v = set_binding(&[], "BTN_SIDE", Some(RemapAction::Disable));
        v = set_binding(&v, "BTN_EXTRA", Some(keys(&["KEY_A"])));
        v = set_binding(&v, "BTN_SIDE", Some(keys(&["KEY_B"])));
        assert_eq!(
            v,
            vec![
                b("BTN_SIDE", keys(&["KEY_B"])),
                b("BTN_EXTRA", keys(&["KEY_A"]))
            ]
        );
        let inputs: Vec<_> = set_binding(&v, "BTN_SIDE", None)
            .into_iter()
            .map(|x| x.input)
            .collect();
        assert_eq!(inputs, ["BTN_EXTRA"]);
        // Duplicates collapse into the first one.
        let dup = vec![
            b("BTN_SIDE", RemapAction::Disable),
            b("BTN_SIDE", RemapAction::Disable),
        ];
        assert_eq!(
            set_binding(&dup, "BTN_SIDE", Some(keys(&["KEY_A"]))).len(),
            1
        );
    }

    #[test]
    fn never_allows_disabling_both_clicks() {
        let v = set_binding(&[], "BTN_RIGHT", Some(RemapAction::Disable));
        assert!(would_disable_both_clicks(&v, "BTN_LEFT"));
        assert!(!would_disable_both_clicks(&v, "BTN_SIDE"));
        assert!(!would_disable_both_clicks(&[], "BTN_LEFT"));
        let p = profile("P", set_binding(&v, "BTN_LEFT", Some(RemapAction::Disable)));
        let msgs: Vec<_> = profile_issues(&p, &inputs(), Some(&ready()))
            .into_iter()
            .map(|i| i.message)
            .collect();
        assert!(msgs.contains(&"The left and right buttons cannot both be disabled.".to_owned()));
    }

    #[test]
    fn reports_unknown_inputs_duplicates_and_bad_gestures() {
        let p = profile(
            "  ",
            vec![
                b("BTN_SIDE", RemapAction::Disable),
                b("BTN_SIDE", RemapAction::Disable),
                b("BTN_TASK", RemapAction::Disable),
                b(
                    "BTN_LEFT",
                    RemapAction::Gesture {
                        gesture: default_gesture(),
                    },
                ),
            ],
        );
        let msgs: Vec<_> = profile_issues(&p, &inputs(), Some(&ready()))
            .into_iter()
            .map(|i| i.message)
            .collect();
        assert_eq!(
            msgs,
            [
                "The profile needs a name.",
                "Side button has more than one binding.",
                "BTN_TASK is not an input of this device.",
                "Left button: The left and right buttons cannot be gesture buttons.",
            ]
        );
    }

    #[test]
    fn flags_gestures_without_support_but_not_when_stopped() {
        let p = profile(
            "P",
            vec![b(
                "BTN_SIDE",
                RemapAction::Gesture {
                    gesture: default_gesture(),
                },
            )],
        );
        let stopped = RemapStatus {
            daemon_running: false,
            ..ready()
        };
        assert!(profile_issues(&p, &inputs(), Some(&stopped)).is_empty());
        let unsupported = RemapStatus {
            gestures_supported: false,
            ..ready()
        };
        assert_eq!(profile_issues(&p, &inputs(), Some(&unsupported)).len(), 1);
    }

    #[test]
    fn profile_ids_and_changes() {
        let a = profile("P", vec![]);
        let b2 = profile("P", vec![]);
        assert_ne!(a.id, b2.id);
        assert!(a.id.starts_with("remap-") && a.id.len() <= 64);
        assert!(
            a.id.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        );
        assert!(!profile_changed(&a, &a.clone()));
        let renamed = RemapProfile {
            name: "Q".into(),
            ..a.clone()
        };
        assert!(profile_changed(&a, &renamed));
        assert_eq!(new_remap_profile("d", "  x ", vec![], "t").name, "x");
    }

    #[test]
    fn summaries() {
        assert_eq!(
            action_summary(&keys(&["KEY_LEFTCTRL", "KEY_C"])),
            "Ctrl + C"
        );
        assert_eq!(
            action_summary(&RemapAction::Macro {
                steps: vec![MacroStep::WaitMs { ms: 1 }]
            }),
            "Macro (1 step)"
        );
        assert_eq!(action_summary(&RemapAction::Disable), "Disabled");
        let mut g = default_gesture();
        g.up = GestureAction::Nothing;
        assert_eq!(
            action_summary(&RemapAction::Gesture { gesture: g }),
            "Gesture: up nothing, down Super + Ctrl + ↓, left Super + Ctrl + ←, right Super + Ctrl + →"
        );
        assert_eq!(input_label("BTN_SIDE", &inputs()), "Side button");
        assert_eq!(input_label("KEY_A", &inputs()), "A");
    }

    #[test]
    fn suggests_a_bind_per_gesture_direction() {
        let mut g = default_gesture();
        g.up = GestureAction::Nothing;
        let lines = hyprland_suggestions(
            &[b("BTN_SIDE", RemapAction::Gesture { gesture: g })],
            &inputs(),
            HyprFormat::Conf,
        );
        let l: Vec<_> = lines.iter().map(|l| l.line.as_str()).collect();
        assert_eq!(
            l,
            [
                "bind = SUPER CTRL, down, togglefloating",
                "bind = SUPER CTRL, left, workspace, e-1",
                "bind = SUPER CTRL, right, workspace, e+1",
            ]
        );
        assert_eq!(lines[2].source, "Side button · swipe right");
    }

    #[test]
    fn suggests_combos_but_not_plain_keys_or_buttons() {
        let lines = hyprland_suggestions(
            &[
                b("BTN_SIDE", keys(&["KEY_LEFTMETA", "KEY_TAB"])),
                b("BTN_EXTRA", keys(&["KEY_BACK"])),
                b("BTN_LEFT", keys(&["KEY_LEFTCTRL", "BTN_LEFT"])),
                b("BTN_RIGHT", keys(&["KEY_F13"])),
            ],
            &inputs(),
            HyprFormat::Conf,
        );
        let l: Vec<_> = lines.iter().map(|l| l.line.as_str()).collect();
        assert_eq!(
            l,
            [
                "bind = SUPER, Tab, exec, your-command",
                "bind = , F13, exec, your-command"
            ]
        );
    }

    #[test]
    fn renders_lua_binds() {
        let lines: Vec<_> = hyprland_suggestions(
            &[
                b(
                    "BTN_SIDE",
                    RemapAction::Gesture {
                        gesture: default_gesture(),
                    },
                ),
                b("BTN_EXTRA", keys(&["KEY_F13"])),
            ],
            &inputs(),
            HyprFormat::Lua,
        )
        .into_iter()
        .map(|l| l.line)
        .collect();
        assert_eq!(
            lines,
            [
                r#"hl.bind("SUPER + CTRL + up", hl.dsp.exec_cmd("your-overview-command"))"#,
                r#"hl.bind("SUPER + CTRL + down", hl.dsp.window.float({ action = "toggle" }))"#,
                r#"hl.bind("SUPER + CTRL + left", hl.dsp.focus({ workspace = "e-1" }))"#,
                r#"hl.bind("SUPER + CTRL + right", hl.dsp.focus({ workspace = "e+1" }))"#,
                r#"hl.bind("F13", hl.dsp.exec_cmd("your-command"))"#,
            ]
        );
    }

    #[test]
    fn renders_every_preset_in_both_formats() {
        let k = HyprKeys {
            mods: "SUPER CTRL".into(),
            key: "code:47".into(),
        };
        let lua: Vec<_> = HYPR_PRESETS
            .iter()
            .map(|(a, _)| hyprland_line(HyprFormat::Lua, &k, *a))
            .collect();
        assert_eq!(
            lua,
            [
                r#"hl.bind("SUPER + CTRL + code:47", hl.dsp.focus({ workspace = "e+1" }))"#,
                r#"hl.bind("SUPER + CTRL + code:47", hl.dsp.focus({ workspace = "e-1" }))"#,
                r#"hl.bind("SUPER + CTRL + code:47", hl.dsp.exec_cmd("your-overview-command"))"#,
                r#"hl.bind("SUPER + CTRL + code:47", hl.dsp.exec_cmd("your-command"))"#,
            ]
        );
        let conf: Vec<_> = HYPR_PRESETS
            .iter()
            .map(|(a, _)| hyprland_line(HyprFormat::Conf, &k, *a))
            .collect();
        assert_eq!(
            conf,
            [
                "bind = SUPER CTRL, code:47, workspace, e+1",
                "bind = SUPER CTRL, code:47, workspace, e-1",
                "bind = SUPER CTRL, code:47, exec, your-overview-command",
                "bind = SUPER CTRL, code:47, exec, your-command",
            ]
        );
    }

    #[test]
    fn suggestion_keys_follow_the_combo_and_warnings_explain() {
        let a = hyprland_suggestions(
            &[b("BTN_SIDE", keys(&["KEY_LEFTMETA", "KEY_A"]))],
            &inputs(),
            HyprFormat::Conf,
        );
        let b2 = hyprland_suggestions(
            &[b("BTN_SIDE", keys(&["KEY_LEFTMETA", "KEY_B"]))],
            &inputs(),
            HyprFormat::Conf,
        );
        assert_ne!(a[0].key, b2[0].key);
        let w = hyprland_warnings(
            &[b("BTN_SIDE", keys(&["KEY_RIGHTALT", "KEY_A"]))],
            &inputs(),
        );
        assert_eq!(w.len(), 1);
        assert!(w[0].message.contains("AltGr"));
    }

    #[test]
    fn labels_injection_states() {
        assert_eq!(
            injection_label(Some("RUNNING")),
            ("Active".into(), Tone::Ok)
        );
        assert_eq!(injection_label(None).1, Tone::Idle);
        assert_eq!(injection_label(Some("NO_GRAB")).1, Tone::Fail);
        assert_eq!(
            injection_label(Some("WEIRD")),
            ("WEIRD".into(), Tone::Pending)
        );
    }

    #[test]
    fn driver_mode_detection() {
        let mut i = inputs();
        i[2].requires_driver_mode = true;
        assert!(uses_driver_mode(&[b("BTN_SIDE", RemapAction::Disable)], &i));
        assert!(!uses_driver_mode(
            &[b("BTN_EXTRA", RemapAction::Disable)],
            &i
        ));
    }
}
