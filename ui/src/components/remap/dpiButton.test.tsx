// SPDX-License-Identifier: GPL-3.0-or-later
// The docked Cobra HyperSpeed's DPI button (DPI click / DPI hold), which
// needs driver mode: diagram, editor notes, driver-mode state and the
// stale-preset banner, over the mock backend.
import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { axe } from "vitest-axe";
import { MOCK_IDS, createMockApi } from "../../api/mock";
import { DPI_TIMING_NOTE, DRIVER_MODE_NOTE } from "../../lib/remap";
import { AppStore } from "../../store/appStore";
import { useAppState } from "../../store/context";
import { openTab, renderWithStore } from "../../test/utils";
import { DeviceDetail } from "../DeviceDetail";

function Selected({ id }: { id: string }) {
  const entry = useAppState().devices.find((d) => d.device.id === id);
  return entry ? <DeviceDetail entry={entry} /> : null;
}

async function renderDocked() {
  const api = createMockApi();
  const store = new AppStore(api);
  api.onDeviceEvent((e) => act(() => store.handleEvent(e)));
  await store.load();
  const utils = renderWithStore(<Selected id={MOCK_IDS.dockedMouse} />, store);
  await openTab("Buttons");
  const section = await screen.findByRole("region", { name: "Buttons" });
  const user = userEvent.setup();
  if (!within(section).queryByRole("list", { name: "Buttons" })) {
    await user.click(screen.getByRole("button", { name: "New profile" }));
    await user.type(screen.getByRole("textbox", { name: "Profile name" }), "Docked{Enter}");
  }
  await within(section).findByRole("list", { name: "Buttons" });
  return { api, store, section, user, ...utils };
}

const btn = (name: string | RegExp) => screen.getByRole("button", { name });

describe("DPI button (driver mode)", () => {
  it("draws DPI click and DPI hold on the mouse diagram, behind the wheel", async () => {
    const { section, container } = await renderDocked();
    const list = within(section).getByRole("list", { name: "Buttons" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(7);
    expect(within(list).getByText("DPI button (click)")).toBeInTheDocument();
    expect(within(list).getByText("DPI button (hold)")).toBeInTheDocument();
    // Both have a leader line to the outline, like the buttons.
    expect(container.querySelectorAll(".mouse-diagram .leader")).toHaveLength(7);
    expect(within(section).getByText(/DPI button: normal mode/)).toBeInTheDocument();
  });

  it("explains the button's timing and driver mode in the editor", async () => {
    const { user } = await renderDocked();
    await user.click(btn("Edit DPI button (hold)"));
    const note = screen.getByRole("note", { name: "About the DPI button" });
    expect(note).toHaveTextContent(DPI_TIMING_NOTE);
    expect(note).toHaveTextContent(DRIVER_MODE_NOTE);
    expect(screen.getByRole("radio", { name: "Gesture" })).toBeEnabled();
    await user.click(btn("Cancel"));

    // DPI click is a pulse on release: no gestures.
    await user.click(btn("Edit DPI button (click)"));
    expect(screen.getByRole("note", { name: "About the DPI button" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Gesture" })).toBeDisabled();
    expect(screen.getByText(/cannot be a gesture button. Use DPI hold/)).toBeInTheDocument();
    await user.click(btn("Cancel"));

    // Ordinary buttons show no DPI notes.
    await user.click(btn("Edit Wheel click"));
    expect(screen.queryByRole("note", { name: "About the DPI button" })).toBeNull();
  });

  it("shows driver mode while a profile uses the DPI button", async () => {
    const { section, api, user } = await renderDocked();
    await user.click(btn("Edit DPI button (hold)"));
    await user.click(screen.getByRole("radio", { name: "Gesture" }));
    await user.click(btn("Done"));
    await user.click(btn("Save and apply"));
    expect(await within(section).findByText(/DPI button: driver mode/)).toBeInTheDocument();
    expect((await api.deviceRemapState(MOCK_IDS.dockedMouse)).driverMode).toBe(true);

    await user.click(btn("Stop remapping"));
    expect(await within(section).findByText(/DPI button: normal mode/)).toBeInTheDocument();
    expect((await api.deviceRemapState(MOCK_IDS.dockedMouse)).driverMode).toBe(false);
  });

  it("offers Re-apply when the applied preset is stale", async () => {
    const { section, api, store, user } = await renderDocked();
    await user.click(btn("Save and apply"));
    await within(section).findByText(/is applied/);
    expect(within(section).queryByText(/applied profile is out of date/)).toBeNull();

    api.controls.setPresetStale(true);
    act(() => store.invalidateRemap());
    expect(await within(section).findByText(/applied profile is out of date/)).toBeVisible();
    const results = await axe(section, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);

    await user.click(btn("Re-apply"));
    expect(await within(section).findByText(/is applied again/)).toBeInTheDocument();
    expect(within(section).queryByText(/applied profile is out of date/)).toBeNull();
    expect((await api.deviceRemapState(MOCK_IDS.dockedMouse)).presetStale).toBe(false);
  });

  it("shows the backend's note when TuxRazer cannot cycle DPI", async () => {
    const api = createMockApi();
    const base = api.deviceRemapState.bind(api);
    api.deviceRemapState = async (id) => ({
      ...(await base(id)),
      driverMode: true,
      dpiCycleNote: "TuxRazer cannot read the DPI button from /dev/hidraw5.",
    });
    const store = new AppStore(api);
    await store.load();
    renderWithStore(<Selected id={MOCK_IDS.dockedMouse} />, store);
    await openTab("Buttons");
    const section = await screen.findByRole("region", { name: "Buttons" });
    expect(await within(section).findByText(/cannot read the DPI button/)).toBeInTheDocument();
  });
});
