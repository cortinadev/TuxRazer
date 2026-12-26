// SPDX-License-Identifier: GPL-3.0-or-later
// QA round 2: docked-device grouping after hotplug, the dock's view of a
// shared input-remapper group, Hyprland bind suggestions on a Spanish layout,
// and axe on the Buttons section in its busier states.
// Tests marked `it.fails` document known bugs (docs/qa/test-report-round2.md);
// flip them to `it` once fixed.
import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { axe } from "vitest-axe";
import { MOCK_IDS, createMockApi, type MockApi } from "./api/mock";
import type { Device } from "./bindings/Device";
import type { DeviceRemapState } from "./bindings/DeviceRemapState";
import { DeviceDetail } from "./components/DeviceDetail";
import { groupByParent } from "./lib/connection";
import { hyprlandKeys } from "./lib/evdev";
import { hyprlandSuggestions } from "./lib/remap";
import { AppStore } from "./store/appStore";
import { useAppState } from "./store/context";
import { openTab, renderWithStore } from "./test/utils";

function Selected({ id }: { id: string }) {
  const entry = useAppState().devices.find((d) => d.device.id === id);
  return entry ? <DeviceDetail entry={entry} /> : null;
}

async function renderDevice(id: string, api: MockApi = createMockApi()) {
  api.controls.setRemapper("ready");
  const store = new AppStore(api);
  api.onDeviceEvent((e) => act(() => store.handleEvent(e)));
  await store.load();
  const utils = renderWithStore(<Selected id={id} />, store);
  return { api, store, user: userEvent.setup(), ...utils };
}

async function mockDevices(): Promise<{ dock: Device; docked: Device }> {
  const all = await createMockApi().listDevices();
  const dock = all.find((d) => d.id === MOCK_IDS.dock);
  const docked = all.find((d) => d.id === MOCK_IDS.dockedMouse);
  if (!dock || !docked) throw new Error("mock devices missing");
  return { dock, docked };
}

const roots = (store: AppStore) =>
  groupByParent(store.getState().devices).map((n) => ({
    id: n.item.device.id,
    children: n.children.map((c) => c.item.device.id),
  }));

describe("docked device grouping after hotplug", () => {
  it("nests the docked mouse when both arrive with consistent topology", async () => {
    const { dock, docked } = await mockDevices();
    const store = new AppStore(createMockApi());
    act(() => store.handleEvent({ kind: "added", device: docked }));
    // Dock not known yet: the mouse is shown at the top level, not lost.
    expect(roots(store)).toEqual([{ id: docked.id, children: [] }]);
    act(() => store.handleEvent({ kind: "added", device: dock }));
    expect(roots(store)).toEqual([{ id: dock.id, children: [docked.id] }]);
  });

  it("stays stale when the mouse was first listed without its dock", async () => {
    // The backend links parentId/vidPid from the whole list, but only emits
    // `added` for new ids (tuxrazer-openrazer sync_devices). A mouse first
    // listed while its dock was missing keeps parentId=null and vidPid=null
    // in the UI until a full reload.
    const { dock, docked } = await mockDevices();
    const store = new AppStore(createMockApi());
    const orphan: Device = { ...docked, parentId: null, vidPid: null };
    act(() => store.handleEvent({ kind: "added", device: orphan }));
    act(() => store.handleEvent({ kind: "added", device: dock }));
    expect(roots(store)).toEqual([
      { id: docked.id, children: [] },
      { id: dock.id, children: [] },
    ]);
    // Re-emitting `added` for the existing id is enough to fix it: the store
    // replaces the device in place.
    act(() => store.handleEvent({ kind: "added", device: docked }));
    expect(roots(store)).toEqual([{ id: dock.id, children: [docked.id] }]);
  });
});

describe("the dock and the docked mouse share one input-remapper group", () => {
  /** What the real backend reports for the dock while the mouse's profile runs. */
  function sharedGroupApi(): MockApi {
    const api = createMockApi();
    const base = api.deviceRemapState.bind(api);
    api.deviceRemapState = async (id: string): Promise<DeviceRemapState> => {
      const mouse = await base(MOCK_IDS.dockedMouse);
      if (id !== MOCK_IDS.dock) return base(id);
      return {
        ...mouse,
        deviceId: MOCK_IDS.dock,
        group: "Razer Razer Mouse Dock Pro",
        activeProfileId: null,
        injectionState: "RUNNING",
      };
    };
    return api;
  }

  it("does not present the mouse's running remap as the dock's own", async () => {
    // Real hardware: remap_probe lists BTN_LEFT..BTN_EXTRA for the Mouse
    // Dock Pro too (same evdev nodes). Decision: while a mouse is docked, the
    // dock has no remap controls of its own and points at the mouse instead,
    // even if a backend still reports the shared group's inputs and state.
    const { store, user } = await renderDevice(MOCK_IDS.dock, sharedGroupApi());
    await openTab("Buttons");
    const section = await screen.findByRole("region", { name: "Buttons" }, { timeout: 500 });
    expect(within(section).queryByRole("button", { name: "Stop remapping" })).toBeNull();
    expect(within(section).queryByText("Active")).toBeNull();
    expect(section).toHaveTextContent("Buttons are remapped on Cobra HyperSpeed");
    await user.click(within(section).getByRole("button", { name: /Cobra HyperSpeed/ }));
    expect(store.getState().selectedId).toBe(MOCK_IDS.dockedMouse);
  });
});

describe("Hyprland bind suggestions on the Spanish layout", () => {
  it("names arrows and letters the same on every layout", () => {
    expect(hyprlandKeys(["KEY_LEFTMETA", "KEY_LEFTCTRL", "KEY_UP"])).toEqual({
      mods: "SUPER CTRL",
      key: "up",
    });
    expect(hyprlandKeys(["KEY_LEFTCTRL", "KEY_C"])).toEqual({ mods: "CTRL", key: "C" });
  });

  it("does not suggest US keysyms for keys that differ on es", () => {
    // Hyprland matches binds by keysym. On es, KEY_SEMICOLON is ñ (ntilde),
    // KEY_MINUS is ' (apostrophe), KEY_SLASH is minus, KEY_APOSTROPHE is
    // dead_acute: "bind = SUPER, semicolon" never fires. Layout-independent
    // `code:<evdev+8>` binds would.
    for (const code of ["KEY_SEMICOLON", "KEY_MINUS", "KEY_SLASH", "KEY_APOSTROPHE"]) {
      const k = hyprlandKeys(["KEY_LEFTMETA", code]);
      expect(["semicolon", "minus", "slash", "apostrophe"]).not.toContain(k?.key);
    }
  });

  it("does not turn Right Alt (AltGr on es) into ALT", () => {
    // On es, KEY_RIGHTALT is ISO_Level3_Shift (Mod5), not Alt.
    expect(hyprlandKeys(["KEY_RIGHTALT", "KEY_F1"])?.mods).not.toBe("ALT");
  });

  it("suggests one line per gesture direction bound to keys", () => {
    const lines = hyprlandSuggestions(
      [
        {
          input: "BTN_SIDE",
          action: {
            kind: "gesture",
            gesture: {
              threshold: 50,
              up: { kind: "keys", combo: ["KEY_LEFTMETA", "KEY_LEFTCTRL", "KEY_UP"] },
              down: { kind: "keys", combo: ["KEY_LEFTMETA", "KEY_LEFTCTRL", "KEY_DOWN"] },
              left: { kind: "nothing" },
              right: { kind: "original" },
              click: { kind: "original" },
            },
          },
        },
      ],
      [
        {
          code: "BTN_SIDE",
          kind: "mouseButton",
          label: "Side button (back)",
          gestureCapable: true,
          requiresDriverMode: false,
        },
      ],
    ).map((s) => s.line);
    expect(lines).toEqual([
      "bind = SUPER CTRL, up, togglespecialworkspace",
      "bind = SUPER CTRL, down, togglefloating",
    ]);
  });
});

describe("axe on the Buttons section", () => {
  it("has no violations with an applied profile and the Hyprland helper open", async () => {
    const { user } = await renderDevice(MOCK_IDS.mouse);
    await openTab("Buttons");
    const section = await screen.findByRole("region", { name: "Buttons" });
    await user.click(within(section).getByRole("button", { name: "Edit Wheel click" }));
    await user.click(screen.getByRole("radio", { name: "Gesture" }));
    await user.click(screen.getByRole("button", { name: "Done" }));
    await user.click(within(section).getByRole("button", { name: "Save and apply" }));
    await within(section).findByText(/is applied/);
    const results = await axe(section, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
  });

  it("has no violations on the keyboard's key list", async () => {
    const { user } = await renderDevice(MOCK_IDS.keyboard);
    await openTab("Buttons");
    const section = await screen.findByRole("region", { name: "Buttons" });
    await user.click(within(section).getByRole("button", { name: "New profile" }));
    await user.type(screen.getByRole("textbox", { name: "Profile name" }), "Typing{Enter}");
    await within(section).findByRole("list", { name: "Keys" });
    const results = await axe(section, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
  });
});
