// SPDX-License-Identifier: GPL-3.0-or-later
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { createMockApi } from "../api/mock";
import { renderWithStore, setup } from "../test/utils";
import { DiagnosticsView } from "./DiagnosticsView";

describe("DiagnosticsView", () => {
  it("shows checks with status, fixes and root warnings; never runs commands", async () => {
    const user = userEvent.setup();
    const api = createMockApi();
    api.controls.setPermissionDenied(true);
    api.controls.setDaemonDown(true);
    const { store } = setup(api);
    renderWithStore(<DiagnosticsView />, store);

    expect(
      await screen.findByText(/1 passed, 1 warnings, 2 failed, 1 skipped/),
    ).toBeInTheDocument();
    const plugdev = screen
      .getByRole("heading", { name: "User is in the plugdev group" })
      .closest("li");
    if (!plugdev) throw new Error("missing");
    expect(plugdev).toHaveTextContent("Fail");
    expect(plugdev).toHaveTextContent("Requires root. Run this yourself");
    expect(plugdev).toHaveTextContent('sudo gpasswd -a "$USER" plugdev');

    const daemon = screen.getByRole("heading", { name: "OpenRazer daemon running" }).closest("li");
    if (!daemon) throw new Error("missing");
    expect(daemon).not.toHaveTextContent("Requires root");

    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    await user.click(within(daemon).getByRole("button", { name: /Copy/ }));
    expect(writeText).toHaveBeenCalledWith(
      "systemctl --user enable --now openrazer-daemon.service",
    );
    expect(within(daemon).getByRole("button", { name: /Copied/ })).toBeInTheDocument();
  });
});
