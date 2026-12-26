// SPDX-License-Identifier: GPL-3.0-or-later
import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { axe } from "vitest-axe";
import type { Binding } from "../../bindings/Binding";
import type { MacroStep } from "../../bindings/MacroStep";
import type { RemapAction } from "../../bindings/RemapAction";
import type { RemapInput } from "../../bindings/RemapInput";
import type { RemapStatus } from "../../bindings/RemapStatus";
import { LIMITS, defaultGesture } from "../../lib/remap";
import { BindingEditor } from "./BindingEditor";
import { ComboEditor } from "./ComboEditor";
import { HYPR_FORMAT_STORAGE_KEY, HyprlandHelper } from "./HyprlandHelper";
import { MacroEditor } from "./MacroEditor";

const AXE = { rules: { "color-contrast": { enabled: false } } };

const side: RemapInput = {
  code: "BTN_SIDE",
  kind: "mouseButton",
  label: "Side button (back)",
  gestureCapable: true,
  requiresDriverMode: false,
};
const left: RemapInput = {
  code: "BTN_LEFT",
  kind: "mouseButton",
  label: "Left button",
  gestureCapable: false,
  requiresDriverMode: false,
};
const right: RemapInput = { ...left, code: "BTN_RIGHT", label: "Right button" };
const ready: RemapStatus = {
  installed: true,
  daemonRunning: true,
  version: "2.2.1",
  gesturesSupported: true,
  detail: null,
};

function Combo({ initial = [], spy }: { initial?: string[]; spy?: (c: string[]) => void }) {
  const [combo, setCombo] = useState(initial);
  return (
    <ComboEditor
      label="Keys to send"
      combo={combo}
      onChange={(c) => {
        spy?.(c);
        setCombo(c);
      }}
    />
  );
}

const keys = () =>
  within(screen.getByRole("list", { name: "Keys to send: current keys" }))
    .queryAllByRole("listitem")
    .map((li) => li.textContent.replace("×", ""));

describe("combo capture", () => {
  it("records a combination from the physical keys pressed", async () => {
    const user = userEvent.setup();
    const spy = vi.fn();
    render(<Combo spy={spy} />);
    const rec = screen.getByRole("button", { name: "Press keys to record" });
    await user.click(rec);
    expect(rec).toHaveAttribute("aria-pressed", "true");
    await user.keyboard("{Control>}{Shift>}t{/Shift}{/Control}");
    expect(spy).toHaveBeenCalledTimes(1);
    expect(spy).toHaveBeenCalledWith(["KEY_LEFTCTRL", "KEY_LEFTSHIFT", "KEY_T"]);
    expect(rec).toHaveAttribute("aria-pressed", "false");
    expect(keys()).toEqual(["Ctrl", "Shift", "T"]);
  });

  it("captures Tab and Escape instead of moving focus or closing", async () => {
    const user = userEvent.setup();
    const spy = vi.fn();
    render(<Combo spy={spy} />);
    await user.click(screen.getByRole("button", { name: "Press keys to record" }));
    await user.keyboard("{Alt>}{Tab}{/Alt}");
    expect(spy).toHaveBeenLastCalledWith(["KEY_LEFTALT", "KEY_TAB"]);
    await user.click(screen.getByRole("button", { name: "Press keys to record" }));
    await user.keyboard("{Escape}");
    expect(spy).toHaveBeenLastCalledWith(["KEY_ESC"]);
  });

  it("explains keys it cannot record", async () => {
    const user = userEvent.setup();
    render(<Combo />);
    const rec = screen.getByRole("button", { name: "Press keys to record" });
    await user.click(rec);
    fireEvent.keyDown(rec, { key: "Fn", code: "Fn" });
    expect(screen.getByRole("status")).toHaveTextContent(/cannot be recorded.*from the list/);
  });

  it("adds keys and mouse buttons from the searchable list and removes them", async () => {
    const user = userEvent.setup();
    render(<Combo initial={["KEY_LEFTMETA"]} />);
    await user.click(screen.getByText("Choose from list"));
    await user.type(screen.getByRole("searchbox", { name: "Search keys and buttons" }), "F13");
    const list = screen.getByRole("listbox", { name: /Key or button/ });
    expect(
      within(list)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["F13"]);
    await user.click(screen.getByRole("button", { name: "Add key" }));
    expect(keys()).toEqual(["Super", "F13"]);
    const search = screen.getByRole("searchbox", { name: "Search keys and buttons" });
    await user.clear(search);
    await user.type(search, "middle");
    await user.selectOptions(screen.getByRole("listbox", { name: /Key or button/ }), "BTN_MIDDLE");
    await user.click(screen.getByRole("button", { name: "Add key" }));
    expect(keys()).toEqual(["Super", "F13", "Middle click"]);
    await user.click(screen.getByRole("button", { name: "Remove F13" }));
    expect(keys()).toEqual(["Super", "Middle click"]);
  });

  it("keeps at most six keys", async () => {
    const user = userEvent.setup();
    render(<Combo initial={["KEY_A", "KEY_B", "KEY_C", "KEY_D", "KEY_E", "KEY_F"]} />);
    await user.click(screen.getByText("Choose from list"));
    expect(screen.getByRole("button", { name: "Add key" })).toBeDisabled();
  });
});

function Macro({ initial, spy }: { initial: MacroStep[]; spy?: (s: MacroStep[]) => void }) {
  const [steps, setSteps] = useState(initial);
  return (
    <MacroEditor
      steps={steps}
      onChange={(s) => {
        spy?.(s);
        setSteps(s);
      }}
    />
  );
}

describe("macro editor", () => {
  it("adds, edits, reorders and removes steps", async () => {
    const user = userEvent.setup();
    const spy = vi.fn();
    render(<Macro initial={[]} spy={spy} />);
    await user.click(screen.getByRole("button", { name: "Add text" }));
    await user.type(screen.getByRole("textbox", { name: "Step 1 text" }), "hi");
    await user.click(screen.getByRole("button", { name: "Add wait" }));
    const wait = screen.getByRole("spinbutton", { name: "Step 2 wait (ms)" });
    await user.clear(wait);
    await user.type(wait, "250");
    await user.click(screen.getByRole("button", { name: "Move step 2 up" }));
    expect(spy).toHaveBeenLastCalledWith([
      { kind: "waitMs", ms: 250 },
      { kind: "text", text: "hi" },
    ]);
    const steps = within(screen.getByRole("list", { name: "Macro steps" })).getAllByRole(
      "listitem",
    );
    expect(steps[0]).toHaveAccessibleName("Step 1: Wait 250 ms");
    expect(screen.getByRole("button", { name: "Move step 1 up" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Move step 2 down" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Remove step 1" }));
    expect(spy).toHaveBeenLastCalledWith([{ kind: "text", text: "hi" }]);
  });

  it("warns before saving a macro that expands past the backend's limit", () => {
    const { unmount } = render(<Macro initial={[{ kind: "text", text: "a".repeat(700) }]} />);
    expect(screen.getByRole("status")).toHaveTextContent("About 700 of 900");
    expect(screen.queryByRole("alert")).toBeNull();
    unmount();
    render(<Macro initial={[{ kind: "text", text: "á".repeat(500) }]} />);
    expect(screen.getByRole("alert")).toHaveTextContent(/about 1000 .* limit is 900/);
  });

  it("validates waits and text against the backend limits", async () => {
    const user = userEvent.setup();
    render(<Macro initial={[{ kind: "waitMs", ms: 100 }]} />);
    const wait = screen.getByRole("spinbutton", { name: "Step 1 wait (ms)" });
    await user.clear(wait);
    await user.type(wait, "10001");
    expect(screen.getByText(/Waits must be 1–10000 ms/)).toBeInTheDocument();
    expect(wait).toHaveAttribute("aria-invalid", "true");
  });

  it("stops adding at 200 steps", () => {
    const full = Array.from({ length: LIMITS.macroMaxSteps }, () => ({
      kind: "waitMs" as const,
      ms: 1,
    }));
    render(<Macro initial={full} />);
    expect(screen.getByRole("button", { name: "Add keys" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Add wait" })).toBeDisabled();
    expect(screen.getByText(/Maximum of 200 steps/)).toBeInTheDocument();
  });
});

function renderEditor({
  input = side,
  action = null,
  bindings = [],
  status = ready,
}: {
  input?: RemapInput;
  action?: RemapAction | null;
  bindings?: Binding[];
  status?: RemapStatus | null;
}) {
  const onSave = vi.fn();
  const onClose = vi.fn();
  const utils = render(
    <BindingEditor
      input={input}
      action={action}
      bindings={bindings}
      status={status}
      onSave={onSave}
      onClose={onClose}
    />,
  );
  return { onSave, onClose, ...utils };
}

describe("binding editor", () => {
  it("is a labelled modal that focuses inside and closes on Escape", async () => {
    const user = userEvent.setup();
    const { onClose } = renderEditor({});
    const dialog = screen.getByRole("dialog", { name: "Remap Side button (back)" });
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalled();
  });

  it("traps focus inside the dialog", async () => {
    const user = userEvent.setup();
    renderEditor({});
    const dialog = screen.getByRole("dialog");
    for (let i = 0; i < 12; i++) {
      await user.tab();
      expect(dialog).toContainElement(document.activeElement as HTMLElement);
    }
  });

  it("does not close while recording a combo (Escape is recorded)", async () => {
    const user = userEvent.setup();
    const { onClose } = renderEditor({});
    await user.click(screen.getByRole("radio", { name: "Key or combination" }));
    await user.click(screen.getByRole("button", { name: "Press keys to record" }));
    await user.keyboard("{Escape}");
    expect(onClose).not.toHaveBeenCalled();
    expect(keys()).toEqual(["Esc"]);
  });

  it("saves a combination, a disable and the default", async () => {
    const user = userEvent.setup();
    const { onSave } = renderEditor({});
    const done = screen.getByRole("button", { name: "Done" });
    await user.click(screen.getByRole("radio", { name: "Key or combination" }));
    expect(done).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Press keys to record" }));
    await user.keyboard("{Meta>}{Tab}{/Meta}");
    await user.click(done);
    expect(onSave).toHaveBeenLastCalledWith({
      kind: "keys",
      combo: ["KEY_LEFTMETA", "KEY_TAB"],
    });
    await user.click(screen.getByRole("radio", { name: "Disabled" }));
    await user.click(done);
    expect(onSave).toHaveBeenLastCalledWith({ kind: "disable" });
    await user.click(screen.getByRole("radio", { name: "Default" }));
    await user.click(done);
    expect(onSave).toHaveBeenLastCalledWith(null);
  });

  it("builds a macro", async () => {
    const user = userEvent.setup();
    const { onSave } = renderEditor({});
    await user.click(screen.getByRole("radio", { name: "Macro" }));
    // Starts with one empty keys step.
    expect(screen.getByRole("button", { name: "Done" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Remove step 1" }));
    await user.click(screen.getByRole("button", { name: "Add text" }));
    await user.type(screen.getByRole("textbox", { name: "Step 1 text" }), "git status");
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(onSave).toHaveBeenCalledWith({
      kind: "macro",
      steps: [{ kind: "text", text: "git status" }],
    });
  });

  it("has no axe violations", async () => {
    const user = userEvent.setup();
    const { container } = renderEditor({});
    await user.click(screen.getByRole("radio", { name: "Gesture" }));
    const results = await axe(container, AXE);
    expect(results.violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
  });
});

describe("gesture availability", () => {
  const gestureRadio = () => screen.getByRole("radio", { name: "Gesture" });

  it("is offered for gesture-capable buttons when gestures are supported", async () => {
    const user = userEvent.setup();
    const { onSave } = renderEditor({});
    expect(gestureRadio()).toBeEnabled();
    await user.click(gestureRadio());
    expect(screen.getByRole("slider", { name: "Threshold" })).toHaveValue("50");
    for (const name of ["Swipe up", "Swipe down", "Swipe left", "Swipe right", "Click (no swipe)"])
      expect(screen.getByRole("group", { name })).toBeInTheDocument();
    // Click offers Original / Keys / Nothing; directions Keys / Nothing.
    const click = screen.getByRole("group", { name: "Click (no swipe)" });
    expect(
      within(click)
        .getAllByRole("radio")
        .map((r) => r.getAttribute("value")),
    ).toEqual(["original", "keys", "nothing"]);
    const up = screen.getByRole("group", { name: "Swipe up" });
    await user.click(within(up).getByRole("radio", { name: "Nothing" }));
    await user.click(screen.getByRole("button", { name: "Done" }));
    const g = defaultGesture();
    expect(onSave).toHaveBeenCalledWith({
      kind: "gesture",
      gesture: { ...g, up: { kind: "nothing" } },
    });
  });

  it("takes thresholds past the slider in the numeric field, up to the backend's 1000", async () => {
    const user = userEvent.setup();
    const { onSave } = renderEditor({});
    await user.click(gestureRadio());
    expect(screen.getByRole("slider", { name: "Threshold" })).toHaveAttribute("max", "300");
    const field = screen.getByRole("textbox", { name: "Threshold value in counts" });
    await user.clear(field);
    await user.type(field, "1500{Enter}");
    expect(field).toHaveValue("1000");
    await user.clear(field);
    await user.type(field, "800{Enter}");
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(onSave).toHaveBeenCalledWith({
      kind: "gesture",
      gesture: { ...defaultGesture(), threshold: 800 },
    });
  });

  it("is disabled with an explanation when input-remapper has no gesture support", () => {
    renderEditor({ status: { ...ready, gesturesSupported: false } });
    expect(gestureRadio()).toBeDisabled();
    expect(gestureRadio()).toHaveAccessibleDescription(/no gesture support/);
  });

  it("is disabled when input-remapper is not running", () => {
    renderEditor({ status: { ...ready, daemonRunning: false } });
    expect(gestureRadio()).toBeDisabled();
    expect(gestureRadio()).toHaveAccessibleDescription(/input-remapper running/);
  });

  it("is disabled for the left/right buttons and keyboard keys", () => {
    renderEditor({ input: left });
    expect(gestureRadio()).toBeDisabled();
    expect(gestureRadio()).toHaveAccessibleDescription(/left and right buttons cannot/);
  });

  it("keeps an existing gesture editable even when support went away", () => {
    renderEditor({
      action: { kind: "gesture", gesture: defaultGesture() },
      status: { ...ready, gesturesSupported: false },
    });
    expect(gestureRadio()).toBeChecked();
    expect(gestureRadio()).toBeEnabled();
  });
});

describe("left/right protection in the editor", () => {
  it("does not allow disabling left when right is already disabled", () => {
    renderEditor({ input: left, bindings: [{ input: "BTN_RIGHT", action: { kind: "disable" } }] });
    const disable = screen.getByRole("radio", { name: "Disabled" });
    expect(disable).toBeDisabled();
    expect(disable).toHaveAccessibleDescription(/At least one of left and right/);
  });

  it("allows disabling right when left works", () => {
    renderEditor({ input: right });
    expect(screen.getByRole("radio", { name: "Disabled" })).toBeEnabled();
  });
});

describe("Hyprland helper", () => {
  const bindings: Binding[] = [
    { input: "BTN_SIDE", action: { kind: "gesture", gesture: defaultGesture() } },
    { input: "BTN_EXTRA", action: { kind: "keys", combo: ["KEY_LEFTMETA", "KEY_TAB"] } },
    { input: "BTN_MIDDLE", action: { kind: "keys", combo: ["KEY_BACK"] } },
  ];
  const inputs: RemapInput[] = [
    side,
    { ...side, code: "BTN_EXTRA", label: "Side button (forward)" },
    { ...side, code: "BTN_MIDDLE", label: "Wheel click" },
  ];

  it("lists editable bind lines for every combo and copies them", async () => {
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
    render(<HyprlandHelper bindings={bindings} inputs={inputs} />);
    await user.click(screen.getByRole("radio", { name: "Classic (hyprland.conf)" }));
    expect(screen.getByText("~/.config/hypr/hyprland.conf")).toBeInTheDocument();
    const right = screen.getByRole("textbox", { name: "Side button (back) · swipe right" });
    expect(right).toHaveValue("bind = SUPER CTRL, right, workspace, e+1");
    expect(screen.getByRole("textbox", { name: "Side button (forward)" })).toHaveValue(
      "bind = SUPER, Tab, exec, your-command",
    );
    // Plain keys need no Hyprland binding.
    expect(screen.queryByRole("textbox", { name: "Wheel click" })).toBeNull();
    expect(screen.getAllByRole("textbox")).toHaveLength(5);

    await user.clear(right);
    await user.type(right, "bind = SUPER CTRL, right, movetoworkspace, e+1");
    await user.click(
      screen.getByRole("button", { name: "Copy line for Side button (back) · swipe right" }),
    );
    expect(writeText).toHaveBeenLastCalledWith("bind = SUPER CTRL, right, movetoworkspace, e+1");
    expect(screen.getByRole("button", { name: /swipe right/ })).toHaveTextContent("Copied");
    await user.click(screen.getByRole("button", { name: "Copy all" }));
    expect(writeText.mock.lastCall?.[0].split("\n")).toHaveLength(5);
  });

  it("defaults to Lua binds for hyprland.lua and remembers the format", async () => {
    const user = userEvent.setup();
    const { unmount } = render(<HyprlandHelper bindings={bindings} inputs={inputs} />);
    expect(screen.getByRole("radio", { name: /^Lua/ })).toBeChecked();
    expect(screen.getByText("~/.config/hypr/hyprland.lua")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Side button (back) · swipe right" })).toHaveValue(
      'hl.bind("SUPER + CTRL + right", hl.dsp.focus({ workspace = "e+1" }))',
    );
    expect(screen.getByRole("textbox", { name: "Side button (back) · swipe left" })).toHaveValue(
      'hl.bind("SUPER + CTRL + left", hl.dsp.focus({ workspace = "e-1" }))',
    );
    expect(screen.getByRole("textbox", { name: "Side button (forward)" })).toHaveValue(
      'hl.bind("SUPER + Tab", hl.dsp.exec_cmd("your-command"))',
    );
    await user.click(screen.getByRole("radio", { name: "Classic (hyprland.conf)" }));
    expect(localStorage.getItem(HYPR_FORMAT_STORAGE_KEY)).toBe("conf");
    unmount();
    render(<HyprlandHelper bindings={bindings} inputs={inputs} />);
    expect(screen.getByRole("radio", { name: "Classic (hyprland.conf)" })).toBeChecked();
    expect(screen.getByRole("textbox", { name: "Side button (forward)" })).toHaveValue(
      "bind = SUPER, Tab, exec, your-command",
    );
  });

  it("applies action presets in the chosen format and resets edits on a format change", async () => {
    const user = userEvent.setup();
    render(<HyprlandHelper bindings={bindings} inputs={inputs} />);
    const up = screen.getByRole("textbox", { name: "Side button (back) · swipe up" });
    const preset = screen.getByRole("combobox", {
      name: "Action preset for Side button (back) · swipe up",
    });
    await user.selectOptions(preset, "Toggle overview (your command)");
    expect(up).toHaveValue(
      'hl.bind("SUPER + CTRL + up", hl.dsp.exec_cmd("your-overview-command"))',
    );
    expect(preset).toHaveValue("");
    await user.selectOptions(preset, "Next workspace");
    expect(up).toHaveValue('hl.bind("SUPER + CTRL + up", hl.dsp.focus({ workspace = "e+1" }))');
    await user.clear(up);
    await user.type(up, "custom");
    await user.click(screen.getByRole("radio", { name: "Classic (hyprland.conf)" }));
    const upConf = screen.getByRole("textbox", { name: "Side button (back) · swipe up" });
    expect(upConf).toHaveValue("bind = SUPER CTRL, up, togglespecialworkspace");
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Action preset for Side button (back) · swipe up" }),
      "Previous workspace",
    );
    expect(upConf).toHaveValue("bind = SUPER CTRL, up, workspace, e-1");
  });

  it("keeps the keycode and AltGr rules in Lua", () => {
    render(
      <HyprlandHelper
        bindings={[
          {
            input: "BTN_SIDE",
            action: { kind: "keys", combo: ["KEY_LEFTMETA", "KEY_SEMICOLON"] },
          },
          { input: "BTN_EXTRA", action: { kind: "keys", combo: ["KEY_RIGHTALT", "KEY_F1"] } },
        ]}
        inputs={inputs}
      />,
    );
    expect(screen.getByRole("textbox", { name: "Side button (back)" })).toHaveValue(
      'hl.bind("SUPER + code:47", hl.dsp.exec_cmd("your-command"))',
    );
    expect(screen.getByRole("list", { name: "Combos without a suggestion" })).toHaveTextContent(
      /Side button \(forward\):.*AltGr/,
    );
  });

  it("reports clipboard failures", async () => {
    const user = userEvent.setup();
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("denied"));
    render(<HyprlandHelper bindings={bindings} inputs={inputs} />);
    await user.click(screen.getByRole("button", { name: "Copy all" }));
    expect(screen.getByRole("alert")).toHaveTextContent(/Could not access the clipboard/);
  });

  it("warns instead of suggesting a bind for Right Alt combos", () => {
    render(
      <HyprlandHelper
        bindings={[
          { input: "BTN_SIDE", action: { kind: "keys", combo: ["KEY_RIGHTALT", "KEY_F1"] } },
        ]}
        inputs={inputs}
      />,
    );
    expect(screen.queryByRole("textbox")).toBeNull();
    const list = screen.getByRole("list", { name: "Combos without a suggestion" });
    expect(list).toHaveTextContent(/Side button \(back\):.*AltGr/);
  });

  it("renders nothing without combos", () => {
    const { container } = render(<HyprlandHelper bindings={[]} inputs={inputs} />);
    expect(container).toBeEmptyDOMElement();
  });
});
