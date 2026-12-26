// SPDX-License-Identifier: GPL-3.0-or-later
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { axe } from "vitest-axe";
import { MOCK_IDS, createMockApi, type RemapperMode } from "../../api/mock";
import { AppStore } from "../../store/appStore";
import { useAppState } from "../../store/context";
import { openTab, renderWithStore } from "../../test/utils";
import { DeviceDetail } from "../DeviceDetail";

function Selected({ id }: { id: string }) {
  const entry = useAppState().devices.find((d) => d.device.id === id);
  return entry ? <DeviceDetail entry={entry} /> : null;
}

async function renderDevice(id: string, mode: RemapperMode = "ready", api = createMockApi()) {
  api.controls.setRemapper(mode);
  const store = new AppStore(api);
  api.onDeviceEvent((e) => act(() => store.handleEvent(e)));
  await store.load();
  const utils = renderWithStore(<Selected id={id} />, store);
  await openTab("Buttons");
  const section = await screen.findByRole("region", { name: "Buttons" });
  return { api, store, section, user: userEvent.setup(), ...utils };
}

const btn = (name: string | RegExp) => screen.getByRole("button", { name });

async function createProfile(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(btn("New profile"));
  await user.type(screen.getByRole("textbox", { name: "Profile name" }), `${name}{Enter}`);
}

describe("Buttons section", () => {
  it("appears for the mouse and the keyboard", async () => {
    const { unmount } = await renderDevice(MOCK_IDS.mouse);
    expect(screen.getByRole("list", { name: "Buttons" })).toBeInTheDocument();
    unmount();
    const { section, user } = await renderDevice(MOCK_IDS.keyboard);
    // No profile yet: the user creates one first.
    expect(within(section).getByText(/No remap profiles for this device yet/)).toBeVisible();
    await createProfile(user, "Typing");
    expect(await screen.findByRole("list", { name: "Keys" })).toBeInTheDocument();
  });

  it("is absent for devices without remappable inputs", async () => {
    const api = createMockApi();
    const base = api.deviceRemapState.bind(api);
    api.deviceRemapState = async (id) => ({ ...(await base(id)), inputs: [] });
    const store = new AppStore(api);
    await store.load();
    renderWithStore(<Selected id={MOCK_IDS.mouse} />, store);
    await screen.findByRole("region", { name: "Polling rate" });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 0));
    });
    expect(screen.queryByRole("tab", { name: "Buttons" })).toBeNull();
    expect(screen.queryByRole("region", { name: "Buttons" })).toBeNull();
  });

  it("points the dock at the docked mouse, and remaps the dock once it is lifted", async () => {
    const { api, section } = await renderDevice(MOCK_IDS.dock);
    expect(section).toHaveTextContent("Buttons are remapped on Cobra HyperSpeed");
    expect(within(section).queryByRole("list", { name: "Buttons" })).toBeNull();
    act(() => api.controls.liftFromDock(true));
    expect(await screen.findByText(/No remap profiles for this device yet/)).toBeVisible();
    expect(screen.queryByText(/Buttons are remapped on/)).toBeNull();
  });

  it("shows each mouse button with its saved binding", async () => {
    const { section } = await renderDevice(MOCK_IDS.mouse);
    const rows = within(screen.getByRole("list", { name: "Buttons" })).getAllByRole("listitem");
    expect(rows.map((r) => r.querySelector("code")?.textContent)).toEqual([
      "BTN_LEFT",
      "BTN_RIGHT",
      "BTN_MIDDLE",
      "BTN_SIDE",
      "BTN_EXTRA",
    ]);
    expect(rows[4]).toHaveTextContent("Ctrl + T");
    expect(rows[3]).toHaveTextContent("Default");
    expect(within(section).getByRole("combobox", { name: "Remap profile" })).toHaveDisplayValue(
      "Desktop (mock)",
    );
  });

  it("draws a callout per reported input, so a new DPI button input just appears", async () => {
    const api = createMockApi();
    const base = api.deviceRemapState.bind(api);
    api.deviceRemapState = async (id) => {
      const rs = await base(id);
      return {
        ...rs,
        inputs: [
          ...rs.inputs,
          {
            code: "BTN_DPI",
            kind: "mouseButton",
            label: "DPI button",
            gestureCapable: true,
            requiresDriverMode: false,
          },
        ],
      };
    };
    const { container } = await renderDevice(MOCK_IDS.mouse, "ready", api);
    const list = screen.getByRole("list", { name: "Buttons" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(6);
    expect(rows[5]).toHaveTextContent("DPI button");
    expect(
      within(rows[5] as HTMLElement).getByRole("button", { name: "Edit DPI button" }),
    ).toBeEnabled();
    // One leader line per input with a known spot on the outline.
    expect(container.querySelectorAll(".mouse-diagram .leader")).toHaveLength(6);
  });

  it("filters the keyboard's keys by search", async () => {
    const { user } = await renderDevice(MOCK_IDS.keyboard);
    await createProfile(user, "Typing");
    const list = await screen.findByRole("list", { name: "Keys" });
    expect(within(list).getAllByRole("listitem").length).toBeGreaterThan(80);
    await user.type(screen.getByRole("searchbox", { name: "Search keys" }), "caps");
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    expect(within(list).getByText("Caps Lock")).toBeInTheDocument();
  });

  it("has no axe violations", async () => {
    const { section } = await renderDevice(MOCK_IDS.mouse);
    const results = await axe(section, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
  });
});

describe("status banners", () => {
  it("explains a missing input-remapper, links to Diagnostics, and blocks applying", async () => {
    const { section, store, user } = await renderDevice(MOCK_IDS.mouse, "notInstalled");
    expect(within(section).getByText("input-remapper is not installed")).toBeInTheDocument();
    expect(btn("Save and apply")).toBeDisabled();
    expect(btn("Stop remapping")).toBeDisabled();
    // No command-running buttons: only re-checking and Diagnostics.
    expect(within(section).queryByText(/sudo|systemctl/)).toBeNull();
    await user.click(within(section).getByRole("button", { name: "Open diagnostics" }));
    expect(store.getState().view).toBe("diagnostics");
  });

  it("explains a stopped daemon and picks up when it starts", async () => {
    const { section, api, user } = await renderDevice(MOCK_IDS.mouse, "daemonStopped");
    expect(within(section).getByText("input-remapper is not running")).toBeInTheDocument();
    expect(btn("Save and apply")).toBeDisabled();
    api.controls.setRemapper("ready");
    await user.click(btn("Check again"));
    expect(await within(section).findByText(/gestures supported/)).toBeInTheDocument();
    expect(btn("Save and apply")).toBeEnabled();
  });

  it("says gestures are unavailable when the build lacks them", async () => {
    const { section } = await renderDevice(MOCK_IDS.mouse, "noGestures");
    expect(within(section).getByText("Gestures are unavailable")).toBeInTheDocument();
    expect(btn("Save and apply")).toBeEnabled();
  });

  it("reacts to the mock toolbar through the store", async () => {
    const { section, api, store } = await renderDevice(MOCK_IDS.mouse);
    expect(within(section).getByText(/gestures supported/)).toBeInTheDocument();
    api.controls.setRemapper("notInstalled");
    act(() => store.invalidateRemap());
    expect(await within(section).findByText("input-remapper is not installed")).toBeInTheDocument();
  });
});

describe("apply and stop", () => {
  it("keeps edits pending until Save and apply, then shows the active state", async () => {
    const { section, api, user } = await renderDevice(MOCK_IDS.mouse);
    expect(within(section).getByText("Not active")).toBeInTheDocument();
    await user.click(btn("Edit Side button (back)"));
    const dialog = screen.getByRole("dialog", { name: "Remap Side button (back)" });
    await user.click(within(dialog).getByRole("radio", { name: "Disabled" }));
    await user.click(within(dialog).getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(within(section).getByText("Unsaved changes")).toBeInTheDocument();
    expect(within(section).getByText("Unsaved")).toBeInTheDocument();
    // Nothing reached the backend yet.
    expect((await api.listRemapProfiles(MOCK_IDS.mouse))[0]?.bindings).toHaveLength(1);
    expect((await api.deviceRemapState(MOCK_IDS.mouse)).activeProfileId).toBeNull();

    await user.click(btn("Save and apply"));
    expect(await within(section).findByText("Active: Desktop (mock)")).toBeInTheDocument();
    expect(within(section).getByText("All changes saved")).toBeInTheDocument();
    expect(within(section).getByText(/is applied/)).toBeInTheDocument();
    const state = await api.deviceRemapState(MOCK_IDS.mouse);
    expect(state).toMatchObject({
      activeProfileId: "mock-remap-desktop",
      injectionState: "RUNNING",
    });
    expect((await api.listRemapProfiles(MOCK_IDS.mouse))[0]?.bindings).toHaveLength(2);

    await user.click(btn("Stop remapping"));
    expect(await within(section).findByText("Not active")).toBeInTheDocument();
    expect((await api.deviceRemapState(MOCK_IDS.mouse)).injectionState).toBe("STOPPED");
    expect(btn("Stop remapping")).toBeDisabled();
  });

  it("Save stores without applying, and Discard reverts the draft", async () => {
    const { section, api, user } = await renderDevice(MOCK_IDS.mouse);
    await user.click(btn("Reset Side button (forward) to default"));
    expect(within(section).getByText("Unsaved changes")).toBeInTheDocument();
    await user.click(btn("Discard changes"));
    expect(within(section).getByText("All changes saved")).toBeInTheDocument();
    await user.click(btn("Reset Side button (forward) to default"));
    await user.click(btn("Save"));
    expect(await within(section).findByText(/Saved “Desktop \(mock\)”. Not applied/)).toBeVisible();
    expect((await api.listRemapProfiles(MOCK_IDS.mouse))[0]?.bindings).toEqual([]);
    expect((await api.deviceRemapState(MOCK_IDS.mouse)).activeProfileId).toBeNull();
  });

  it("shows backend errors from applying", async () => {
    const { section, api, user } = await renderDevice(MOCK_IDS.mouse);
    api.controls.setRemapper("daemonStopped");
    await user.click(btn("Save and apply"));
    expect(await within(section).findByRole("alert")).toHaveTextContent(/not running/);
  });

  it("suggests Hyprland binds for a new gesture and blocks it if support goes away", async () => {
    const { section, user, api, store } = await renderDevice(MOCK_IDS.mouse, "ready");
    await user.click(btn("Edit Wheel click"));
    await user.click(screen.getByRole("radio", { name: "Gesture" }));
    await user.click(screen.getByRole("button", { name: "Done" }));
    // The Hyprland helper suggests binds for the gesture combos (Lua by default).
    expect(within(section).getByRole("textbox", { name: "Wheel click · swipe right" })).toHaveValue(
      'hl.bind("SUPER + CTRL + right", hl.dsp.focus({ workspace = "e+1" }))',
    );
    expect(btn("Save and apply")).toBeEnabled();
    api.controls.setRemapper("noGestures");
    act(() => store.invalidateRemap());
    expect(
      await within(section).findByText(/Wheel click: Your input-remapper build has no gesture/),
    ).toBeInTheDocument();
    expect(btn("Save and apply")).toBeDisabled();
    expect(btn("Save")).toBeDisabled();
  });
});

describe("left/right protection", () => {
  it("warns before remapping the left button", async () => {
    const { user } = await renderDevice(MOCK_IDS.mouse);
    await user.click(btn("Edit Left button"));
    const warn = screen.getByRole("alertdialog", { name: "Remap the left button?" });
    await user.click(within(warn).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    await user.click(btn("Edit Left button"));
    await user.click(screen.getByRole("button", { name: "Remap anyway" }));
    expect(screen.getByRole("dialog", { name: "Remap Left button" })).toBeInTheDocument();
  });

  it("never allows both left and right disabled", async () => {
    const { user } = await renderDevice(MOCK_IDS.mouse);
    await user.click(btn("Edit Right button"));
    await user.click(screen.getByRole("radio", { name: "Disabled" }));
    await user.click(screen.getByRole("button", { name: "Done" }));
    await user.click(btn("Edit Left button"));
    await user.click(screen.getByRole("button", { name: "Remap anyway" }));
    expect(screen.getByRole("radio", { name: "Disabled" })).toBeDisabled();
  });
});

describe("profiles", () => {
  it("creates, renames, duplicates and deletes profiles with confirmation", async () => {
    const { section, api, user } = await renderDevice(MOCK_IDS.mouse);
    const select = () => within(section).getByRole("combobox", { name: "Remap profile" });

    await user.click(btn("New profile"));
    const nameBox = screen.getByRole("textbox", { name: "Profile name" });
    expect(nameBox).toHaveFocus();
    await user.type(nameBox, "Gaming{Enter}");
    await waitFor(() => expect(select()).toHaveDisplayValue("Gaming"));

    await user.click(btn("Rename Gaming"));
    const rename = screen.getByRole("textbox", { name: "Profile name" });
    await user.clear(rename);
    await user.type(rename, "FPS");
    await user.click(screen.getByRole("button", { name: "Rename" }));
    await waitFor(() => expect(select()).toHaveDisplayValue("FPS"));

    await user.click(btn("Duplicate FPS"));
    await waitFor(() => expect(select()).toHaveDisplayValue("FPS (copy)"));
    expect((await api.listRemapProfiles(MOCK_IDS.mouse)).map((p) => p.name)).toEqual([
      "Desktop (mock)",
      "FPS",
      "FPS (copy)",
    ]);

    await user.click(btn("Delete FPS (copy)"));
    const confirm = screen.getByRole("alertdialog", { name: "Delete remap profile?" });
    await user.click(within(confirm).getByRole("button", { name: "Delete" }));
    await waitFor(async () =>
      expect((await api.listRemapProfiles(MOCK_IDS.mouse)).map((p) => p.name)).toEqual([
        "Desktop (mock)",
        "FPS",
      ]),
    );
  });

  it("asks before switching profiles with unsaved changes", async () => {
    const { section, user } = await renderDevice(MOCK_IDS.mouse);
    await user.click(btn("New profile"));
    await user.type(screen.getByRole("textbox", { name: "Profile name" }), "Other{Enter}");
    const select = within(section).getByRole("combobox", { name: "Remap profile" });
    await waitFor(() => expect(select).toHaveDisplayValue("Other"));
    await user.click(btn("Edit Side button (back)"));
    await user.click(screen.getByRole("radio", { name: "Disabled" }));
    await user.click(screen.getByRole("button", { name: "Done" }));
    await user.selectOptions(select, "Desktop (mock)");
    const confirm = screen.getByRole("alertdialog", { name: "Discard unsaved changes?" });
    await user.click(within(confirm).getByRole("button", { name: "Cancel" }));
    expect(select).toHaveDisplayValue("Other");
    await user.selectOptions(select, "Desktop (mock)");
    await user.click(screen.getByRole("button", { name: "Discard" }));
    expect(select).toHaveDisplayValue("Desktop (mock)");
  });
});
