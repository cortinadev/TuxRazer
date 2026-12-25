// SPDX-License-Identifier: GPL-3.0-or-later
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { MOCK_IDS, createMockApi } from "../api/mock";
import { setup, renderWithStore } from "../test/utils";
import { ProfilesView } from "./ProfilesView";

async function renderProfiles(api = createMockApi()) {
  const ctx = setup(api);
  await ctx.store.load();
  renderWithStore(<ProfilesView />, ctx.store);
  await screen.findByRole("heading", { name: "Night (mock)" });
  return ctx;
}

const item = (name: string) => {
  const h = screen.getByRole("heading", { name });
  const li = h.closest("li");
  if (!li) throw new Error("no item");
  return li;
};

describe("ProfilesView", () => {
  it("lists saved profiles", async () => {
    await renderProfiles();
    expect(screen.getByRole("heading", { name: "Desk (mock)" })).toBeInTheDocument();
  });

  it("applies a profile and shows the report", async () => {
    const user = userEvent.setup();
    await renderProfiles();
    const desk = item("Desk (mock)");
    expect(within(desk).getByRole("combobox")).toHaveValue(MOCK_IDS.mouse);
    await user.click(within(desk).getByRole("button", { name: "Apply Desk (mock)" }));
    const report = await within(desk).findByRole("status", { name: /Apply report/ });
    expect(report).toHaveTextContent("1 applied, 2 unchanged, 1 failed");
    expect(report).toHaveTextContent("Logo lighting: Static #ffffff");
    expect(within(report).getByRole("heading", { name: /Failed \(1\)/ })).toBeInTheDocument();
    expect(report).toHaveTextContent("Not supported");
  });

  it("shows an error when applying fails entirely", async () => {
    const user = userEvent.setup();
    const { api } = await renderProfiles();
    api.controls.setDaemonDown(true);
    const night = item("Night (mock)");
    await user.click(within(night).getByRole("button", { name: "Apply Night (mock)" }));
    expect(await within(night).findByRole("alert")).toHaveTextContent("Backend unavailable");
  });

  it("saves current settings as a new profile", async () => {
    const user = userEvent.setup();
    const { api } = await renderProfiles();
    const from = vi.spyOn(api, "profileFromDevice");
    const save = vi.spyOn(api, "saveProfile");
    await user.selectOptions(screen.getByLabelText("Device"), MOCK_IDS.mouse);
    await user.type(screen.getByLabelText("Profile name"), "Gaming");
    await user.click(screen.getByRole("button", { name: "Save profile" }));
    expect(await screen.findByRole("heading", { name: "Gaming" })).toBeInTheDocument();
    expect(from).toHaveBeenCalledWith(MOCK_IDS.mouse, "Gaming");
    expect(save).toHaveBeenCalledTimes(1);
  });

  it("renames a profile", async () => {
    const user = userEvent.setup();
    await renderProfiles();
    await user.click(screen.getByRole("button", { name: "Rename Night (mock)" }));
    const input = screen.getByLabelText("New name for Night (mock)");
    await user.clear(input);
    await user.type(input, "Late{Enter}");
    expect(await screen.findByRole("heading", { name: "Late" })).toBeInTheDocument();
  });

  it("deletes only after confirmation", async () => {
    const user = userEvent.setup();
    const { api } = await renderProfiles();
    await user.click(screen.getByRole("button", { name: "Delete Night (mock)" }));
    const dialog = screen.getByRole("alertdialog", { name: "Delete profile?" });
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect((await api.listProfiles()).length).toBe(2);

    await user.click(screen.getByRole("button", { name: "Delete Night (mock)" }));
    await user.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete" }),
    );
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Night (mock)" })).toBeNull());
  });
});
