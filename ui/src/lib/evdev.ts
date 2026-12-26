// SPDX-License-Identifier: GPL-3.0-or-later
// Browser `KeyboardEvent.code` → Linux evdev key names, plus labels for the
// key picker and Hyprland key names for `bind =` suggestions.
//
// `KeyboardEvent.code` names the *physical* key (US-QWERTY positions), which
// is exactly what evdev codes are, so the mapping is layout-independent.

const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("");
const digits = "0123456789".split("");
const fkeys = Array.from({ length: 24 }, (_, i) => `F${i + 1}`);

/** `KeyboardEvent.code` → evdev name. Codes missing here cannot be captured. */
export const CODE_TO_EVDEV: Readonly<Record<string, string>> = {
  ...Object.fromEntries(letters.map((l) => [`Key${l}`, `KEY_${l}`])),
  ...Object.fromEntries(digits.map((d) => [`Digit${d}`, `KEY_${d}`])),
  ...Object.fromEntries(fkeys.map((f) => [f, `KEY_${f}`])),
  ...Object.fromEntries(digits.map((d) => [`Numpad${d}`, `KEY_KP${d}`])),
  Escape: "KEY_ESC",
  Backquote: "KEY_GRAVE",
  Minus: "KEY_MINUS",
  Equal: "KEY_EQUAL",
  Backspace: "KEY_BACKSPACE",
  Tab: "KEY_TAB",
  BracketLeft: "KEY_LEFTBRACE",
  BracketRight: "KEY_RIGHTBRACE",
  Backslash: "KEY_BACKSLASH",
  CapsLock: "KEY_CAPSLOCK",
  Semicolon: "KEY_SEMICOLON",
  Quote: "KEY_APOSTROPHE",
  Enter: "KEY_ENTER",
  IntlBackslash: "KEY_102ND",
  Comma: "KEY_COMMA",
  Period: "KEY_DOT",
  Slash: "KEY_SLASH",
  Space: "KEY_SPACE",
  ShiftLeft: "KEY_LEFTSHIFT",
  ShiftRight: "KEY_RIGHTSHIFT",
  ControlLeft: "KEY_LEFTCTRL",
  ControlRight: "KEY_RIGHTCTRL",
  AltLeft: "KEY_LEFTALT",
  AltRight: "KEY_RIGHTALT",
  MetaLeft: "KEY_LEFTMETA",
  MetaRight: "KEY_RIGHTMETA",
  // Older Firefox/Chromium names for the Super keys.
  OSLeft: "KEY_LEFTMETA",
  OSRight: "KEY_RIGHTMETA",
  ContextMenu: "KEY_COMPOSE",
  PrintScreen: "KEY_SYSRQ",
  ScrollLock: "KEY_SCROLLLOCK",
  Pause: "KEY_PAUSE",
  Insert: "KEY_INSERT",
  Delete: "KEY_DELETE",
  Home: "KEY_HOME",
  End: "KEY_END",
  PageUp: "KEY_PAGEUP",
  PageDown: "KEY_PAGEDOWN",
  ArrowUp: "KEY_UP",
  ArrowDown: "KEY_DOWN",
  ArrowLeft: "KEY_LEFT",
  ArrowRight: "KEY_RIGHT",
  NumLock: "KEY_NUMLOCK",
  NumpadDivide: "KEY_KPSLASH",
  NumpadMultiply: "KEY_KPASTERISK",
  NumpadSubtract: "KEY_KPMINUS",
  NumpadAdd: "KEY_KPPLUS",
  NumpadEnter: "KEY_KPENTER",
  NumpadDecimal: "KEY_KPDOT",
  NumpadEqual: "KEY_KPEQUAL",
  NumpadComma: "KEY_KPCOMMA",
  IntlRo: "KEY_RO",
  IntlYen: "KEY_YEN",
  KanaMode: "KEY_KATAKANAHIRAGANA",
  Convert: "KEY_HENKAN",
  NonConvert: "KEY_MUHENKAN",
  Lang1: "KEY_HANGEUL",
  Lang2: "KEY_HANJA",
  AudioVolumeMute: "KEY_MUTE",
  AudioVolumeDown: "KEY_VOLUMEDOWN",
  AudioVolumeUp: "KEY_VOLUMEUP",
  MediaPlayPause: "KEY_PLAYPAUSE",
  MediaStop: "KEY_STOPCD",
  MediaTrackNext: "KEY_NEXTSONG",
  MediaTrackPrevious: "KEY_PREVIOUSSONG",
  BrowserBack: "KEY_BACK",
  BrowserForward: "KEY_FORWARD",
  BrowserRefresh: "KEY_REFRESH",
  BrowserHome: "KEY_HOMEPAGE",
  BrowserSearch: "KEY_SEARCH",
  LaunchMail: "KEY_MAIL",
  LaunchApp2: "KEY_CALC",
  Power: "KEY_POWER",
  Sleep: "KEY_SLEEP",
  Help: "KEY_HELP",
  Undo: "KEY_UNDO",
  Copy: "KEY_COPY",
  Cut: "KEY_CUT",
  Paste: "KEY_PASTE",
  Find: "KEY_FIND",
  Again: "KEY_AGAIN",
  Props: "KEY_PROPS",
  Open: "KEY_OPEN",
};

/** Maps a `KeyboardEvent.code` to its evdev name, or null if unknown. */
export function evdevFromCode(code: string): string | null {
  return Object.hasOwn(CODE_TO_EVDEV, code) ? (CODE_TO_EVDEV[code] ?? null) : null;
}

export const MOUSE_BUTTONS = [
  "BTN_LEFT",
  "BTN_RIGHT",
  "BTN_MIDDLE",
  "BTN_SIDE",
  "BTN_EXTRA",
  "BTN_FORWARD",
  "BTN_BACK",
  "BTN_TASK",
] as const;

const MODIFIER_ORDER = [
  "KEY_LEFTCTRL",
  "KEY_RIGHTCTRL",
  "KEY_LEFTSHIFT",
  "KEY_RIGHTSHIFT",
  "KEY_LEFTALT",
  "KEY_RIGHTALT",
  "KEY_LEFTMETA",
  "KEY_RIGHTMETA",
] as const;

export function isModifier(code: string): boolean {
  return (MODIFIER_ORDER as readonly string[]).includes(code);
}

export function isMouseButton(code: string): boolean {
  return code.startsWith("BTN_");
}

/** Keys that are not captured by the browser or not on most keyboards. */
const EXTRA_KEYS = [
  "KEY_PRINT",
  "KEY_BRIGHTNESSDOWN",
  "KEY_BRIGHTNESSUP",
  "KEY_MICMUTE",
  "KEY_PREVIOUSSONG",
  "KEY_NEXTSONG",
  "KEY_PLAYPAUSE",
  "KEY_STOPCD",
  "KEY_VOLUMEUP",
  "KEY_VOLUMEDOWN",
  "KEY_MUTE",
  "KEY_ZOOMIN",
  "KEY_ZOOMOUT",
  "KEY_SCREENLOCK",
  "KEY_FILE",
  "KEY_WWW",
  "KEY_CONFIG",
];

const LABELS: Readonly<Record<string, string>> = {
  BTN_LEFT: "Left click",
  BTN_RIGHT: "Right click",
  BTN_MIDDLE: "Middle click",
  BTN_SIDE: "Side button (back)",
  BTN_EXTRA: "Side button (forward)",
  BTN_FORWARD: "Forward button",
  BTN_BACK: "Back button",
  BTN_TASK: "Task button",
  KEY_LEFTCTRL: "Left Ctrl",
  KEY_RIGHTCTRL: "Right Ctrl",
  KEY_LEFTSHIFT: "Left Shift",
  KEY_RIGHTSHIFT: "Right Shift",
  KEY_LEFTALT: "Left Alt",
  KEY_RIGHTALT: "Right Alt (AltGr)",
  KEY_LEFTMETA: "Left Super",
  KEY_RIGHTMETA: "Right Super",
  KEY_ESC: "Esc",
  KEY_GRAVE: "` (grave)",
  KEY_MINUS: "- (minus)",
  KEY_EQUAL: "= (equal)",
  KEY_BACKSPACE: "Backspace",
  KEY_TAB: "Tab",
  KEY_LEFTBRACE: "[ (left bracket)",
  KEY_RIGHTBRACE: "] (right bracket)",
  KEY_BACKSLASH: "\\ (backslash)",
  KEY_CAPSLOCK: "Caps Lock",
  KEY_SEMICOLON: "; (semicolon)",
  KEY_APOSTROPHE: "' (apostrophe)",
  KEY_ENTER: "Enter",
  KEY_102ND: "< > (ISO extra key)",
  KEY_COMMA: ", (comma)",
  KEY_DOT: ". (period)",
  KEY_SLASH: "/ (slash)",
  KEY_SPACE: "Space",
  KEY_COMPOSE: "Menu",
  KEY_SYSRQ: "Print Screen",
  KEY_PRINT: "Print",
  KEY_SCROLLLOCK: "Scroll Lock",
  KEY_PAUSE: "Pause",
  KEY_INSERT: "Insert",
  KEY_DELETE: "Delete",
  KEY_HOME: "Home",
  KEY_END: "End",
  KEY_PAGEUP: "Page Up",
  KEY_PAGEDOWN: "Page Down",
  KEY_UP: "Up arrow",
  KEY_DOWN: "Down arrow",
  KEY_LEFT: "Left arrow",
  KEY_RIGHT: "Right arrow",
  KEY_NUMLOCK: "Num Lock",
  KEY_KPSLASH: "Numpad /",
  KEY_KPASTERISK: "Numpad *",
  KEY_KPMINUS: "Numpad -",
  KEY_KPPLUS: "Numpad +",
  KEY_KPENTER: "Numpad Enter",
  KEY_KPDOT: "Numpad .",
  KEY_KPEQUAL: "Numpad =",
  KEY_KPCOMMA: "Numpad ,",
  KEY_MUTE: "Mute",
  KEY_VOLUMEDOWN: "Volume down",
  KEY_VOLUMEUP: "Volume up",
  KEY_MICMUTE: "Mic mute",
  KEY_PLAYPAUSE: "Play/Pause",
  KEY_STOPCD: "Stop media",
  KEY_NEXTSONG: "Next track",
  KEY_PREVIOUSSONG: "Previous track",
  KEY_BACK: "Browser back",
  KEY_FORWARD: "Browser forward",
  KEY_REFRESH: "Refresh",
  KEY_HOMEPAGE: "Browser home",
  KEY_SEARCH: "Search",
  KEY_MAIL: "Mail",
  KEY_CALC: "Calculator",
  KEY_BRIGHTNESSDOWN: "Brightness down",
  KEY_BRIGHTNESSUP: "Brightness up",
  KEY_SCREENLOCK: "Screen lock",
  KEY_ZOOMIN: "Zoom in",
  KEY_ZOOMOUT: "Zoom out",
  KEY_WWW: "Web browser",
  KEY_FILE: "File manager",
  KEY_CONFIG: "Settings",
};

/** Short human label for an evdev name, e.g. `KEY_LEFTCTRL` → "Left Ctrl". */
export function keyLabel(code: string): string {
  const known = LABELS[code];
  if (known) return known;
  const kp = /^KEY_KP(\d)$/.exec(code);
  if (kp) return `Numpad ${kp[1] ?? ""}`;
  if (code.startsWith("KEY_")) {
    const rest = code.slice(4);
    return rest.length <= 3 ? rest : rest.charAt(0) + rest.slice(1).toLowerCase();
  }
  if (code.startsWith("BTN_")) return `Button ${code.slice(4).toLowerCase()}`;
  return code;
}

/** Compact label for a key inside a combo, e.g. "Ctrl", "Super", "A". */
export function shortKeyLabel(code: string): string {
  switch (code) {
    case "KEY_LEFTCTRL":
    case "KEY_RIGHTCTRL":
      return "Ctrl";
    case "KEY_LEFTSHIFT":
    case "KEY_RIGHTSHIFT":
      return "Shift";
    case "KEY_LEFTALT":
      return "Alt";
    case "KEY_RIGHTALT":
      return "AltGr";
    case "KEY_LEFTMETA":
    case "KEY_RIGHTMETA":
      return "Super";
    case "KEY_UP":
      return "↑";
    case "KEY_DOWN":
      return "↓";
    case "KEY_LEFT":
      return "←";
    case "KEY_RIGHT":
      return "→";
    default: {
      const label = keyLabel(code);
      // "- (minus)" → "-"
      const m = /^(\S+) \(.+\)$/.exec(label);
      return m?.[1] ?? label;
    }
  }
}

/** "Ctrl + Shift + T" */
export function comboLabel(combo: readonly string[]): string {
  return combo.length === 0 ? "(none)" : combo.map(shortKeyLabel).join(" + ");
}

export interface KeyOption {
  code: string;
  label: string;
  group: string;
}

function group(code: string): string {
  if (isMouseButton(code)) return "Mouse buttons";
  if (isModifier(code)) return "Modifiers";
  if (/^KEY_[A-Z]$/.test(code)) return "Letters";
  if (/^KEY_\d$/.test(code)) return "Digits";
  if (/^KEY_F\d+$/.test(code)) return "Function keys";
  if (code.startsWith("KEY_KP") || code === "KEY_NUMLOCK") return "Numpad";
  if (["KEY_UP", "KEY_DOWN", "KEY_LEFT", "KEY_RIGHT"].includes(code)) return "Navigation";
  if (
    ["KEY_INSERT", "KEY_DELETE", "KEY_HOME", "KEY_END", "KEY_PAGEUP", "KEY_PAGEDOWN"].includes(code)
  )
    return "Navigation";
  return "Other keys";
}

export const GROUP_ORDER = [
  "Mouse buttons",
  "Modifiers",
  "Letters",
  "Digits",
  "Function keys",
  "Navigation",
  "Numpad",
  "Other keys",
] as const;

/** Every key/button the picker offers, de-duplicated and grouped. */
export const KEY_OPTIONS: readonly KeyOption[] = (() => {
  const codes = new Set<string>([
    ...MOUSE_BUTTONS,
    ...MODIFIER_ORDER,
    ...Object.values(CODE_TO_EVDEV),
    ...EXTRA_KEYS,
  ]);
  const opts = [...codes].map((code) => ({ code, label: keyLabel(code), group: group(code) }));
  const rank = (g: string) => (GROUP_ORDER as readonly string[]).indexOf(g);
  return opts.sort((a, b) => rank(a.group) - rank(b.group));
})();

export function isKnownCode(code: string): boolean {
  return KEY_OPTIONS.some((o) => o.code === code) || /^(KEY|BTN)_[A-Z0-9_]+$/.test(code);
}

/** Filters the picker options by label or evdev name (case-insensitive). */
export function searchKeys(query: string, options: readonly KeyOption[] = KEY_OPTIONS) {
  const q = query.trim().toLowerCase();
  if (!q) return [...options];
  return options.filter(
    (o) => o.label.toLowerCase().includes(q) || o.code.toLowerCase().includes(q),
  );
}

// ------------------------------------------------------------------ Hyprland

const HYPR_MODS: Readonly<Record<string, string>> = {
  KEY_LEFTCTRL: "CTRL",
  KEY_RIGHTCTRL: "CTRL",
  KEY_LEFTSHIFT: "SHIFT",
  KEY_RIGHTSHIFT: "SHIFT",
  KEY_LEFTALT: "ALT",
  KEY_LEFTMETA: "SUPER",
  KEY_RIGHTMETA: "SUPER",
};

const HYPR_KEYS: Readonly<Record<string, string>> = {
  KEY_UP: "up",
  KEY_DOWN: "down",
  KEY_LEFT: "left",
  KEY_RIGHT: "right",
  KEY_SPACE: "space",
  KEY_ENTER: "Return",
  KEY_KPENTER: "KP_Enter",
  KEY_ESC: "Escape",
  KEY_TAB: "Tab",
  KEY_BACKSPACE: "BackSpace",
  KEY_DELETE: "Delete",
  KEY_INSERT: "Insert",
  KEY_HOME: "Home",
  KEY_END: "End",
  KEY_PAGEUP: "Prior",
  KEY_PAGEDOWN: "Next",
  KEY_SYSRQ: "Print",
  KEY_PRINT: "Print",
  KEY_MUTE: "XF86AudioMute",
  KEY_VOLUMEUP: "XF86AudioRaiseVolume",
  KEY_VOLUMEDOWN: "XF86AudioLowerVolume",
  KEY_PLAYPAUSE: "XF86AudioPlay",
  KEY_NEXTSONG: "XF86AudioNext",
  KEY_PREVIOUSSONG: "XF86AudioPrev",
  KEY_MICMUTE: "XF86AudioMicMute",
  KEY_BRIGHTNESSUP: "XF86MonBrightnessUp",
  KEY_BRIGHTNESSDOWN: "XF86MonBrightnessDown",
};

/**
 * Kernel evdev codes (linux/input-event-codes.h) of the keys whose keysym
 * depends on the layout or has no obvious XKB name. Hyprland binds these as
 * `code:<evdev + 8>` (the XKB keycode), which works on every layout: on es,
 * KEY_SEMICOLON types ñ, so `bind = SUPER, semicolon, …` would never fire.
 */
const EVDEV_CODES: Readonly<Record<string, number>> = {
  KEY_MINUS: 12,
  KEY_EQUAL: 13,
  KEY_LEFTBRACE: 26,
  KEY_RIGHTBRACE: 27,
  KEY_SEMICOLON: 39,
  KEY_APOSTROPHE: 40,
  KEY_GRAVE: 41,
  KEY_BACKSLASH: 43,
  KEY_COMMA: 51,
  KEY_DOT: 52,
  KEY_SLASH: 53,
  KEY_KPASTERISK: 55,
  KEY_CAPSLOCK: 58,
  KEY_NUMLOCK: 69,
  KEY_SCROLLLOCK: 70,
  KEY_KPMINUS: 74,
  KEY_KPPLUS: 78,
  KEY_KPDOT: 83,
  KEY_102ND: 86,
  KEY_RO: 89,
  KEY_HENKAN: 92,
  KEY_KATAKANAHIRAGANA: 93,
  KEY_MUHENKAN: 94,
  KEY_KPSLASH: 98,
  KEY_POWER: 116,
  KEY_KPEQUAL: 117,
  KEY_PAUSE: 119,
  KEY_KPCOMMA: 121,
  KEY_HANGEUL: 122,
  KEY_HANJA: 123,
  KEY_YEN: 124,
  KEY_COMPOSE: 127,
  KEY_AGAIN: 129,
  KEY_PROPS: 130,
  KEY_UNDO: 131,
  KEY_COPY: 133,
  KEY_OPEN: 134,
  KEY_PASTE: 135,
  KEY_FIND: 136,
  KEY_CUT: 137,
  KEY_HELP: 138,
  KEY_CALC: 140,
  KEY_SLEEP: 142,
  KEY_FILE: 144,
  KEY_WWW: 150,
  KEY_SCREENLOCK: 152,
  KEY_MAIL: 155,
  KEY_BACK: 158,
  KEY_FORWARD: 159,
  KEY_STOPCD: 166,
  KEY_CONFIG: 171,
  KEY_HOMEPAGE: 172,
  KEY_REFRESH: 173,
  KEY_SEARCH: 217,
  KEY_ZOOMIN: 418,
  KEY_ZOOMOUT: 419,
};

/** XKB keycodes are evdev codes shifted by 8. */
const XKB_KEYCODE_OFFSET = 8;

/**
 * Why a combo cannot be suggested as a Hyprland bind even though it has one
 * key, or null. Right Alt is AltGr (ISO_Level3_Shift, Mod5) on layouts such
 * as es, and Alt only on others, so no modifier name fits every layout.
 */
export function hyprlandBindProblem(combo: readonly string[]): string | null {
  if (combo.includes("KEY_RIGHTALT"))
    return "Right Alt is AltGr on many layouts (es, de, fr…), so it can't be used as a modifier in a Hyprland bind. Use Left Alt instead.";
  return null;
}

/**
 * Splits a combo into Hyprland's `MODS, key` pair, or null when it cannot be
 * bound as a keyboard shortcut (empty, only modifiers, mouse buttons, Right
 * Alt, or more than one non-modifier key).
 */
export function hyprlandKeys(combo: readonly string[]): { mods: string; key: string } | null {
  if (combo.some(isMouseButton) || hyprlandBindProblem(combo)) return null;
  const mods: string[] = [];
  const keys: string[] = [];
  for (const code of combo) {
    const mod = HYPR_MODS[code];
    if (mod) {
      if (!mods.includes(mod)) mods.push(mod);
    } else keys.push(code);
  }
  const [only] = keys;
  if (keys.length !== 1 || !only) return null;
  const order = ["SUPER", "CTRL", "ALT", "SHIFT"];
  mods.sort((a, b) => order.indexOf(a) - order.indexOf(b));
  return { mods: mods.join(" "), key: hyprlandKeyName(only) };
}

/**
 * The key part of a Hyprland bind: an XKB keysym for letters, digits and keys
 * named the same on every layout, `code:<keycode>` for everything else.
 */
export function hyprlandKeyName(code: string): string {
  const known = HYPR_KEYS[code];
  if (known) return known;
  const kp = /^KEY_KP(\d)$/.exec(code);
  if (kp) return `KP_${kp[1] ?? ""}`;
  const rest = code.replace(/^KEY_/, "");
  if (/^F\d+$/.test(rest) || /^[A-Z0-9]$/.test(rest)) return rest;
  const evdev = EVDEV_CODES[code];
  if (evdev !== undefined) return `code:${evdev + XKB_KEYCODE_OFFSET}`;
  return rest.toLowerCase();
}
