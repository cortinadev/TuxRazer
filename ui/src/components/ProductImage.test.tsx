// SPDX-License-Identifier: GPL-3.0-or-later
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { axe } from "vitest-axe";
import { MOCK_IDS, MOCK_IMAGE_URL, createMockApi, type MockApi } from "../api/mock";
import { AppStore } from "../store/appStore";
import { useAppState } from "../store/context";
import { openTab, renderWithStore } from "../test/utils";
import { DiagnosticsView } from "../views/DiagnosticsView";
import { DeviceDetail } from "./DeviceDetail";
import { IMAGE_PROMPT_TEXT } from "./ProductImage";

function Selected({ id }: { id: string }) {
  const entry = useAppState().devices.find((d) => d.device.id === id);
  return entry ? <DeviceDetail entry={entry} /> : null;
}

async function renderDevice(id: string, api: MockApi = createMockApi()) {
  const store = new AppStore(api);
  api.onDeviceEvent((e) => act(() => store.handleEvent(e)));
  await store.load();
  const utils = renderWithStore(<Selected id={id} />, store);
  return { api, store, user: userEvent.setup(), ...utils };
}

const violations = async (el: HTMLElement) =>
  (await axe(el, { rules: { "color-contrast": { enabled: false } } })).violations.map((v) => v.id);
const prompt = () => screen.queryByRole("complementary", { name: "Product images" });
const heroPhoto = (container: HTMLElement) => container.querySelector(".device-photo");
const diagramPhoto = (container: HTMLElement) => container.querySelector(".mouse-diagram-photo");

describe("product images", () => {
  it("are off by default: the prompt shows, nothing is downloaded, line-art stays", async () => {
    const { api, container } = await renderDevice(MOCK_IDS.mouse);
    expect(await screen.findByText(IMAGE_PROMPT_TEXT)).toBeVisible();
    expect(heroPhoto(container)).toBeNull();
    expect(container.querySelector(".device-hero .device-art")).not.toBeNull();
    expect(api.controls.imageDownloads).toBe(0);
    expect(await violations(container)).toEqual([]);
  });

  it("Not now hides the prompt for good, still without downloading", async () => {
    const { api, user, container, unmount } = await renderDevice(MOCK_IDS.mouse);
    await user.click(await screen.findByRole("button", { name: "Not now" }));
    await waitFor(() => expect(prompt()).toBeNull());
    expect(heroPhoto(container)).toBeNull();
    expect(await api.imagePrefs()).toEqual({ enabled: false, asked: true });
    unmount();
    await renderDevice(MOCK_IDS.dockedMouse, api);
    await screen.findByRole("tab", { name: "Buttons" });
    expect(prompt()).toBeNull();
    expect(api.controls.imageDownloads).toBe(0);
  });

  it("Show puts the photo in the header and the calibrated Buttons diagram", async () => {
    const { api, user, container } = await renderDevice(MOCK_IDS.mouse);
    await user.click(await screen.findByRole("button", { name: "Show" }));
    await waitFor(() => expect(heroPhoto(container)).not.toBeNull());
    expect(prompt()).toBeNull();
    expect(heroPhoto(container)).toHaveAttribute("alt", "");
    expect(api.controls.imageDownloads).toBe(1);

    await openTab("Buttons");
    await screen.findByRole("list", { name: "Buttons" });
    await waitFor(() => expect(diagramPhoto(container)).not.toBeNull());
    // Every Cobra button keeps its callout and gets a leader to the photo.
    expect(container.querySelectorAll(".leader")).toHaveLength(5);
    expect(await violations(container)).toEqual([]);
  });

  it("puts the photo in the Lighting tab and tints each calibrated zone", async () => {
    const api = createMockApi({ imagePrefs: { enabled: true, asked: true } });
    await api.applySetting(MOCK_IDS.mouse, {
      kind: "effect",
      zone: "logo",
      effect: { kind: "static", color: { r: 255, g: 0, b: 0 } },
    });
    const { container } = await renderDevice(MOCK_IDS.mouse, api);
    await openTab("Lighting");
    await waitFor(() => expect(container.querySelector(".lighting-photo image")).not.toBeNull());
    expect(container.querySelector(".lighting-art .art-body")).toBeNull();
    const logo = container.querySelector('.lighting-photo-zone[data-zone="logo"] path');
    expect(logo).toHaveAttribute("fill", "#ff0000");
    // Spectrum on All LEDs has no single color, and main is not calibrated on
    // the placeholder: no overlay.
    expect(container.querySelector('[data-zone="main"]')).toBeNull();
    expect(await violations(container)).toEqual([]);
  });

  it("dims a zone that is off on the Lighting photo", async () => {
    const api = createMockApi({ imagePrefs: { enabled: true, asked: true } });
    await api.applySetting(MOCK_IDS.mouse, {
      kind: "effect",
      zone: "logo",
      effect: { kind: "none" },
    });
    const { container } = await renderDevice(MOCK_IDS.mouse, api);
    await openTab("Lighting");
    await waitFor(() =>
      expect(container.querySelector('.lighting-photo-zone[data-zone="logo"]')).not.toBeNull(),
    );
    const paths = container.querySelectorAll('.lighting-photo-zone[data-zone="logo"] path');
    expect(paths).toHaveLength(1);
    expect(paths[0]).toHaveAttribute("fill", "#0c0e0f");
  });

  it("keeps line-art in the Lighting tab while images are off", async () => {
    const { container } = await renderDevice(MOCK_IDS.mouse);
    await openTab("Lighting");
    expect(container.querySelector(".lighting-art .device-art")).not.toBeNull();
    expect(container.querySelector(".lighting-photo")).toBeNull();
  });

  it("an uncalibrated photo shows in the header only", async () => {
    const api = createMockApi({ imagePrefs: { enabled: true, asked: true } });
    const base = api.deviceImage.bind(api);
    api.deviceImage = async (id) => {
      const img = await base(id);
      return img && { ...img, url: "https://dl.razerzone.com/src/0000/uncalibrated.png" };
    };
    const { container } = await renderDevice(MOCK_IDS.mouse, api);
    await waitFor(() => expect(heroPhoto(container)).not.toBeNull());
    expect(prompt()).toBeNull();
    await openTab("Buttons");
    await screen.findByRole("list", { name: "Buttons" });
    expect(diagramPhoto(container)).toBeNull();
    expect(container.querySelector(".mouse-diagram-art .art-body")).not.toBeNull();
  });

  it("devices without an image get no prompt", async () => {
    const { container } = await renderDevice(MOCK_IDS.keyboard);
    await screen.findByRole("tab", { name: "Buttons" });
    expect(prompt()).toBeNull();
    expect(heroPhoto(container)).toBeNull();
  });

  it("can be turned on and off in Diagnostics", async () => {
    const api = createMockApi();
    const store = new AppStore(api);
    const user = userEvent.setup();
    renderWithStore(<DiagnosticsView />, store);
    const section = await screen.findByRole("region", { name: "Product images" });
    const toggle = within(section).getByRole("checkbox", { name: /Show product images/ });
    await waitFor(() => expect(toggle).toBeEnabled());
    expect(toggle).not.toBeChecked();
    expect(section).toHaveTextContent("dl.razerzone.com");
    await user.click(toggle);
    await waitFor(() => expect(toggle).toBeChecked());
    expect(await api.imagePrefs()).toEqual({ enabled: true, asked: true });
    await user.click(toggle);
    await waitFor(() => expect(toggle).not.toBeChecked());
    expect(api.controls.imageDownloads).toBe(0);
  });
});

describe("mock deviceImage", () => {
  it("reports the placeholder for mice only, with src only while enabled", async () => {
    const api = createMockApi();
    expect(await api.deviceImage(MOCK_IDS.keyboard)).toBeNull();
    expect(await api.deviceImage(MOCK_IDS.mouse)).toEqual({ url: MOCK_IMAGE_URL, src: null });
    await api.setImagePrefs(true);
    const img = await api.deviceImage(MOCK_IDS.dockedMouse);
    expect(img?.url).toBe(MOCK_IMAGE_URL);
    expect(img?.src).toBeTruthy();
    expect(api.controls.imageDownloads).toBe(1);
  });
});
