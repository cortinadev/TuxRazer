// SPDX-License-Identifier: GPL-3.0-or-later
import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { MouseArt } from "./DeviceArt";

function litCount(container: HTMLElement): number {
  return container.querySelectorAll(".art-lit").length;
}

describe("MouseArt lighting", () => {
  it("does not light a wheel the device has no zone for", () => {
    // A Cobra-like mouse: main ("All LEDs") and logo, no scroll zone.
    const { container } = render(<MouseArt zoneColors={{ main: "#00ff00", logo: "#00ff00" }} />);
    const wheel = container.querySelector("rect");
    expect(wheel?.getAttribute("class")).toBe("art-part");
    expect(litCount(container)).toBe(2); // underglow + logo
  });

  it("lights the wheel only when a scroll zone is reported", () => {
    const { container } = render(<MouseArt zoneColors={{ main: "#00ff00", scroll: "#ff0000" }} />);
    const wheel = container.querySelector("rect");
    expect(wheel?.getAttribute("class")).toBe("art-lit");
  });
});
