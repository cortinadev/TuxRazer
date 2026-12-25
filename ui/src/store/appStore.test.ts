// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { MOCK_IDS, createMockApi } from "../api/mock";
import { AppStore } from "./appStore";

const flush = () => new Promise((r) => setTimeout(r, 0));

describe("AppStore", () => {
  it("loads devices and their states, selecting the first device", async () => {
    const store = new AppStore(createMockApi());
    await store.load();
    const s = store.getState();
    expect(s.phase).toBe("ready");
    expect(s.devices).toHaveLength(3);
    expect(s.selectedId).toBe(MOCK_IDS.keyboard);
    expect(s.devices.every((d) => d.state !== null && !d.loadingState)).toBe(true);
  });

  it("flags backend down without throwing", async () => {
    const api = createMockApi();
    api.controls.setDaemonDown(true);
    const store = new AppStore(api);
    await store.load();
    expect(store.getState()).toMatchObject({ phase: "ready", backendDown: true, devices: [] });
  });

  it("records permission denied as a list error", async () => {
    const api = createMockApi();
    api.controls.setPermissionDenied(true);
    const store = new AppStore(api);
    await store.load();
    expect(store.getState().listError?.kind).toBe("permissionDenied");
  });

  it("follows device events", async () => {
    const api = createMockApi();
    const store = new AppStore(api);
    const stop = store.start();
    await flush();
    api.controls.disconnect(MOCK_IDS.mouse);
    const entry = () => store.getState().devices.find((d) => d.device.id === MOCK_IDS.mouse);
    expect(entry()?.connected).toBe(false);
    expect(entry()?.state).not.toBeNull(); // last known state kept
    api.controls.reconnect(MOCK_IDS.mouse);
    await flush();
    expect(entry()?.connected).toBe(true);

    api.controls.setDaemonDown(true);
    expect(store.getState().backendDown).toBe(true);
    api.controls.setDaemonDown(false);
    await flush();
    expect(store.getState().backendDown).toBe(false);
    stop();
  });

  it("re-reads state and rethrows on a failed apply", async () => {
    const api = createMockApi();
    const store = new AppStore(api);
    await store.load();
    api.controls.failNextWrite("io");
    await expect(
      store.applySetting(MOCK_IDS.keyboard, { kind: "pollRate", hz: 125 }),
    ).rejects.toMatchObject({ kind: "io" });
    const kb = store.getState().devices.find((d) => d.device.id === MOCK_IDS.keyboard);
    expect(kb?.state?.pollRate).toBe(1000);
  });

  it("marks a device disconnected when a write says so", async () => {
    const api = createMockApi();
    const store = new AppStore(api);
    await store.load();
    api.controls.failNextWrite("disconnected");
    await expect(
      store.applySetting(MOCK_IDS.keyboard, { kind: "pollRate", hz: 125 }),
    ).rejects.toMatchObject({ kind: "disconnected" });
    expect(store.getState().devices[0]?.connected).toBe(false);
  });
});
