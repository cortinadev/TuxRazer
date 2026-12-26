// SPDX-License-Identifier: GPL-3.0-or-later
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { axe } from "vitest-axe";
import { describe, expect, it } from "vitest";
import { MOCK_IDS, createMockApi } from "../api/mock";
import { AppStore } from "../store/appStore";
import { renderApp, renderWithStore } from "../test/utils";
import { Sidebar } from "./Sidebar";

async function renderSidebar(api = createMockApi()) {
  const store = new AppStore(api);
  api.onDeviceEvent((e) => act(() => store.handleEvent(e)));
  await store.load();
  const utils = renderWithStore(<Sidebar />, store);
  return { api, store, ...utils };
}

const deviceList = () => {
  const section = screen.getByRole("region", { name: "Your devices" });
  return within(section).getAllByRole("list")[0] as HTMLElement;
};
const topLevelNames = () =>
  within(deviceList())
    .getAllByRole("listitem")
    .filter((li) => li.parentElement === deviceList())
    .map((li) => li.querySelector(".device-item-name")?.textContent);

describe("sidebar grouping", () => {
  it("nests the docked mouse under the dock", async () => {
    await renderSidebar();
    expect(topLevelNames()).toEqual([
      "Huntsman V2 TKL (mock)",
      "Mouse Dock Pro (mock)",
      "Cobra HyperSpeed (mock)",
    ]);
    const nested = screen.getByRole("list", { name: "Connected via Mouse Dock Pro (mock)" });
    const dockItem = screen.getByRole("button", { name: /^Mouse Dock Pro/ }).closest("li");
    expect(dockItem).toContainElement(nested);
    const child = within(nested).getByRole("button", { name: /Cobra HyperSpeed/ });
    expect(child).toHaveAccessibleName(/Connected via Mouse Dock Pro \(mock\)/);
  });

  it("shows the visible name without the suffix and the full name as tooltip", async () => {
    await renderSidebar();
    const nested = screen.getByRole("list", { name: /Connected via Mouse Dock Pro/ });
    const name = within(nested).getByText("Cobra HyperSpeed (mock)");
    expect(name).toHaveAttribute("title", "Cobra HyperSpeed (Docked) (mock)");
    expect(screen.getByText("Mouse Dock Pro (mock)")).not.toHaveAttribute("title");
  });

  it("falls back to the top level when the parent is not listed", async () => {
    const api = createMockApi();
    api.controls.disconnect(MOCK_IDS.dock);
    await renderSidebar(api);
    expect(screen.queryByRole("list", { name: /Connected via/ })).toBeNull();
    expect(topLevelNames()).toEqual([
      "Huntsman V2 TKL (mock)",
      "Cobra HyperSpeed (mock)",
      "Cobra HyperSpeed (mock)",
    ]);
    // Without the dock the badge cannot name it.
    expect(
      screen.getByRole("button", { name: /Cobra HyperSpeed.*Connected via a dock/ }),
    ).toBeInTheDocument();
  });

  it("labels each connection badge and shows none for unknown", async () => {
    await renderSidebar();
    expect(screen.getByRole("button", { name: /^Huntsman/ })).toHaveAccessibleName(
      /Connected by cable/,
    );
    expect(screen.getByRole("button", { name: /^Mouse Dock Pro/ })).toHaveAccessibleName(
      /Connected by cable/,
    );
    expect(
      screen.getByRole("button", { name: /Cobra HyperSpeed.*Connected via wireless receiver/ }),
    ).toBeInTheDocument();
    const badge = screen
      .getByRole("button", { name: /^Huntsman/ })
      .querySelector(".conn-badge") as HTMLElement;
    expect(badge).toHaveAttribute("title", "Connected by cable");

    const api = createMockApi();
    const store = new AppStore(api);
    await store.load();
    const kbd = store.getState().devices.find((d) => d.device.id === MOCK_IDS.keyboard);
    if (!kbd) throw new Error("keyboard missing");
    store.handleEvent({ kind: "added", device: { ...kbd.device, connection: "unknown" } });
    const { container } = renderWithStore(<Sidebar />, store);
    const button = within(container).getByRole("button", { name: /^Huntsman/ });
    expect(button.querySelector(".conn-badge")).toBeNull();
    expect(button).not.toHaveAccessibleName(/Connected/);
  });

  it("re-nests the mouse when it is put back on the dock", async () => {
    const { api } = await renderSidebar();
    act(() => api.controls.liftFromDock(true));
    const nested = screen.getByRole("list", { name: /Connected via Mouse Dock Pro/ });
    // Kept with its last state, but marked disconnected and without a badge.
    const lifted = within(nested).getByRole("button", { name: /Cobra/ });
    expect(lifted).toHaveTextContent("Disconnected");
    expect(lifted).not.toHaveAccessibleName(/Connected via/);
    act(() => api.controls.liftFromDock(false));
    await waitFor(() =>
      expect(within(nested).getByRole("button", { name: /Cobra/ })).toHaveAccessibleName(
        /Connected via Mouse Dock Pro/,
      ),
    );
  });

  it("has no axe violations", async () => {
    const { container } = await renderSidebar();
    const results = await axe(container, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
  });
});

describe("device header connection", () => {
  it("links a docked device to its dock, and the dock back to it", async () => {
    const user = userEvent.setup();
    renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    expect(screen.getByText("Wired")).toBeInTheDocument();

    const nested = screen.getByRole("list", { name: /Connected via Mouse Dock Pro/ });
    await user.click(within(nested).getByRole("button", { name: /Cobra/ }));
    const title = await screen.findByRole("heading", { level: 1, name: "Cobra HyperSpeed (mock)" });
    expect(title).toHaveAttribute("title", "Cobra HyperSpeed (Docked) (mock)");
    const header = title.closest("header") as HTMLElement;
    expect(header).toHaveTextContent("Docked on Mouse Dock Pro (mock)");

    await user.click(within(header).getByRole("button", { name: "Mouse Dock Pro (mock)" }));
    const dockTitle = await screen.findByRole("heading", {
      level: 1,
      name: "Mouse Dock Pro (mock)",
    });
    expect(dockTitle).not.toHaveAttribute("title");
    const dockHeader = dockTitle.closest("header") as HTMLElement;
    expect(dockHeader).toHaveTextContent("Connected devices: Cobra HyperSpeed (mock)");

    await user.click(within(dockHeader).getByRole("button", { name: "Cobra HyperSpeed (mock)" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Cobra HyperSpeed (mock)" }),
    ).toHaveAttribute("title", "Cobra HyperSpeed (Docked) (mock)");
  });

  it("names wireless and drops the dock line when the mouse is lifted", async () => {
    const user = userEvent.setup();
    const { api } = renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    await user.click(screen.getByRole("button", { name: /Cobra.*wireless receiver/ }));
    const header = (
      await screen.findByRole("heading", { level: 1, name: "Cobra HyperSpeed (mock)" })
    ).closest("header") as HTMLElement;
    expect(header).toHaveTextContent("Wireless receiver");
    expect(within(header).queryByRole("button")).toBeNull();

    await user.click(screen.getByRole("button", { name: /^Mouse Dock Pro/ }));
    await screen.findByText(/Connected devices:/);
    act(() => api.controls.liftFromDock(true));
    expect(screen.queryByText(/Connected devices:/)).toBeNull();
  });
});
