// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { Binding } from "../bindings/Binding";
import type { RemapInput } from "../bindings/RemapInput";
import type { RemapStatus } from "../bindings/RemapStatus";
import {
  LIMITS,
  actionError,
  defaultGesture,
  gestureUnavailableReason,
  HYPR_PRESETS,
  hyprlandLine,
  hyprlandSuggestions,
  injectionLabel,
  macroError,
  macroLengthWarning,
  macroTaskEstimate,
  newRemapProfile,
  profileIssues,
  setBinding,
  wouldDisableBothClicks,
} from "./remap";

const inputs: RemapInput[] = [
  {
    code: "BTN_LEFT",
    kind: "mouseButton",
    label: "Left button",
    gestureCapable: false,
    requiresDriverMode: false,
  },
  {
    code: "BTN_RIGHT",
    kind: "mouseButton",
    label: "Right button",
    gestureCapable: false,
    requiresDriverMode: false,
  },
  {
    code: "BTN_SIDE",
    kind: "mouseButton",
    label: "Side button",
    gestureCapable: true,
    requiresDriverMode: false,
  },
  {
    code: "BTN_EXTRA",
    kind: "mouseButton",
    label: "Forward button",
    gestureCapable: true,
    requiresDriverMode: false,
  },
];
const ready: RemapStatus = {
  installed: true,
  daemonRunning: true,
  version: "2.2.1",
  gesturesSupported: true,
  detail: null,
};

describe("validation limits", () => {
  it("accepts 1–6 keys per combo", () => {
    expect(actionError({ kind: "keys", combo: [] })).toMatch(/at least one/);
    expect(actionError({ kind: "keys", combo: ["KEY_A"] })).toBeNull();
    const six = ["KEY_LEFTCTRL", "KEY_LEFTSHIFT", "KEY_LEFTALT", "KEY_LEFTMETA", "KEY_A", "KEY_B"];
    expect(actionError({ kind: "keys", combo: six })).toBeNull();
    expect(actionError({ kind: "keys", combo: [...six, "KEY_C"] })).toMatch(/at most 6/);
    expect(actionError({ kind: "keys", combo: ["KEY_A", "KEY_A"] })).toMatch(/twice/);
  });

  it("estimates compiled macro tasks like the backend's 900 limit", () => {
    expect(macroTaskEstimate([{ kind: "text", text: "hola mundo 1" }])).toBe(12);
    expect(macroTaskEstimate([{ kind: "text", text: "Añ" }])).toBe(3);
    // Dead key + letter; Shift adds a modify().
    expect(macroTaskEstimate([{ kind: "text", text: "á" }])).toBe(2);
    expect(macroTaskEstimate([{ kind: "text", text: "Á" }])).toBe(3);
    expect(macroTaskEstimate([{ kind: "text", text: "ü" }])).toBe(3);
    expect(macroTaskEstimate([{ kind: "text", text: "´" }])).toBe(2);
    expect(
      macroTaskEstimate([
        { kind: "keys", combo: ["KEY_LEFTCTRL", "KEY_LEFTSHIFT", "KEY_T"] },
        { kind: "waitMs", ms: 10 },
      ]),
    ).toBe(4);
    // QA round 2, bug 1: 500 × á is 1000 tasks, which input-remapper can't parse.
    expect(macroLengthWarning([{ kind: "text", text: "á".repeat(500) }])).toMatch(
      /about 1000 .* limit is 900/,
    );
    expect(macroLengthWarning([{ kind: "text", text: "a".repeat(500) }])).toBeNull();
    const longest = Array.from({ length: 2 }, () => ({
      kind: "text" as const,
      text: "a".repeat(450),
    }));
    expect(macroLengthWarning(longest)).toBeNull();
    expect(macroLengthWarning([...longest, { kind: "waitMs", ms: 1 }])).not.toBeNull();
  });

  it("limits macros to 200 steps, waits to 10 s and text to 500 chars", () => {
    expect(macroError([])).toMatch(/at least one/);
    const wait = { kind: "waitMs" as const, ms: 10 };
    expect(macroError(Array.from({ length: LIMITS.macroMaxSteps }, () => wait))).toBeNull();
    expect(macroError(Array.from({ length: LIMITS.macroMaxSteps + 1 }, () => wait))).toMatch(
      /at most 200/,
    );
    expect(macroError([{ kind: "waitMs", ms: 10_000 }])).toBeNull();
    expect(macroError([{ kind: "waitMs", ms: 10_001 }])).toMatch(/Step 1: Waits/);
    expect(macroError([{ kind: "text", text: "x".repeat(500) }])).toBeNull();
    expect(macroError([{ kind: "text", text: "x".repeat(501) }])).toMatch(/at most 500/);
    expect(macroError([{ kind: "text", text: "" }])).toMatch(/Type the text/);
  });

  it("checks the gesture threshold and slots", () => {
    const g = defaultGesture();
    expect(g.threshold).toBe(50);
    expect(actionError({ kind: "gesture", gesture: g })).toBeNull();
    expect(actionError({ kind: "gesture", gesture: { ...g, threshold: 9 } })).toMatch(/10–1000/);
    expect(actionError({ kind: "gesture", gesture: { ...g, threshold: 1000 } })).toBeNull();
    expect(actionError({ kind: "gesture", gesture: { ...g, threshold: 1001 } })).toMatch(/10–1000/);
    expect(
      actionError({ kind: "gesture", gesture: { ...g, up: { kind: "keys", combo: [] } } }),
    ).toMatch(/Swipe up/);
  });
});

describe("gesture availability", () => {
  it("needs a gesture-capable input and a gesture-capable input-remapper", () => {
    const side = inputs[2];
    const left = inputs[0];
    if (!side || !left) throw new Error("fixture");
    expect(gestureUnavailableReason(side, ready)).toBeNull();
    expect(gestureUnavailableReason(left, ready)).toMatch(/left and right/);
    expect(gestureUnavailableReason(side, { ...ready, gesturesSupported: false })).toMatch(
      /no gesture support/,
    );
    expect(gestureUnavailableReason(side, { ...ready, daemonRunning: false })).toMatch(/running/);
    expect(gestureUnavailableReason(side, null)).toMatch(/running/);
    expect(
      gestureUnavailableReason(
        { ...side, kind: "key", gestureCapable: false, requiresDriverMode: false },
        ready,
      ),
    ).toMatch(/keyboard keys/);
  });
});

describe("bindings", () => {
  it("keeps one binding per input", () => {
    let b: Binding[] = [];
    b = setBinding(b, "BTN_SIDE", { kind: "disable" });
    b = setBinding(b, "BTN_EXTRA", { kind: "keys", combo: ["KEY_A"] });
    b = setBinding(b, "BTN_SIDE", { kind: "keys", combo: ["KEY_B"] });
    expect(b).toEqual([
      { input: "BTN_SIDE", action: { kind: "keys", combo: ["KEY_B"] } },
      { input: "BTN_EXTRA", action: { kind: "keys", combo: ["KEY_A"] } },
    ]);
    expect(setBinding(b, "BTN_SIDE", null).map((x) => x.input)).toEqual(["BTN_EXTRA"]);
  });

  it("never allows disabling both left and right", () => {
    const b = setBinding([], "BTN_RIGHT", { kind: "disable" });
    expect(wouldDisableBothClicks(b, "BTN_LEFT")).toBe(true);
    expect(wouldDisableBothClicks(b, "BTN_SIDE")).toBe(false);
    expect(wouldDisableBothClicks([], "BTN_LEFT")).toBe(false);
    const p = newRemapProfile("dev", "P", setBinding(b, "BTN_LEFT", { kind: "disable" }));
    expect(profileIssues(p, inputs, ready).map((i) => i.message)).toContain(
      "The left and right buttons cannot both be disabled.",
    );
  });

  it("reports unknown inputs, duplicates and gestures on left/right", () => {
    const p = newRemapProfile("dev", "  ", [
      { input: "BTN_SIDE", action: { kind: "disable" } },
      { input: "BTN_SIDE", action: { kind: "disable" } },
      { input: "BTN_TASK", action: { kind: "disable" } },
      { input: "BTN_LEFT", action: { kind: "gesture", gesture: defaultGesture() } },
    ]);
    const msgs = profileIssues(p, inputs, ready).map((i) => i.message);
    expect(msgs).toEqual([
      "The profile needs a name.",
      "Side button has more than one binding.",
      "BTN_TASK is not an input of this device.",
      "Left button: The left and right buttons cannot be gesture buttons.",
    ]);
  });

  it("flags gestures when input-remapper lacks support, not when it is just stopped", () => {
    const p = newRemapProfile("dev", "P", [
      { input: "BTN_SIDE", action: { kind: "gesture", gesture: defaultGesture() } },
    ]);
    expect(profileIssues(p, inputs, { ...ready, daemonRunning: false })).toEqual([]);
    expect(profileIssues(p, inputs, { ...ready, gesturesSupported: false })).toHaveLength(1);
  });
});

describe("Hyprland suggestions", () => {
  it("suggests a bind line per gesture direction with a combo", () => {
    const g = defaultGesture();
    g.up = { kind: "nothing" };
    const lines = hyprlandSuggestions(
      [{ input: "BTN_SIDE", action: { kind: "gesture", gesture: g } }],
      inputs,
    );
    expect(lines.map((l) => l.line)).toEqual([
      "bind = SUPER CTRL, down, togglefloating",
      "bind = SUPER CTRL, left, workspace, e-1",
      "bind = SUPER CTRL, right, workspace, e+1",
    ]);
    expect(lines[2]?.source).toBe("Side button · swipe right");
  });

  it("suggests key bindings that are combos, but not plain keys or mouse buttons", () => {
    const lines = hyprlandSuggestions(
      [
        { input: "BTN_SIDE", action: { kind: "keys", combo: ["KEY_LEFTMETA", "KEY_TAB"] } },
        { input: "BTN_EXTRA", action: { kind: "keys", combo: ["KEY_BACK"] } },
        { input: "BTN_LEFT", action: { kind: "keys", combo: ["KEY_LEFTCTRL", "BTN_LEFT"] } },
        { input: "BTN_RIGHT", action: { kind: "keys", combo: ["KEY_F13"] } },
      ],
      inputs,
    );
    expect(lines.map((l) => l.line)).toEqual([
      "bind = SUPER, Tab, exec, your-command",
      "bind = , F13, exec, your-command",
    ]);
  });

  it("renders Lua binds for hyprland.lua", () => {
    const g = defaultGesture();
    const lines = hyprlandSuggestions(
      [
        { input: "BTN_SIDE", action: { kind: "gesture", gesture: g } },
        { input: "BTN_EXTRA", action: { kind: "keys", combo: ["KEY_F13"] } },
      ],
      inputs,
      "lua",
    ).map((l) => l.line);
    expect(lines).toEqual([
      'hl.bind("SUPER + CTRL + up", hl.dsp.exec_cmd("your-overview-command"))',
      'hl.bind("SUPER + CTRL + down", hl.dsp.window.float({ action = "toggle" }))',
      'hl.bind("SUPER + CTRL + left", hl.dsp.focus({ workspace = "e-1" }))',
      'hl.bind("SUPER + CTRL + right", hl.dsp.focus({ workspace = "e+1" }))',
      'hl.bind("F13", hl.dsp.exec_cmd("your-command"))',
    ]);
  });

  it("renders every preset in both formats", () => {
    const keys = { mods: "SUPER CTRL", key: "code:47" };
    expect(HYPR_PRESETS.map((p) => hyprlandLine("lua", keys, p.value))).toEqual([
      'hl.bind("SUPER + CTRL + code:47", hl.dsp.focus({ workspace = "e+1" }))',
      'hl.bind("SUPER + CTRL + code:47", hl.dsp.focus({ workspace = "e-1" }))',
      'hl.bind("SUPER + CTRL + code:47", hl.dsp.exec_cmd("your-overview-command"))',
      'hl.bind("SUPER + CTRL + code:47", hl.dsp.exec_cmd("your-command"))',
    ]);
    expect(HYPR_PRESETS.map((p) => hyprlandLine("conf", keys, p.value))).toEqual([
      "bind = SUPER CTRL, code:47, workspace, e+1",
      "bind = SUPER CTRL, code:47, workspace, e-1",
      "bind = SUPER CTRL, code:47, exec, your-overview-command",
      "bind = SUPER CTRL, code:47, exec, your-command",
    ]);
  });

  it("keys change when the combo changes, so stale edits are dropped", () => {
    const a = hyprlandSuggestions(
      [{ input: "BTN_SIDE", action: { kind: "keys", combo: ["KEY_LEFTMETA", "KEY_A"] } }],
      inputs,
    );
    const b = hyprlandSuggestions(
      [{ input: "BTN_SIDE", action: { kind: "keys", combo: ["KEY_LEFTMETA", "KEY_B"] } }],
      inputs,
    );
    expect(a[0]?.key).not.toBe(b[0]?.key);
  });
});

describe("injection state", () => {
  it("labels input-remapper states", () => {
    expect(injectionLabel("RUNNING")).toEqual({ text: "Active", tone: "ok" });
    expect(injectionLabel(null).tone).toBe("idle");
    expect(injectionLabel("NO_GRAB").tone).toBe("fail");
    expect(injectionLabel("WEIRD")).toEqual({ text: "WEIRD", tone: "pending" });
  });
});
