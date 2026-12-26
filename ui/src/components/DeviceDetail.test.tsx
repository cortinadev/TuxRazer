// SPDX-License-Identifier: GPL-3.0-or-later
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { MOCK_IDS, createMockApi } from "../api/mock";
import type { Device } from "../bindings/Device";
import { AppStore } from "../store/appStore";
import { useAppState } from "../store/context";
import { openTab, renderWithStore } from "../test/utils";
import { DeviceDetail } from "./DeviceDetail";

function Selected({ id }: { id: string }) {
  const entry = useAppState().devices.find((d) => d.device.id === id);
  return entry ? <DeviceDetail entry={entry} /> : null;
}

async function renderDevice(id: string, api = createMockApi()) {
  const store = new AppStore(api);
  api.onDeviceEvent((e) => act(() => store.handleEvent(e)));
  await store.load();
  const utils = renderWithStore(<Selected id={id} />, store);
  return { api, store, ...utils };
}

const card = (name: string | RegExp) => screen.getByRole("region", { name });
const tabNames = () => screen.queryAllByRole("tab").map((t) => t.textContent);

describe("capability-driven rendering", () => {
  it("shows only polling + lighting for the keyboard", async () => {
    await renderDevice(MOCK_IDS.keyboard);
    await screen.findByRole("tab", { name: "Buttons" });
    expect(tabNames()).toEqual(["Performance", "Lighting", "Buttons"]);
    expect(card("Polling rate")).toBeInTheDocument();
    await openTab("Lighting");
    expect(card("Lighting")).toBeInTheDocument();
    await openTab("Performance");
    expect(screen.queryByRole("region", { name: /DPI/ })).toBeNull();
    expect(screen.queryByRole("region", { name: "Battery" })).toBeNull();
    expect(screen.queryByRole("region", { name: "Power" })).toBeNull();
  });

  it("shows only lighting for the dock", async () => {
    await renderDevice(MOCK_IDS.dock);
    // No performance controls: the Performance tab is hidden and Lighting is first.
    expect(tabNames()).toEqual(["Lighting", "Buttons"]);
    expect(card("Lighting")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Polling rate" })).toBeNull();
    expect(screen.queryByRole("region", { name: /DPI/ })).toBeNull();
  });

  it("shows every card the mouse supports, with stages and logo zone", async () => {
    await renderDevice(MOCK_IDS.mouse);
    expect(card("Sensitivity (DPI)")).toBeInTheDocument();
    expect(card("Polling rate")).toBeInTheDocument();
    expect(card("Battery")).toHaveTextContent("72%");
    expect(card("Power")).toBeInTheDocument();
    expect(
      within(card("Sensitivity (DPI)")).getByRole("group", { name: /Active DPI stage/ }),
    ).toBeInTheDocument();
    await openTab("Lighting");
    expect(card("Lighting: All LEDs")).toBeInTheDocument();
    expect(card("Lighting: Logo")).toBeInTheDocument();
    // Logo effect is unreadable in the mock: shown as unknown, not guessed.
    expect(within(card("Lighting: Logo")).getByRole("combobox", { name: "Effect" })).toHaveValue(
      "",
    );
    // Only the effects the zone reports.
    const options = within(card("Lighting: Logo"))
      .getAllByRole("option")
      .map((o) => o.textContent);
    expect(options).not.toContain("Reactive");
  });

  it("renders an unsupported notice when nothing is configurable", () => {
    const api = createMockApi();
    const store = new AppStore(api);
    const device: Device = {
      id: "x",
      name: "Webcam (mock)",
      kind: "unknown",
      vidPid: null,
      firmware: null,
      backend: "mock",
      connection: "unknown",
      parentId: null,
      capabilities: {
        dpi: null,
        pollRates: [],
        battery: false,
        chargingStatus: false,
        idleTime: null,
        lowBatteryThreshold: null,
        lighting: [],
      },
    };
    renderWithStore(
      <DeviceDetail
        entry={{
          device,
          connected: true,
          state: null,
          stateError: null,
          loadingState: false,
          staleZones: [],
        }}
      />,
      store,
    );
    expect(screen.getByText("Not configurable yet")).toBeInTheDocument();
  });
});

describe("apply flow", () => {
  it("does not write while editing; writes once on Apply", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.mouse);
    const spy = vi.spyOn(api, "applySetting");
    const dpi = card("Sensitivity (DPI)");
    const slider = within(dpi).getByRole("slider", { name: "DPI" });
    for (const v of ["2000", "2400", "3200"]) fireEvent.change(slider, { target: { value: v } });
    expect(spy).not.toHaveBeenCalled();
    expect(within(dpi).getByRole("status")).toHaveTextContent("Pending");
    await user.click(within(dpi).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(within(dpi).getByRole("status")).toHaveTextContent("Applied"));
    expect(spy).toHaveBeenCalledTimes(1);
    expect(spy).toHaveBeenCalledWith(MOCK_IDS.mouse, { kind: "dpi", dpi: { x: 3200, y: 3200 } });
    expect((await api.deviceState(MOCK_IDS.mouse)).dpi).toEqual({ x: 3200, y: 3200 });
  });

  it("clamps typed DPI to the device range", async () => {
    const user = userEvent.setup();
    await renderDevice(MOCK_IDS.mouse);
    const dpi = card("Sensitivity (DPI)");
    const input = within(dpi).getByRole("textbox", { name: /DPI value/ });
    await user.clear(input);
    await user.type(input, "99999");
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(within(dpi).getByText(/Maximum is 26000/)).toBeInTheDocument();
    await user.tab();
    expect(input).toHaveValue("26000");
  });

  it("applies a polling rate", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.keyboard);
    const poll = card("Polling rate");
    await user.click(within(poll).getByRole("radio", { name: "8 kHz" }));
    await user.click(within(poll).getByRole("button", { name: "Apply" }));
    await waitFor(async () =>
      expect((await api.deviceState(MOCK_IDS.keyboard)).pollRate).toBe(8000),
    );
    expect(within(poll).getByRole("radio", { name: "8 kHz" })).toBeChecked();
  });

  it("shows the error inline and reverts to the re-read state", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.keyboard);
    api.controls.failNextWrite("timeout");
    const poll = card("Polling rate");
    await user.click(within(poll).getByRole("radio", { name: "125 Hz" }));
    await user.click(within(poll).getByRole("button", { name: "Apply" }));
    const alert = await within(poll).findByRole("alert");
    expect(alert).toHaveTextContent("The device did not acknowledge the command.");
    expect(alert).not.toHaveTextContent(/disconnect/i);
    expect(within(poll).getByRole("radio", { name: "1 kHz" })).toBeChecked();
    expect(within(poll).getByRole("status")).toHaveTextContent("Not applied");
    // A timeout is not a disconnect: the device stays usable.
    expect(screen.queryByText("Device disconnected")).toBeNull();
  });

  it("keeps the disconnect copy for a real disconnect", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.keyboard);
    api.controls.failNextWrite("disconnected");
    const poll = card("Polling rate");
    await user.click(within(poll).getByRole("radio", { name: "125 Hz" }));
    await user.click(within(poll).getByRole("button", { name: "Apply" }));
    const alert = await within(poll).findByRole("alert");
    expect(alert).toHaveTextContent("Device disconnected");
    expect(alert).not.toHaveTextContent("did not acknowledge");
  });

  it("applies a lighting effect with its parameters", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.keyboard);
    await openTab("Lighting");
    const light = card("Lighting");
    await user.selectOptions(within(light).getByRole("combobox", { name: "Effect" }), "reactive");
    fireEvent.change(within(light).getByLabelText("Color"), { target: { value: "#ff0000" } });
    await user.click(within(light).getByRole("radio", { name: "4 (slow)" }));
    await user.click(within(light).getByRole("button", { name: "Apply" }));
    await waitFor(async () =>
      expect((await api.deviceState(MOCK_IDS.keyboard)).lighting[0]?.effect).toEqual({
        kind: "reactive",
        color: { r: 255, g: 0, b: 0 },
        speed: 4,
      }),
    );
  });

  it("shows the disconnected overlay", async () => {
    const { api } = await renderDevice(MOCK_IDS.mouse);
    act(() => api.controls.disconnect(MOCK_IDS.mouse));
    expect(await screen.findByText("Device disconnected")).toBeInTheDocument();
  });
});

describe('"main" zone on devices with other zones', () => {
  const note = /Updated by All LEDs\. The reported effect may be outdated\./;

  it('labels main "All LEDs" with a hint naming the other zones', async () => {
    await renderDevice(MOCK_IDS.mouse);
    await openTab("Lighting");
    const all = card("Lighting: All LEDs");
    expect(all).toHaveTextContent("Changes every LED on the device, including Logo.");
    expect(all).toHaveAccessibleDescription("Changes every LED on the device, including Logo.");
    expect(screen.queryByRole("region", { name: "Lighting" })).toBeNull();
    expect(within(card("Lighting: Logo")).queryByText(/every LED/)).toBeNull();
  });

  it("keeps the plain label when main is the only zone", async () => {
    await renderDevice(MOCK_IDS.keyboard);
    await openTab("Lighting");
    expect(card("Lighting")).not.toHaveTextContent(/every LED/);
    expect(screen.queryByRole("region", { name: /All LEDs/ })).toBeNull();
  });

  it("flags other zones after a main apply and clears the flag on a logo apply", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.mouse);
    const spy = vi.spyOn(api, "applySetting");
    await openTab("Lighting");
    const all = card("Lighting: All LEDs");
    const logo = card("Lighting: Logo");
    expect(within(logo).queryByText(note)).toBeNull();

    await user.selectOptions(within(all).getByRole("combobox", { name: "Effect" }), "static");
    await user.click(within(all).getByRole("button", { name: "Apply" }));
    expect(await within(all).findByText("Applied", { selector: ".badge" })).toBeVisible();

    expect(within(logo).getByRole("note")).toHaveTextContent(note);
    expect(within(all).queryByText(note)).toBeNull();
    // Only the one write the user asked for: nothing extra sent to the logo.
    expect(spy).toHaveBeenCalledTimes(1);
    // The mock mirrors the hardware: the logo LED follows main, the report does not.
    const reported = (await api.deviceState(MOCK_IDS.mouse)).lighting.find(
      (z) => z.zone === "logo",
    );
    const physical = api.controls.physicalLighting(MOCK_IDS.mouse).find((z) => z.zone === "logo");
    expect(reported?.effect).toBeNull();
    expect(physical?.effect?.kind).toBe("static");

    await user.selectOptions(within(logo).getByRole("combobox", { name: "Effect" }), "spectrum");
    await user.click(within(logo).getByRole("button", { name: "Apply" }));
    expect(await within(logo).findByText("Applied", { selector: ".badge" })).toBeVisible();
    expect(within(logo).queryByText(note)).toBeNull();
  });

  it("clears the flag when a refresh reports a different value for the zone", async () => {
    const user = userEvent.setup();
    const { api, store } = await renderDevice(MOCK_IDS.mouse);
    await openTab("Lighting");
    const all = card("Lighting: All LEDs");
    const logo = card("Lighting: Logo");
    await user.selectOptions(within(all).getByRole("combobox", { name: "Effect" }), "static");
    await user.click(within(all).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(within(logo).getByRole("note")).toHaveTextContent(note));

    // Same reported value: the flag stays.
    await act(() => store.refreshDevice(MOCK_IDS.mouse));
    expect(within(logo).getByRole("note")).toHaveTextContent(note);

    // The daemon now reports something else for the logo (e.g. changed elsewhere).
    const state = await api.deviceState(MOCK_IDS.mouse);
    const lighting = state.lighting.map((z) =>
      z.zone === "logo" ? { ...z, effect: { kind: "spectrum" as const } } : z,
    );
    act(() =>
      store.handleEvent({
        kind: "stateChanged",
        id: MOCK_IDS.mouse,
        state: { ...state, lighting },
      }),
    );
    expect(within(logo).queryByText(note)).toBeNull();
  });
});
