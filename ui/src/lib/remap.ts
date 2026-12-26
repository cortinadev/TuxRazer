// SPDX-License-Identifier: GPL-3.0-or-later
// Pure helpers for remap profiles: limits (mirroring the backend's
// validation), summaries and Hyprland `bind =` suggestions.
import type { Binding } from "../bindings/Binding";
import type { Gesture } from "../bindings/Gesture";
import type { GestureAction } from "../bindings/GestureAction";
import type { MacroStep } from "../bindings/MacroStep";
import type { RemapAction } from "../bindings/RemapAction";
import type { RemapInput } from "../bindings/RemapInput";
import type { RemapProfile } from "../bindings/RemapProfile";
import type { RemapStatus } from "../bindings/RemapStatus";
import { comboLabel, hyprlandBindProblem, hyprlandKeys, isKnownCode, keyLabel } from "./evdev";

export const REMAP_SCHEMA_VERSION = 1;

/** Backend limits (crates/tuxrazer-core remap validation). */
export const LIMITS = {
  comboMin: 1,
  comboMax: 6,
  macroMinSteps: 1,
  macroMaxSteps: 200,
  waitMaxMs: 10_000,
  textMaxChars: 500,
  /**
   * input-remapper tasks a macro may compile to, after text expansion
   * (tuxrazer-remap MAX_MACRO_TASKS): its parser fails at about 986.
   */
  macroMaxTasks: 900,
  thresholdMin: 10,
  thresholdMax: 1000,
  /** The slider covers the useful range; the numeric field goes up to `thresholdMax`. */
  thresholdSliderMax: 300,
  nameMaxChars: 128,
} as const;

export const DEFAULT_GESTURE_THRESHOLD = 50;

export type Direction = "up" | "down" | "left" | "right";
export const DIRECTIONS: readonly Direction[] = ["up", "down", "left", "right"];
export const DIRECTION_LABELS: Record<Direction, string> = {
  up: "Swipe up",
  down: "Swipe down",
  left: "Swipe left",
  right: "Swipe right",
};

const ARROW: Record<Direction, string> = {
  up: "KEY_UP",
  down: "KEY_DOWN",
  left: "KEY_LEFT",
  right: "KEY_RIGHT",
};

/** Super+Ctrl+arrow for each direction; the click keeps the button's own action. */
export function defaultGesture(): Gesture {
  const keys = (d: Direction): GestureAction => ({
    kind: "keys",
    combo: ["KEY_LEFTMETA", "KEY_LEFTCTRL", ARROW[d]],
  });
  return {
    threshold: DEFAULT_GESTURE_THRESHOLD,
    up: keys("up"),
    down: keys("down"),
    left: keys("left"),
    right: keys("right"),
    click: { kind: "original" },
  };
}

export const LEFT = "BTN_LEFT";
export const RIGHT = "BTN_RIGHT";

// --------------------------------------------------------------- validation

export function comboError(combo: readonly string[]): string | null {
  if (combo.length < LIMITS.comboMin) return "Choose at least one key.";
  if (combo.length > LIMITS.comboMax)
    return `A combination can have at most ${LIMITS.comboMax} keys.`;
  if (new Set(combo).size !== combo.length) return "A key appears twice in the combination.";
  const bad = combo.find((c) => !isKnownCode(c));
  if (bad) return `Unknown key ${bad}.`;
  return null;
}

export function stepError(step: MacroStep): string | null {
  switch (step.kind) {
    case "keys":
      return comboError(step.combo);
    case "waitMs":
      if (!Number.isInteger(step.ms) || step.ms < 1 || step.ms > LIMITS.waitMaxMs)
        return `Waits must be 1–${LIMITS.waitMaxMs} ms.`;
      return null;
    case "text":
      if (step.text.length === 0) return "Type the text to send.";
      if (step.text.length > LIMITS.textMaxChars)
        return `Text can be at most ${LIMITS.textMaxChars} characters.`;
      return null;
  }
}

/** Combining marks typed with a dead key that needs Shift on es (¨ ^). */
const SHIFTED_DEAD_MARKS = new Set(["\u0308", "\u0302"]);
/** Combining marks typed with an unshifted dead key on es (´ `). */
const DEAD_MARKS = new Set(["\u0301", "\u0300"]);

/**
 * Approximate input-remapper tasks to type one character: one `key()` per
 * keystroke plus one `modify()` per Shift/AltGr. Errs on the high side for the
 * es layout (accents are a dead key plus the letter); the backend has the
 * exact count.
 */
function charTasks(c: string): number {
  if (/^[a-z0-9 ñç]$/.test(c)) return 1;
  if (/^[A-ZÑÇ]$/.test(c)) return 2;
  if (c === "´") return 2; // dead_acute twice
  if (c === "¨") return 4; // Shift+dead_diaeresis twice
  const [base = "", ...marks] = Array.from(c.normalize("NFD"));
  if (marks.length > 0 && marks.every((m) => DEAD_MARKS.has(m) || SHIFTED_DEAD_MARKS.has(m))) {
    const dead = marks.reduce((n, m) => n + (SHIFTED_DEAD_MARKS.has(m) ? 2 : 1), 0);
    return dead + charTasks(base);
  }
  // Other symbols mostly need Shift or AltGr.
  return 2;
}

/**
 * Approximate number of input-remapper tasks a macro compiles to: a key
 * combination is one task per key, a wait is one, and text expands per
 * character (see `charTasks`). Compare with `LIMITS.macroMaxTasks`.
 */
export function macroTaskEstimate(steps: readonly MacroStep[]): number {
  let n = 0;
  for (const s of steps) {
    if (s.kind === "keys") n += s.combo.length;
    else if (s.kind === "waitMs") n += 1;
    else for (const c of s.text) n += charTasks(c);
  }
  return n;
}

/** Warning when a macro is likely to be refused as too long, or null. */
export function macroLengthWarning(steps: readonly MacroStep[]): string | null {
  const n = macroTaskEstimate(steps);
  if (n <= LIMITS.macroMaxTasks) return null;
  return `This macro is too long: it expands to about ${n} key presses and waits, and the limit is ${LIMITS.macroMaxTasks}. Accented letters and capitals count double or more. Shorten the text or split it across buttons, or saving will fail.`;
}

export function macroError(steps: readonly MacroStep[]): string | null {
  if (steps.length < LIMITS.macroMinSteps) return "Add at least one step.";
  if (steps.length > LIMITS.macroMaxSteps)
    return `A macro can have at most ${LIMITS.macroMaxSteps} steps.`;
  for (const [i, s] of steps.entries()) {
    const e = stepError(s);
    if (e) return `Step ${i + 1}: ${e}`;
  }
  return null;
}

function gestureActionError(a: GestureAction): string | null {
  return a.kind === "keys" ? comboError(a.combo) : null;
}

export function gestureError(g: Gesture): string | null {
  if (
    !Number.isInteger(g.threshold) ||
    g.threshold < LIMITS.thresholdMin ||
    g.threshold > LIMITS.thresholdMax
  )
    return `The threshold must be ${LIMITS.thresholdMin}–${LIMITS.thresholdMax}.`;
  for (const slot of [...DIRECTIONS, "click"] as const) {
    const e = gestureActionError(g[slot]);
    if (e) return `${slot === "click" ? "Click" : DIRECTION_LABELS[slot]}: ${e}`;
  }
  return null;
}

/** Why a gesture cannot be assigned to this input right now, or null. */
/** Shown where a DPI-button input (`requiresDriverMode`) is set up. */
export const DPI_TIMING_NOTE =
  "This mouse reports its DPI button only when a short press is released, or about a second " +
  "into a hold, so nothing can start the instant you press it. For a gesture that starts at " +
  "once, use a side button or the wheel click.";
export const DRIVER_MODE_NOTE =
  "While a profile uses the DPI button, the mouse is switched to driver mode and stops cycling " +
  "DPI by itself. If DPI click is left unassigned, TuxRazer cycles your DPI stages on a short " +
  "press while it is running. Stop remapping returns the mouse to normal.";

/** Whether the profile binds an input that needs driver mode. */
export function usesDriverMode(
  bindings: readonly { input: string }[],
  inputs: readonly RemapInput[],
): boolean {
  return bindings.some((b) => inputs.find((i) => i.code === b.input)?.requiresDriverMode);
}

export function gestureUnavailableReason(
  input: RemapInput,
  status: RemapStatus | null,
): string | null {
  if (!input.gestureCapable && input.requiresDriverMode)
    return "A DPI click is only reported once the press is released, so it cannot be a gesture button. Use DPI hold.";
  if (!input.gestureCapable)
    return input.kind === "key"
      ? "Gestures need a mouse button: keyboard keys cannot be gesture buttons."
      : "The left and right buttons cannot be gesture buttons.";
  if (!status?.installed || !status.daemonRunning)
    return "Gestures need input-remapper running; see the status above.";
  if (!status.gesturesSupported)
    return "Your input-remapper build has no gesture support, so gestures cannot be used.";
  return null;
}

export function actionError(action: RemapAction): string | null {
  switch (action.kind) {
    case "keys":
      return comboError(action.combo);
    case "macro":
      return macroError(action.steps);
    case "disable":
      return null;
    case "gesture":
      return gestureError(action.gesture);
  }
}

/** True when disabling `input` would leave neither left nor right click working. */
export function wouldDisableBothClicks(bindings: readonly Binding[], input: string): boolean {
  if (input !== LEFT && input !== RIGHT) return false;
  const other = input === LEFT ? RIGHT : LEFT;
  return bindings.some((b) => b.input === other && b.action.kind === "disable");
}

export interface ProfileIssue {
  input: string | null;
  message: string;
}

/** Every reason the backend would reject the profile, for the UI to show first. */
export function profileIssues(
  profile: RemapProfile,
  inputs: readonly RemapInput[],
  status: RemapStatus | null,
): ProfileIssue[] {
  const issues: ProfileIssue[] = [];
  if (!profile.name.trim()) issues.push({ input: null, message: "The profile needs a name." });
  const seen = new Set<string>();
  for (const b of profile.bindings) {
    const input = inputs.find((i) => i.code === b.input);
    const label = input?.label ?? b.input;
    if (seen.has(b.input))
      issues.push({ input: b.input, message: `${label} has more than one binding.` });
    seen.add(b.input);
    if (!input) {
      issues.push({ input: b.input, message: `${b.input} is not an input of this device.` });
      continue;
    }
    const err = actionError(b.action);
    if (err) issues.push({ input: b.input, message: `${label}: ${err}` });
    if (b.action.kind === "gesture") {
      const why = gestureUnavailableReason(input, status);
      // A stopped daemon does not make the saved profile invalid.
      if (why && (!input.gestureCapable || status?.gesturesSupported === false))
        issues.push({ input: b.input, message: `${label}: ${why}` });
    }
  }
  const disabled = (code: string) =>
    profile.bindings.some((b) => b.input === code && b.action.kind === "disable");
  if (disabled(LEFT) && disabled(RIGHT))
    issues.push({
      input: null,
      message: "The left and right buttons cannot both be disabled.",
    });
  return issues;
}

// ------------------------------------------------------------------ editing

/** Replaces (or with `null`, removes) the binding of `input`; keeps one per input. */
export function setBinding(
  bindings: readonly Binding[],
  input: string,
  action: RemapAction | null,
): Binding[] {
  if (!action) return bindings.filter((b) => b.input !== input);
  const next = { input, action };
  const index = bindings.findIndex((b) => b.input === input);
  if (index < 0) return [...bindings, next];
  return bindings.flatMap((b, i) => (b.input !== input ? [b] : i === index ? [next] : []));
}

export function newProfileId(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === "function") return `remap-${c.randomUUID()}`;
  return `remap-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}

export function newRemapProfile(
  deviceId: string,
  name: string,
  bindings: Binding[] = [],
  now: Date = new Date(),
): RemapProfile {
  const stamp = now.toISOString();
  return {
    schemaVersion: REMAP_SCHEMA_VERSION,
    id: newProfileId(),
    name: name.trim(),
    deviceId,
    bindings,
    createdAt: stamp,
    updatedAt: stamp,
  };
}

/** True when two profiles differ in what the user edits (name, bindings). */
export function profileChanged(a: RemapProfile, b: RemapProfile): boolean {
  return a.name !== b.name || JSON.stringify(a.bindings) !== JSON.stringify(b.bindings);
}

// ---------------------------------------------------------------- summaries

function gestureActionSummary(a: GestureAction): string {
  switch (a.kind) {
    case "original":
      return "original click";
    case "nothing":
      return "nothing";
    case "keys":
      return comboLabel(a.combo);
  }
}

export function actionSummary(action: RemapAction): string {
  switch (action.kind) {
    case "keys":
      return comboLabel(action.combo);
    case "macro":
      return `Macro (${action.steps.length} step${action.steps.length === 1 ? "" : "s"})`;
    case "disable":
      return "Disabled";
    case "gesture":
      return `Gesture: ${DIRECTIONS.map((d) => `${d} ${gestureActionSummary(action.gesture[d])}`).join(", ")}`;
  }
}

export function inputLabel(code: string, inputs: readonly RemapInput[]): string {
  return inputs.find((i) => i.code === code)?.label ?? keyLabel(code);
}

/** Human text for input-remapper's injection state. */
export function injectionLabel(state: string | null): {
  text: string;
  tone: "ok" | "pending" | "fail" | "idle";
} {
  switch (state) {
    case "RUNNING":
    case "STARTING":
      return { text: state === "RUNNING" ? "Active" : "Starting…", tone: "ok" };
    case "NO_GRAB":
      return { text: "Could not grab the device", tone: "fail" };
    case "FAILED":
    case "UPGRADE_EVDEV":
      return { text: "Failed", tone: "fail" };
    case "STOPPED":
    case "UNKNOWN":
    case null:
      return { text: "Not active", tone: "idle" };
    default:
      return { text: state, tone: "pending" };
  }
}

// ----------------------------------------------------------------- Hyprland

/**
 * Hyprland config syntax: `lua` is `hyprland.lua` with `hl.bind(...)`
 *, `conf` the classic `hyprland.conf` with `bind = ...`.
 */
export type HyprFormat = "lua" | "conf";

export const HYPR_FORMATS: readonly { value: HyprFormat; label: string; file: string }[] = [
  {
    value: "lua",
    label: "Lua (hyprland.lua)",
    file: "~/.config/hypr/hyprland.lua",
  },
  { value: "conf", label: "Classic (hyprland.conf)", file: "~/.config/hypr/hyprland.conf" },
];

/** What a suggested bind does; rendered per format by `hyprlandDispatcher`. */
export type HyprAction =
  "workspaceNext" | "workspacePrev" | "overview" | "exec" | "toggleSpecial" | "toggleFloating";

/** Actions offered as presets in the helper, in order. */
export const HYPR_PRESETS: readonly { value: HyprAction; label: string }[] = [
  { value: "workspaceNext", label: "Next workspace" },
  { value: "workspacePrev", label: "Previous workspace" },
  { value: "overview", label: "Toggle overview (your command)" },
  { value: "exec", label: "Run a command" },
];

/**
 * The dispatcher part of a bind. Lua syntax per the Hyprland wiki's
 * Dispatchers and Selectors pages: `hl.dsp.focus({ workspace })` with an
 * `e+1`/`e-1` workspace query, `hl.dsp.exec_cmd(cmd)` and
 * `hl.dsp.window.float({ action })`. Overview has no built-in dispatcher, so
 * it is a command placeholder for the user's overview tool.
 */
export function hyprlandDispatcher(format: HyprFormat, action: HyprAction): string {
  if (format === "conf") {
    switch (action) {
      case "workspaceNext":
        return "workspace, e+1";
      case "workspacePrev":
        return "workspace, e-1";
      case "overview":
        return "exec, your-overview-command";
      case "exec":
        return "exec, your-command";
      case "toggleSpecial":
        return "togglespecialworkspace";
      case "toggleFloating":
        return "togglefloating";
    }
  }
  switch (action) {
    case "workspaceNext":
      return 'hl.dsp.focus({ workspace = "e+1" })';
    case "workspacePrev":
      return 'hl.dsp.focus({ workspace = "e-1" })';
    // hl.dsp.workspace.toggle_special() takes a workspace name, so a swipe up
    // gets the overview placeholder instead.
    case "overview":
    case "toggleSpecial":
      return 'hl.dsp.exec_cmd("your-overview-command")';
    case "exec":
      return 'hl.dsp.exec_cmd("your-command")';
    case "toggleFloating":
      return 'hl.dsp.window.float({ action = "toggle" })';
  }
}

/** One bind line: `bind = MODS, key, …` or `hl.bind("MODS + key", …)`. */
export function hyprlandLine(
  format: HyprFormat,
  keys: { mods: string; key: string },
  action: HyprAction,
): string {
  const dispatcher = hyprlandDispatcher(format, action);
  if (format === "conf") return `bind = ${keys.mods}, ${keys.key}, ${dispatcher}`;
  const parts = [...keys.mods.split(" ").filter(Boolean), keys.key];
  return `hl.bind("${parts.join(" + ")}", ${dispatcher})`;
}

export interface HyprSuggestion {
  /** Stable key: input + slot + combo, so edits reset when the combo changes. */
  key: string;
  /** e.g. "Side button (back) · swipe right". */
  source: string;
  /** Modifiers and key of the bind, to re-render the line with a preset. */
  keys: { mods: string; key: string };
  line: string;
}

const DIRECTION_ACTIONS: Record<Direction, HyprAction> = {
  right: "workspaceNext",
  left: "workspacePrev",
  up: "toggleSpecial",
  down: "toggleFloating",
};

interface HyprCandidate {
  key: string;
  source: string;
  combo: readonly string[];
  action: HyprAction;
}

/** Whether a combo is worth binding in Hyprland (it has a modifier or is a spare key). */
function bindable(combo: readonly string[]): boolean {
  return combo.length > 1 || combo.some((c) => /^KEY_F(1[3-9]|2[0-4])$/.test(c));
}

/** Every combo a binding emits that could become a Hyprland bind. */
function hyprCandidates(
  bindings: readonly Binding[],
  inputs: readonly RemapInput[],
): HyprCandidate[] {
  const out: HyprCandidate[] = [];
  for (const b of bindings) {
    const label = inputLabel(b.input, inputs);
    if (b.action.kind === "keys" && bindable(b.action.combo)) {
      out.push({ key: b.input, source: label, combo: b.action.combo, action: "exec" });
    } else if (b.action.kind === "gesture") {
      const g = b.action.gesture;
      for (const d of DIRECTIONS) {
        const a = g[d];
        if (a.kind !== "keys") continue;
        out.push({
          key: `${b.input}:${d}`,
          source: `${label} · ${DIRECTION_LABELS[d].toLowerCase()}`,
          combo: a.combo,
          action: DIRECTION_ACTIONS[d],
        });
      }
      if (g.click.kind === "keys" && bindable(g.click.combo)) {
        out.push({
          key: `${b.input}:click`,
          source: `${label} · click`,
          combo: g.click.combo,
          action: "exec",
        });
      }
    }
  }
  return out;
}

/**
 * Bind templates for every combo a binding emits: gesture directions and key
 * bindings. The dispatcher is a starting point the user edits. Classic
 * `hyprland.conf` syntax unless `format` says otherwise.
 */
export function hyprlandSuggestions(
  bindings: readonly Binding[],
  inputs: readonly RemapInput[],
  format: HyprFormat = "conf",
): HyprSuggestion[] {
  const out: HyprSuggestion[] = [];
  for (const c of hyprCandidates(bindings, inputs)) {
    const k = hyprlandKeys(c.combo);
    if (!k) continue;
    out.push({
      key: `${c.key}:${c.combo.join("+")}`,
      source: c.source,
      keys: k,
      line: hyprlandLine(format, k, c.action),
    });
  }
  return out;
}

export interface HyprWarning {
  key: string;
  /** e.g. "Side button (back) · swipe up". */
  source: string;
  message: string;
}

/** Combos that send keys but cannot be suggested as a bind, with the reason. */
export function hyprlandWarnings(
  bindings: readonly Binding[],
  inputs: readonly RemapInput[],
): HyprWarning[] {
  const out: HyprWarning[] = [];
  for (const c of hyprCandidates(bindings, inputs)) {
    const message = hyprlandBindProblem(c.combo);
    if (message) out.push({ key: `${c.key}:${c.combo.join("+")}`, source: c.source, message });
  }
  return out;
}
