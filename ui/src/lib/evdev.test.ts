// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import {
  CODE_TO_EVDEV,
  KEY_OPTIONS,
  comboLabel,
  evdevFromCode,
  hyprlandBindProblem,
  hyprlandKeys,
  keyLabel,
  searchKeys,
} from "./evdev";

describe("KeyboardEvent.code → evdev", () => {
  it.each([
    ["KeyA", "KEY_A"],
    ["KeyZ", "KEY_Z"],
    ["Digit0", "KEY_0"],
    ["Digit7", "KEY_7"],
    ["F1", "KEY_F1"],
    ["F24", "KEY_F24"],
    ["Escape", "KEY_ESC"],
    ["Backquote", "KEY_GRAVE"],
    ["BracketLeft", "KEY_LEFTBRACE"],
    ["Quote", "KEY_APOSTROPHE"],
    ["IntlBackslash", "KEY_102ND"],
    ["Period", "KEY_DOT"],
    ["Space", "KEY_SPACE"],
    ["ControlLeft", "KEY_LEFTCTRL"],
    ["ControlRight", "KEY_RIGHTCTRL"],
    ["AltRight", "KEY_RIGHTALT"],
    ["MetaLeft", "KEY_LEFTMETA"],
    ["OSLeft", "KEY_LEFTMETA"],
    ["ContextMenu", "KEY_COMPOSE"],
    ["PrintScreen", "KEY_SYSRQ"],
    ["ArrowRight", "KEY_RIGHT"],
    ["PageDown", "KEY_PAGEDOWN"],
    ["Numpad5", "KEY_KP5"],
    ["NumpadEnter", "KEY_KPENTER"],
    ["NumpadMultiply", "KEY_KPASTERISK"],
    ["AudioVolumeUp", "KEY_VOLUMEUP"],
    ["MediaTrackNext", "KEY_NEXTSONG"],
  ])("%s → %s", (code, evdev) => {
    expect(evdevFromCode(code)).toBe(evdev);
  });

  it("returns null for codes it cannot map (and for prototype keys)", () => {
    expect(evdevFromCode("Fn")).toBeNull();
    expect(evdevFromCode("")).toBeNull();
    expect(evdevFromCode("toString")).toBeNull();
  });

  it("only produces well-formed evdev names", () => {
    for (const v of Object.values(CODE_TO_EVDEV)) expect(v).toMatch(/^KEY_[A-Z0-9]+$/);
  });

  it("covers every key of a full-size US keyboard", () => {
    const required = [
      ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("").map((l) => `Key${l}`),
      ..."0123456789".split("").map((d) => `Digit${d}`),
      ..."0123456789".split("").map((d) => `Numpad${d}`),
      "Minus",
      "Equal",
      "Backspace",
      "Tab",
      "BracketRight",
      "Backslash",
      "CapsLock",
      "Semicolon",
      "Enter",
      "Comma",
      "Slash",
      "ShiftLeft",
      "ShiftRight",
      "AltLeft",
      "MetaRight",
      "ScrollLock",
      "Pause",
      "Insert",
      "Delete",
      "Home",
      "End",
      "PageUp",
      "ArrowUp",
      "ArrowDown",
      "ArrowLeft",
      "NumLock",
      "NumpadDivide",
      "NumpadSubtract",
      "NumpadAdd",
      "NumpadDecimal",
    ];
    for (const c of required) expect(evdevFromCode(c), c).not.toBeNull();
  });
});

describe("labels", () => {
  it("labels keys and buttons for humans", () => {
    expect(keyLabel("KEY_A")).toBe("A");
    expect(keyLabel("KEY_F12")).toBe("F12");
    expect(keyLabel("KEY_LEFTCTRL")).toBe("Left Ctrl");
    expect(keyLabel("KEY_KP3")).toBe("Numpad 3");
    expect(keyLabel("BTN_SIDE")).toBe("Side button (back)");
    expect(keyLabel("KEY_CAPSLOCK")).toBe("Caps Lock");
  });

  it("joins combos with short labels", () => {
    expect(comboLabel(["KEY_LEFTCTRL", "KEY_LEFTSHIFT", "KEY_T"])).toBe("Ctrl + Shift + T");
    expect(comboLabel(["KEY_LEFTMETA", "KEY_RIGHT"])).toBe("Super + →");
    expect(comboLabel(["KEY_MINUS"])).toBe("-");
    expect(comboLabel([])).toBe("(none)");
  });
});

describe("key picker", () => {
  it("offers mouse buttons and keys without duplicates", () => {
    const codes = KEY_OPTIONS.map((o) => o.code);
    expect(new Set(codes).size).toBe(codes.length);
    expect(codes).toContain("BTN_MIDDLE");
    expect(codes).toContain("KEY_F20");
    expect(codes).toContain("KEY_BRIGHTNESSUP");
    expect(KEY_OPTIONS[0]?.group).toBe("Mouse buttons");
  });

  it("searches by label and by evdev name", () => {
    expect(searchKeys("caps").map((o) => o.code)).toEqual(["KEY_CAPSLOCK"]);
    expect(searchKeys("key_kpenter").map((o) => o.code)).toEqual(["KEY_KPENTER"]);
    expect(searchKeys("middle").map((o) => o.code)).toContain("BTN_MIDDLE");
    expect(searchKeys("  ")).toHaveLength(KEY_OPTIONS.length);
  });
});

describe("Hyprland key names", () => {
  it("splits modifiers and key", () => {
    expect(hyprlandKeys(["KEY_LEFTCTRL", "KEY_LEFTMETA", "KEY_RIGHT"])).toEqual({
      mods: "SUPER CTRL",
      key: "right",
    });
    expect(hyprlandKeys(["KEY_RIGHTSHIFT", "KEY_LEFTALT", "KEY_F5"])).toEqual({
      mods: "ALT SHIFT",
      key: "F5",
    });
    expect(hyprlandKeys(["KEY_F13"])).toEqual({ mods: "", key: "F13" });
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_ENTER"])?.key).toBe("Return");
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_KP1"])?.key).toBe("KP_1");
  });

  it("binds layout-dependent keys by XKB keycode (evdev + 8)", () => {
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_SEMICOLON"])).toEqual({
      mods: "SUPER",
      key: "code:47",
    });
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_MINUS"])?.key).toBe("code:20");
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_SLASH"])?.key).toBe("code:61");
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_APOSTROPHE"])?.key).toBe("code:48");
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_102ND"])?.key).toBe("code:94");
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_CAPSLOCK"])?.key).toBe("code:66");
    // Letters, digits and named keys keep their keysym.
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_1"])?.key).toBe("1");
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_TAB"])?.key).toBe("Tab");
  });

  it("never treats Right Alt (AltGr on es) as ALT", () => {
    expect(hyprlandKeys(["KEY_RIGHTALT", "KEY_F1"])).toBeNull();
    expect(hyprlandBindProblem(["KEY_RIGHTALT", "KEY_F1"])).toMatch(/AltGr/);
    expect(hyprlandKeys(["KEY_LEFTALT", "KEY_F1"])).toEqual({ mods: "ALT", key: "F1" });
    expect(hyprlandBindProblem(["KEY_LEFTALT", "KEY_F1"])).toBeNull();
  });

  it("refuses combos Hyprland cannot bind as a key", () => {
    expect(hyprlandKeys([])).toBeNull();
    expect(hyprlandKeys(["KEY_LEFTCTRL"])).toBeNull();
    expect(hyprlandKeys(["KEY_A", "KEY_B"])).toBeNull();
    expect(hyprlandKeys(["KEY_LEFTCTRL", "BTN_LEFT"])).toBeNull();
  });
});
