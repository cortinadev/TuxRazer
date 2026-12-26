// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it, vi } from "vitest";
import type { DeviceEvent } from "../bindings/DeviceEvent";
import { MOCK_IDS, createMockApi } from "./mock";

const rejectsWith = async (p: Promise<unknown>, kind: string) => {
  await expect(p).rejects.toMatchObject({ kind });
};

describe("mockApi", () => {
  it("lists the four simulated devices with (mock) names", async () => {
    const api = createMockApi();
    const devices = await api.listDevices();
    expect(devices.map((d) => d.kind)).toEqual(["keyboard", "accessory", "mouse", "mouse"]);
    for (const d of devices) expect(d.name).toMatch(/\(mock\)$/);
    const mouse = devices.find((d) => d.id === MOCK_IDS.mouse);
    expect(mouse?.capabilities.dpi).toMatchObject({ min: 100, max: 26000 });
    expect(mouse?.capabilities.pollRates).toEqual([125, 500, 1000]);
    expect(mouse?.capabilities.lighting.map((z) => z.zone)).toEqual(["main", "logo"]);
    const dock = devices.find((d) => d.id === MOCK_IDS.dock);
    expect(dock?.capabilities.pollRates).toEqual([]);
    expect(dock?.capabilities.dpi).toBeNull();
  });

  it("applies a valid setting and returns the re-read state", async () => {
    const api = createMockApi();
    const state = await api.applySetting(MOCK_IDS.mouse, { kind: "dpi", dpi: { x: 800, y: 800 } });
    expect(state.dpi).toEqual({ x: 800, y: 800 });
    expect((await api.deviceState(MOCK_IDS.mouse)).dpi).toEqual({ x: 800, y: 800 });
  });

  it("returns copies, not live references", async () => {
    const api = createMockApi();
    const s = await api.deviceState(MOCK_IDS.mouse);
    s.pollRate = 1;
    expect((await api.deviceState(MOCK_IDS.mouse)).pollRate).toBe(1000);
  });

  it("validates against capabilities", async () => {
    const api = createMockApi();
    await rejectsWith(
      api.applySetting(MOCK_IDS.mouse, { kind: "dpi", dpi: { x: 26001, y: 26001 } }),
      "invalid",
    );
    await rejectsWith(api.applySetting(MOCK_IDS.mouse, { kind: "pollRate", hz: 8000 }), "invalid");
    await rejectsWith(
      api.applySetting(MOCK_IDS.dock, { kind: "pollRate", hz: 1000 }),
      "unsupported",
    );
    await rejectsWith(
      api.applySetting(MOCK_IDS.mouse, {
        kind: "effect",
        zone: "logo",
        effect: { kind: "breathRandom" },
      }),
      "unsupported",
    );
    await rejectsWith(
      api.applySetting(MOCK_IDS.keyboard, {
        kind: "effect",
        zone: "main",
        effect: { kind: "reactive", color: { r: 1, g: 2, b: 3 }, speed: 9 },
      }),
      "invalid",
    );
  });

  it("emits stateChanged after a write", async () => {
    const api = createMockApi();
    const events: DeviceEvent[] = [];
    api.onDeviceEvent((e) => events.push(e));
    await api.applySetting(MOCK_IDS.keyboard, { kind: "pollRate", hz: 500 });
    await Promise.resolve();
    expect(events).toContainEqual(
      expect.objectContaining({ kind: "stateChanged", id: MOCK_IDS.keyboard }),
    );
  });

  it("simulates the daemon going down and back up", async () => {
    const api = createMockApi();
    const handler = vi.fn();
    api.onDeviceEvent(handler);
    api.controls.setDaemonDown(true);
    expect(handler).toHaveBeenLastCalledWith(expect.objectContaining({ kind: "backendDown" }));
    expect((await api.backendStatus()).available).toBe(false);
    await rejectsWith(api.listDevices(), "backendUnavailable");
    // Diagnostics still work without the daemon.
    const report = await api.runDiagnostics();
    expect(report.checks.find((c) => c.id === "daemon.running")?.status).toBe("fail");
    api.controls.setDaemonDown(false);
    expect(handler).toHaveBeenLastCalledWith(expect.objectContaining({ kind: "backendUp" }));
    expect(await api.listDevices()).toHaveLength(4);
  });

  it("simulates disconnect and reconnect", async () => {
    const api = createMockApi();
    const handler = vi.fn();
    const off = api.onDeviceEvent(handler);
    api.controls.disconnect(MOCK_IDS.mouse);
    expect(handler).toHaveBeenCalledWith({ kind: "removed", id: MOCK_IDS.mouse });
    expect(await api.listDevices()).toHaveLength(3);
    await rejectsWith(api.deviceState(MOCK_IDS.mouse), "disconnected");
    api.controls.reconnect(MOCK_IDS.mouse);
    expect(handler).toHaveBeenLastCalledWith(expect.objectContaining({ kind: "added" }));
    off();
    api.controls.disconnect(MOCK_IDS.mouse);
    expect(handler).toHaveBeenCalledTimes(2);
  });

  it("models connections and a mouse docked on the dock", async () => {
    const devices = await createMockApi().listDevices();
    const byId = (id: string) => devices.find((d) => d.id === id);
    expect(byId(MOCK_IDS.keyboard)).toMatchObject({ connection: "wired", parentId: null });
    expect(byId(MOCK_IDS.dock)).toMatchObject({ connection: "wired", parentId: null });
    expect(byId(MOCK_IDS.mouse)).toMatchObject({ connection: "wireless", parentId: null });
    const docked = byId(MOCK_IDS.dockedMouse);
    expect(docked).toMatchObject({
      name: "Cobra HyperSpeed (Docked) (mock)",
      connection: "docked",
      parentId: MOCK_IDS.dock,
      vidPid: { vid: 0x1532, pid: 0x00db },
    });
    expect(docked?.capabilities).toEqual(byId(MOCK_IDS.mouse)?.capabilities);
  });

  it("lifts the mouse from the dock and puts it back", async () => {
    const api = createMockApi();
    const handler = vi.fn();
    api.onDeviceEvent(handler);
    api.controls.liftFromDock(true);
    expect(handler).toHaveBeenLastCalledWith({ kind: "removed", id: MOCK_IDS.dockedMouse });
    expect(api.controls.flags.disconnected).toEqual([MOCK_IDS.dockedMouse]);
    expect((await api.listDevices()).map((d) => d.id)).not.toContain(MOCK_IDS.dockedMouse);
    api.controls.liftFromDock(false);
    const added = handler.mock.lastCall?.[0] as DeviceEvent | undefined;
    expect(added?.kind === "added" && added.device.id).toBe(MOCK_IDS.dockedMouse);
    expect((await api.listDevices()).map((d) => d.id)).toContain(MOCK_IDS.dockedMouse);
  });

  it("simulates permission denied", async () => {
    const api = createMockApi();
    api.controls.setPermissionDenied(true);
    await rejectsWith(api.listDevices(), "permissionDenied");
    await rejectsWith(
      api.applySetting(MOCK_IDS.keyboard, { kind: "pollRate", hz: 500 }),
      "permissionDenied",
    );
  });

  it("fails the next write once when asked", async () => {
    const api = createMockApi();
    api.controls.failNextWrite("timeout");
    await rejectsWith(
      api.applySetting(MOCK_IDS.keyboard, { kind: "pollRate", hz: 500 }),
      "timeout",
    );
    expect((await api.deviceState(MOCK_IDS.keyboard)).pollRate).toBe(1000);
    await api.applySetting(MOCK_IDS.keyboard, { kind: "pollRate", hz: 500 });
    expect((await api.deviceState(MOCK_IDS.keyboard)).pollRate).toBe(500);
  });

  it("builds, saves and deletes profiles", async () => {
    const api = createMockApi();
    const draft = await api.profileFromDevice(MOCK_IDS.mouse, "Mine");
    expect(draft.deviceId).toBe(MOCK_IDS.mouse);
    expect(draft.settings.map((s) => s.kind)).toEqual(
      expect.arrayContaining(["dpi", "pollRate", "effect", "brightness", "idleTime"]),
    );
    // Not saved until save_profile.
    expect((await api.listProfiles()).some((p) => p.id === draft.id)).toBe(false);
    await api.saveProfile(draft);
    expect((await api.listProfiles()).some((p) => p.name === "Mine")).toBe(true);
    await api.deleteProfile(draft.id);
    expect((await api.listProfiles()).some((p) => p.id === draft.id)).toBe(false);
    await rejectsWith(api.deleteProfile(draft.id), "notFound");
  });

  it("reports applied, unchanged and failed changes when applying a profile", async () => {
    const api = createMockApi();
    const report = await api.applyProfile("mock-profile-desk", MOCK_IDS.mouse);
    expect(report.unchanged.map((c) => c.kind)).toEqual(["dpi", "pollRate"]);
    expect(report.applied).toEqual([
      {
        kind: "effect",
        zone: "logo",
        effect: { kind: "static", color: { r: 255, g: 255, b: 255 } },
      },
    ]);
    expect(report.failed).toHaveLength(1);
    expect(report.failed[0]?.error.kind).toBe("unsupported");
    // Applying again: the static logo is now unchanged.
    const again = await api.applyProfile("mock-profile-desk", MOCK_IDS.mouse);
    expect(again.applied).toHaveLength(0);
    expect(again.unchanged).toHaveLength(3);
  });
});

describe("mock main zone (Cobra-like mouse)", () => {
  it("repaints the logo physically on a main write but keeps the reported logo state", async () => {
    const api = createMockApi();
    const before = (await api.deviceState(MOCK_IDS.mouse)).lighting.find((z) => z.zone === "logo");
    const color = { r: 1, g: 2, b: 3 };
    await api.applySetting(MOCK_IDS.mouse, {
      kind: "effect",
      zone: "main",
      effect: { kind: "static", color },
    });
    const after = await api.deviceState(MOCK_IDS.mouse);
    expect(after.lighting.find((z) => z.zone === "logo")).toEqual(before);
    expect(after.lighting.find((z) => z.zone === "main")?.effect).toEqual({
      kind: "static",
      color,
    });
    const physical = api.controls.physicalLighting(MOCK_IDS.mouse);
    expect(physical.find((z) => z.zone === "logo")?.effect).toEqual({ kind: "static", color });
    expect(physical.find((z) => z.zone === "main")?.effect).toEqual({ kind: "static", color });
  });

  it("changes only the logo on a logo write", async () => {
    const api = createMockApi();
    await api.applySetting(MOCK_IDS.mouse, {
      kind: "effect",
      zone: "logo",
      effect: { kind: "none" },
    });
    const physical = api.controls.physicalLighting(MOCK_IDS.mouse);
    expect(physical.find((z) => z.zone === "logo")?.effect).toEqual({ kind: "none" });
    // Seeded main effect is untouched.
    expect(physical.find((z) => z.zone === "main")?.effect).toEqual({ kind: "spectrum" });
  });

  it("applies a profile's All LEDs before the logo, even if the logo reports as current", async () => {
    const api = createMockApi();
    const red = { r: 255, g: 0, b: 0 };
    await api.applySetting(MOCK_IDS.mouse, {
      kind: "effect",
      zone: "logo",
      effect: { kind: "static", color: red },
    });
    // All LEDs repaints the logo; the logo still reports red.
    await api.applySetting(MOCK_IDS.mouse, {
      kind: "effect",
      zone: "main",
      effect: { kind: "wave", direction: "left" },
    });
    const base = await api.profileFromDevice(MOCK_IDS.mouse, "Red logo");
    const saved = await api.saveProfile({
      ...base,
      settings: [
        { kind: "effect", zone: "logo", effect: { kind: "static", color: red } },
        { kind: "effect", zone: "main", effect: { kind: "spectrum" } },
      ],
    });
    const report = await api.applyProfile(saved.id, MOCK_IDS.mouse);
    expect(report.applied.map((c) => (c.kind === "effect" ? c.zone : c.kind))).toEqual([
      "main",
      "logo",
    ]);
    const physical = api.controls.physicalLighting(MOCK_IDS.mouse);
    expect(physical.find((z) => z.zone === "logo")?.effect).toEqual({ kind: "static", color: red });
    expect(physical.find((z) => z.zone === "main")?.effect).toEqual({ kind: "spectrum" });
  });

  it("captures covered zones through the overrides in profileFromDevice", async () => {
    const api = createMockApi();
    const logoOf = async () =>
      (await api.profileFromDevice(MOCK_IDS.mouse, "P")).settings.filter(
        (c) => (c.kind === "effect" || c.kind === "brightness") && c.zone === "logo",
      );
    await api.applySetting(MOCK_IDS.mouse, {
      kind: "effect",
      zone: "main",
      effect: { kind: "spectrum" },
    });
    // Following All LEDs: what the logo really shows.
    expect(await logoOf()).toContainEqual({
      kind: "effect",
      zone: "logo",
      effect: { kind: "spectrum" },
    });
    await api.saveLightingPrefs(MOCK_IDS.mouse, {
      zones: [{ zone: "logo", followMain: false, effect: { kind: "none" }, brightness: 5 }],
    });
    expect(await logoOf()).toEqual([
      { kind: "effect", zone: "logo", effect: { kind: "none" } },
      { kind: "brightness", zone: "logo", value: 5 },
    ]);
  });

  it("stores lighting preferences with validation and no device writes", async () => {
    const api = createMockApi();
    const before = await api.deviceState(MOCK_IDS.mouse);
    expect(await api.lightingPrefs(MOCK_IDS.mouse)).toEqual({ zones: [] });
    const prefs = {
      zones: [{ zone: "logo" as const, followMain: false, effect: null, brightness: 40 }],
    };
    await api.saveLightingPrefs(MOCK_IDS.mouse, prefs);
    expect(await api.lightingPrefs(MOCK_IDS.mouse)).toEqual(prefs);
    expect(await api.deviceState(MOCK_IDS.mouse)).toEqual(before);
    await rejectsWith(api.lightingPrefs("../x"), "invalid");
    await rejectsWith(
      api.saveLightingPrefs(MOCK_IDS.mouse, {
        zones: [{ zone: "main", followMain: true, effect: null, brightness: null }],
      }),
      "invalid",
    );
    await rejectsWith(
      api.saveLightingPrefs(MOCK_IDS.mouse, {
        zones: [{ zone: "logo", followMain: false, effect: null, brightness: 101 }],
      }),
      "invalid",
    );
  });
});
