// SPDX-License-Identifier: GPL-3.0-or-later
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { TuxApiError } from "../api/errors";
import { MOCK_IDS, createMockApi, type MockApi } from "../api/mock";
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
    // The logo follows All LEDs by default; its own controls appear once off.
    const follow = within(card("Lighting: Logo")).getByRole("switch", {
      name: "Same as All LEDs",
    });
    expect(follow).toBeChecked();
    expect(within(card("Lighting: Logo")).queryByRole("combobox")).toBeNull();
    fireEvent.click(follow);
    await waitFor(() => expect(follow).toBeEnabled());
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
          lightingPrefs: { zones: [] },
          zoneErrors: {},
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

  const effectOf = async (api: MockApi, zone: string) =>
    (await api.deviceState(MOCK_IDS.mouse)).lighting.find((z) => z.zone === zone)?.effect;
  const physicalOf = (api: MockApi, zone: string) =>
    api.controls.physicalLighting(MOCK_IDS.mouse).find((z) => z.zone === zone);

  async function applyMainStatic(user: ReturnType<typeof userEvent.setup>) {
    const all = card("Lighting: All LEDs");
    await user.selectOptions(within(all).getByRole("combobox", { name: "Effect" }), "static");
    await user.click(within(all).getByRole("button", { name: "Apply" }));
    expect(await within(all).findByText("Applied", { selector: ".badge" })).toBeVisible();
  }

  async function makeLogoCustom(user: ReturnType<typeof userEvent.setup>) {
    const logo = card("Lighting: Logo");
    const follow = within(logo).getByRole("switch", { name: "Same as All LEDs" });
    await user.click(follow);
    await waitFor(() => expect(follow).toBeEnabled());
    expect(follow).not.toBeChecked();
    await user.selectOptions(within(logo).getByRole("combobox", { name: "Effect" }), "spectrum");
    await user.click(within(logo).getByRole("button", { name: "Apply" }));
    expect(await within(logo).findByText("Applied", { selector: ".badge" })).toBeVisible();
  }

  it("puts All LEDs first and the other zones under optional overrides", async () => {
    await renderDevice(MOCK_IDS.mouse);
    await openTab("Lighting");
    const regions = screen.getAllByRole("region").map((r) => r.getAttribute("aria-labelledby"));
    expect(regions.length).toBe(2);
    const all = card("Lighting: All LEDs");
    expect(all).toHaveClass("card-primary");
    const group = screen.getByRole("group", { name: "Zone overrides" });
    expect(within(group).getByRole("region", { name: "Lighting: Logo" })).toBeVisible();
    expect(within(group).queryByRole("region", { name: "Lighting: All LEDs" })).toBeNull();
    expect(all.compareDocumentPosition(group) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("shows a following zone with the All LEDs effect after a main apply, with no note", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.mouse);
    const spy = vi.spyOn(api, "applySetting");
    await openTab("Lighting");
    const logo = card("Lighting: Logo");
    await applyMainStatic(user);

    expect(within(logo).queryByText(note)).toBeNull();
    expect(within(logo).queryByRole("note")).toBeNull();
    expect(logo).toHaveTextContent("Shows the All LEDs lighting (currently Static)");
    // Only the one write the user asked for.
    expect(spy).toHaveBeenCalledTimes(1);
    // The mock mirrors the hardware: the logo LED follows main, the report does not.
    expect(await effectOf(api, "logo")).toBeNull();
    expect(physicalOf(api, "logo")?.effect?.kind).toBe("static");
  });

  it("re-applies a custom zone's own settings after every main write", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.mouse);
    await openTab("Lighting");
    await makeLogoCustom(user);
    const spy = vi.spyOn(api, "applySetting");
    await applyMainStatic(user);

    // All LEDs first, then the logo's own effect and brightness.
    await waitFor(() => expect(spy).toHaveBeenCalledTimes(3));
    expect(spy.mock.calls.map(([, c]) => c)).toEqual([
      expect.objectContaining({ kind: "effect", zone: "main" }),
      { kind: "effect", zone: "logo", effect: { kind: "spectrum" } },
      { kind: "brightness", zone: "logo", value: 60 },
    ]);
    expect(physicalOf(api, "logo")?.effect).toEqual({ kind: "spectrum" });
    expect(physicalOf(api, "main")?.effect?.kind).toBe("static");
    const logo = card("Lighting: Logo");
    expect(within(logo).queryByText(note)).toBeNull();
    expect(within(logo).getByRole("combobox", { name: "Effect" })).toHaveValue("spectrum");

    // A brightness-only main write re-applies it too.
    spy.mockClear();
    const all = card("Lighting: All LEDs");
    fireEvent.change(within(all).getByRole("slider", { name: "Brightness" }), {
      target: { value: "30" },
    });
    await user.click(within(all).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(spy).toHaveBeenCalledTimes(3));
    expect(spy.mock.calls[0]?.[1]).toEqual({ kind: "brightness", zone: "main", value: 30 });
    expect(physicalOf(api, "logo")?.brightness).toBe(60);
  });

  it("shows an error on the zone when re-applying fails, and keeps the note", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.mouse);
    await openTab("Lighting");
    await makeLogoCustom(user);
    const real = api.applySetting.bind(api);
    vi.spyOn(api, "applySetting").mockImplementation((id, change) =>
      change.kind === "effect" && change.zone === "logo"
        ? Promise.reject(new TuxApiError("timeout", "The device did not answer."))
        : real(id, change),
    );
    await applyMainStatic(user);
    const logo = card("Lighting: Logo");
    expect(await within(logo).findByRole("alert")).toHaveTextContent(
      "The logo's own lighting was not applied.",
    );
    expect(within(logo).getByRole("note")).toHaveTextContent(note);
    // The All LEDs write itself succeeded.
    expect(within(card("Lighting: All LEDs")).queryByRole("alert")).toBeNull();
  });

  it("stores the choice locally and restores it without writing to the device", async () => {
    const user = userEvent.setup();
    const api = createMockApi();
    await renderDevice(MOCK_IDS.mouse, api);
    await openTab("Lighting");
    await makeLogoCustom(user);
    expect(await api.lightingPrefs(MOCK_IDS.mouse)).toEqual({
      zones: [{ zone: "logo", followMain: false, effect: { kind: "spectrum" }, brightness: 60 }],
    });

    cleanup();
    const spy = vi.spyOn(api, "applySetting");
    await renderDevice(MOCK_IDS.mouse, api);
    await openTab("Lighting");
    const follow = within(card("Lighting: Logo")).getByRole("switch", {
      name: "Same as All LEDs",
    });
    await waitFor(() => expect(follow).not.toBeChecked());
    expect(spy).not.toHaveBeenCalled();
  });

  it("turning the switch back on gives the zone the All LEDs lighting", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.mouse);
    await openTab("Lighting");
    await makeLogoCustom(user);
    const spy = vi.spyOn(api, "applySetting");
    const follow = within(card("Lighting: Logo")).getByRole("switch", {
      name: "Same as All LEDs",
    });
    await user.click(follow);
    await waitFor(() => expect(follow).toBeEnabled());
    expect(follow).toBeChecked();
    expect(spy.mock.calls.map(([, c]) => c)).toEqual([
      { kind: "effect", zone: "logo", effect: { kind: "spectrum" } },
      { kind: "brightness", zone: "logo", value: 80 },
    ]);
    expect(within(card("Lighting: Logo")).queryByRole("combobox")).toBeNull();
    // The own settings are kept for next time.
    expect((await api.lightingPrefs(MOCK_IDS.mouse)).zones[0]).toMatchObject({
      followMain: true,
      effect: { kind: "spectrum" },
    });
  });
});
