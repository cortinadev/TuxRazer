// SPDX-License-Identifier: GPL-3.0-or-later
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { axe } from "vitest-axe";
import { TabPanel, Tabs } from "./Tabs";

const ITEMS = [
  { id: "a", label: "Alpha" },
  { id: "b", label: "Beta" },
  { id: "c", label: "Gamma" },
] as const;
type Id = (typeof ITEMS)[number]["id"];

function Harness() {
  const [value, setValue] = useState<Id>("a");
  return (
    <>
      <button type="button">before</button>
      <Tabs label="Sections" idBase="t" items={ITEMS} value={value} onChange={setValue} />
      {ITEMS.map((t) => (
        <TabPanel key={t.id} idBase="t" id={t.id} active={value === t.id}>
          <p>{t.label} content</p>
        </TabPanel>
      ))}
    </>
  );
}

describe("Tabs", () => {
  it("links tabs to panels and shows only the selected panel", () => {
    render(<Harness />);
    expect(screen.getByRole("tablist", { name: "Sections" })).toBeInTheDocument();
    const alpha = screen.getByRole("tab", { name: "Alpha" });
    expect(alpha).toHaveAttribute("aria-selected", "true");
    const panel = screen.getByRole("tabpanel", { name: "Alpha" });
    expect(alpha).toHaveAttribute("aria-controls", panel.id);
    expect(panel).toHaveTextContent("Alpha content");
    expect(screen.queryByText("Beta content")).not.toBeVisible();
  });

  it("keeps only the selected tab in the Tab order and moves with arrows, Home and End", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByRole("button", { name: "before" }));
    await user.tab();
    expect(screen.getByRole("tab", { name: "Alpha" })).toHaveFocus();
    expect(screen.getByRole("tab", { name: "Beta" })).toHaveAttribute("tabindex", "-1");

    await user.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Beta" })).toHaveFocus();
    expect(screen.getByRole("tab", { name: "Beta" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText("Beta content")).toBeVisible();

    await user.keyboard("{End}");
    expect(screen.getByRole("tab", { name: "Gamma" })).toHaveFocus();
    await user.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Alpha" })).toHaveFocus();
    await user.keyboard("{ArrowLeft}");
    expect(screen.getByRole("tab", { name: "Gamma" })).toHaveFocus();
    await user.keyboard("{Home}");
    expect(screen.getByRole("tab", { name: "Alpha" })).toHaveAttribute("aria-selected", "true");
  });

  it("has no axe violations", async () => {
    const { container } = render(<Harness />);
    const results = await axe(container);
    expect(results.violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
  });
});
