// SPDX-License-Identifier: GPL-3.0-or-later
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { axe } from "vitest-axe";
import { describe, expect, it } from "vitest";
import { MOCK_IDS, createMockApi } from "./api/mock";
import { openTab, renderApp } from "./test/utils";

async function noAxeViolations(container: Element) {
  // color-contrast needs real layout; jsdom cannot compute it.
  const results = await axe(container, { rules: { "color-contrast": { enabled: false } } });
  expect(results.violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
}

describe("App states", () => {
  it("shows the loading skeleton, then the first device", async () => {
    renderApp();
    expect(screen.getByRole("status", { name: "Loading devices" })).toBeInTheDocument();
    expect(await screen.findByRole("heading", { level: 1, name: /Huntsman/ })).toBeInTheDocument();
  });

  it("shows the backend-down banner with retry and diagnostics link", async () => {
    const user = userEvent.setup();
    const api = createMockApi();
    api.controls.setDaemonDown(true);
    renderApp(api);
    const banner = await screen.findByRole("alert");
    expect(banner).toHaveTextContent("OpenRazer backend unavailable");
    expect(screen.getByText("Waiting for the backend")).toBeInTheDocument();

    api.controls.setDaemonDown(false);
    await user.click(within(banner).getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(screen.queryByText(/backend unavailable/)).toBeNull());

    act(() => api.controls.setDaemonDown(true));
    const again = await screen.findByRole("alert");
    await user.click(within(again).getByRole("button", { name: "Open diagnostics" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Diagnostics" }),
    ).toBeInTheDocument();
  });

  it("recovers automatically on backendUp", async () => {
    const api = createMockApi();
    renderApp(api);
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    act(() => api.controls.setDaemonDown(true));
    expect(await screen.findByRole("alert")).toHaveTextContent("backend unavailable");
    act(() => api.controls.setDaemonDown(false));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  });

  it("shows a permission-denied message", async () => {
    const api = createMockApi();
    api.controls.setPermissionDenied(true);
    renderApp(api);
    expect(await screen.findByRole("heading", { name: /Permission denied/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Show how to fix" })).toBeInTheDocument();
  });

  it("shows the empty state when no device is connected", async () => {
    const api = createMockApi();
    for (const id of Object.values(MOCK_IDS)) api.controls.disconnect(id);
    renderApp(api);
    expect(await screen.findByText("No devices found")).toBeInTheDocument();
  });

  it("navigates with the sidebar and marks the current page", async () => {
    const user = userEvent.setup();
    renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    const nav = screen.getByRole("navigation", { name: "Main" });
    await user.click(within(nav).getByRole("button", { name: "Profiles" }));
    expect(within(nav).getByRole("button", { name: "Profiles" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(screen.getByRole("heading", { level: 1, name: "Profiles" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Cobra HyperSpeed.*wireless receiver/ }));
    expect(screen.getByRole("heading", { level: 1, name: /Cobra/ })).toBeInTheDocument();
    expect(screen.getByLabelText("Battery 72%")).toBeInTheDocument();
  });
});

describe("layout and device tabs", () => {
  it("shows the identity and sections in the top bar, and the daemon state in the sidebar", async () => {
    const api = createMockApi();
    renderApp(api);
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    const banner = screen.getAllByRole("banner")[0] as HTMLElement;
    expect(banner).toHaveTextContent("TuxRazer");
    const nav = within(banner).getByRole("navigation", { name: "Main" });
    expect(
      within(nav)
        .getAllByRole("button")
        .map((b) => b.textContent.trim()),
    ).toEqual(["Devices", "Profiles", "Diagnostics"]);
    const sidebar = screen.getByRole("complementary");
    expect(sidebar).toHaveTextContent("Simulated backend active");
    act(() => api.controls.setDaemonDown(true));
    await waitFor(() => expect(sidebar).toHaveTextContent("Simulated backend unavailable"));
  });

  it("keeps the chosen tab when switching to a device that has it", async () => {
    const user = userEvent.setup();
    renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    expect(screen.getByRole("tab", { name: "Performance" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    await openTab("Lighting");
    await user.click(screen.getByRole("button", { name: /Cobra HyperSpeed.*wireless receiver/ }));
    await screen.findByRole("heading", { level: 1, name: /Cobra/ });
    expect(screen.getByRole("tab", { name: "Lighting" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("region", { name: "Lighting: All LEDs" })).toBeVisible();

    await openTab("Buttons");
    expect(await screen.findByRole("region", { name: "Buttons" })).toBeVisible();
    // The dock has no Performance controls; Buttons there points at the docked mouse.
    await user.click(screen.getByRole("button", { name: /^Mouse Dock Pro/ }));
    await screen.findByRole("heading", { level: 1, name: /Mouse Dock Pro/ });
    expect(screen.queryByRole("tab", { name: "Performance" })).toBeNull();
    expect(screen.getByRole("tab", { name: "Buttons" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("region", { name: "Buttons" })).toHaveTextContent(
      "Buttons are remapped on Cobra HyperSpeed",
    );
  });

  it("drops the Buttons tab while the device is disconnected", async () => {
    const user = userEvent.setup();
    const { api } = renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    await user.click(screen.getByRole("button", { name: /Cobra HyperSpeed.*wireless receiver/ }));
    await openTab("Buttons");
    act(() => api.controls.disconnect(MOCK_IDS.mouse));
    expect(await screen.findByText("Device disconnected")).toBeInTheDocument();
    expect(screen.queryByRole("tab", { name: "Buttons" })).toBeNull();
    expect(screen.getByRole("tab", { name: "Performance" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });
});

describe("accessibility (axe)", () => {
  it("devices view", async () => {
    const user = userEvent.setup();
    const { container } = renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    await user.click(screen.getByRole("button", { name: /Cobra HyperSpeed.*wireless receiver/ }));
    await screen.findByRole("region", { name: "Battery" });
    await noAxeViolations(container);
  });

  it("device lighting and buttons tabs", async () => {
    const user = userEvent.setup();
    const { container } = renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    await user.click(screen.getByRole("button", { name: /Cobra HyperSpeed.*wireless receiver/ }));
    await openTab("Lighting");
    await noAxeViolations(container);
    // The logo override with its own controls shown.
    const follow = screen.getByRole("switch", { name: "Same as All LEDs" });
    await user.click(follow);
    await waitFor(() => expect(follow).toBeEnabled());
    await noAxeViolations(container);
    await openTab("Buttons");
    await screen.findByRole("list", { name: "Buttons" });
    await noAxeViolations(container);
  });

  it("profiles view", async () => {
    const user = userEvent.setup();
    const { container } = renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    await user.click(screen.getByRole("button", { name: "Profiles" }));
    await screen.findByRole("heading", { name: "Night (mock)" });
    await noAxeViolations(container);
  });

  it("diagnostics view", async () => {
    const user = userEvent.setup();
    const { container } = renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    await user.click(screen.getByRole("button", { name: "Diagnostics" }));
    await screen.findByText(/passed/);
    await noAxeViolations(container);
  });

  it("backend-down state", async () => {
    const api = createMockApi();
    api.controls.setDaemonDown(true);
    const { container } = renderApp(api);
    await screen.findByRole("alert");
    await noAxeViolations(container);
  });
});
