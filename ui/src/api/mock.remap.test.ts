// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { defaultGesture, newRemapProfile } from "../lib/remap";
import { MOCK_IDS, createMockApi } from "./mock";

const rejectsWith = async (p: Promise<unknown>, kind: string) => {
  await expect(p).rejects.toMatchObject({ kind });
};

describe("mock remapping", () => {
  it("reports realistic inputs per device", async () => {
    const api = createMockApi();
    const mouse = await api.deviceRemapState(MOCK_IDS.mouse);
    expect(mouse.inputs.map((i) => i.code)).toEqual([
      "BTN_LEFT",
      "BTN_RIGHT",
      "BTN_MIDDLE",
      "BTN_SIDE",
      "BTN_EXTRA",
    ]);
    expect(mouse.inputs.filter((i) => i.gestureCapable).map((i) => i.code)).toEqual([
      "BTN_MIDDLE",
      "BTN_SIDE",
      "BTN_EXTRA",
    ]);
    const kbd = await api.deviceRemapState(MOCK_IDS.keyboard);
    expect(kbd.inputs.length).toBeGreaterThan(80);
    expect(kbd.inputs.every((i) => i.kind === "key" && !i.gestureCapable)).toBe(true);
    expect(kbd.inputs.map((i) => i.code)).toContain("KEY_CAPSLOCK");
    expect((await api.deviceRemapState(MOCK_IDS.dock)).inputs).toEqual([]);
  });

  it("offers the docked Cobra's DPI button and simulates driver mode", async () => {
    const api = createMockApi();
    const docked = await api.deviceRemapState(MOCK_IDS.dockedMouse);
    const dpi = docked.inputs.filter((i) => i.requiresDriverMode);
    expect(dpi.map((i) => [i.code, i.label, i.gestureCapable])).toEqual([
      ["KEY_F23", "DPI button (click)", false],
      ["KEY_F24", "DPI button (hold)", true],
    ]);
    expect(docked.driverMode).toBe(false);
    expect((await api.deviceRemapState(MOCK_IDS.mouse)).driverMode).toBeNull();

    const hold = await api.saveRemapProfile(
      newRemapProfile(MOCK_IDS.dockedMouse, "Hold", [
        { input: "KEY_F24", action: { kind: "keys", combo: ["KEY_B"] } },
      ]),
    );
    const side = await api.saveRemapProfile(
      newRemapProfile(MOCK_IDS.dockedMouse, "Side", [
        { input: "BTN_SIDE", action: { kind: "keys", combo: ["KEY_BACK"] } },
      ]),
    );
    expect((await api.applyRemapProfile(hold.id)).driverMode).toBe(true);
    expect((await api.applyRemapProfile(side.id)).driverMode).toBe(false);
    expect((await api.applyRemapProfile(hold.id)).driverMode).toBe(true);
    expect((await api.stopRemap(MOCK_IDS.dockedMouse)).driverMode).toBe(false);
    await api.applyRemapProfile(hold.id);
    await api.deleteRemapProfile(hold.id);
    expect((await api.deviceRemapState(MOCK_IDS.dockedMouse)).driverMode).toBe(false);

    // The stale toggle only affects an applied profile; applying clears it.
    api.controls.setPresetStale(true);
    expect((await api.deviceRemapState(MOCK_IDS.dockedMouse)).presetStale).toBe(false);
    await api.applyRemapProfile(side.id);
    expect((await api.deviceRemapState(MOCK_IDS.dockedMouse)).presetStale).toBe(false);
    api.controls.setPresetStale(true);
    expect((await api.deviceRemapState(MOCK_IDS.dockedMouse)).presetStale).toBe(true);
  });

  it("simulates the four input-remapper states", async () => {
    const api = createMockApi();
    expect(await api.remapStatus()).toMatchObject({ daemonRunning: true, gesturesSupported: true });
    api.controls.setRemapper("noGestures");
    expect(await api.remapStatus()).toMatchObject({
      daemonRunning: true,
      gesturesSupported: false,
    });
    api.controls.setRemapper("daemonStopped");
    expect(await api.remapStatus()).toMatchObject({ installed: true, daemonRunning: false });
    expect((await api.deviceRemapState(MOCK_IDS.mouse)).injectionState).toBeNull();
    api.controls.setRemapper("notInstalled");
    expect(await api.remapStatus()).toMatchObject({ installed: false });
    await rejectsWith(api.applyRemapProfile("mock-remap-desktop"), "backendUnavailable");
  });

  it("saves, applies, stops and deletes profiles", async () => {
    const api = createMockApi();
    const p = newRemapProfile(MOCK_IDS.mouse, "Work", [
      { input: "BTN_SIDE", action: { kind: "gesture", gesture: defaultGesture() } },
    ]);
    const saved = await api.saveRemapProfile(p);
    expect((await api.listRemapProfiles(MOCK_IDS.mouse)).map((x) => x.name)).toEqual([
      "Desktop (mock)",
      "Work",
    ]);
    expect(await api.listRemapProfiles(MOCK_IDS.keyboard)).toEqual([]);
    const applied = await api.applyRemapProfile(saved.id);
    expect(applied).toMatchObject({ activeProfileId: saved.id, injectionState: "RUNNING" });
    const stopped = await api.stopRemap(MOCK_IDS.mouse);
    expect(stopped).toMatchObject({ activeProfileId: null, injectionState: "STOPPED" });
    await api.applyRemapProfile(saved.id);
    // Deleting the applied profile really stops remapping, as the dialog says.
    await api.deleteRemapProfile(saved.id);
    expect(await api.deviceRemapState(MOCK_IDS.mouse)).toMatchObject({
      activeProfileId: null,
      injectionState: "STOPPED",
    });
  });

  it("treats the dock and the docked mouse as one input-remapper group", async () => {
    const api = createMockApi();
    const dock = await api.deviceRemapState(MOCK_IDS.dock);
    const mouse = await api.deviceRemapState(MOCK_IDS.dockedMouse);
    expect(dock.group).toBe(mouse.group);
    // While the mouse is docked the dock exposes no inputs and refuses profiles.
    expect(dock.inputs).toEqual([]);
    const onMouse = await api.saveRemapProfile(
      newRemapProfile(MOCK_IDS.dockedMouse, "Docked", [
        { input: "BTN_SIDE", action: { kind: "keys", combo: ["KEY_LEFTCTRL", "KEY_C"] } },
      ]),
    );
    await api.applyRemapProfile(onMouse.id);
    // The dock sees the group running, but not the mouse's profile as its own.
    expect(await api.deviceRemapState(MOCK_IDS.dock)).toMatchObject({
      activeProfileId: null,
      injectionState: "RUNNING",
    });

    // Lifted: the dock's nodes are free, so it can have its own profile,
    // which replaces the group's injection for both.
    api.controls.liftFromDock(true);
    expect((await api.deviceRemapState(MOCK_IDS.dock)).inputs).toHaveLength(5);
    const onDock = await api.saveRemapProfile(
      newRemapProfile(MOCK_IDS.dock, "Dock", [
        { input: "BTN_EXTRA", action: { kind: "keys", combo: ["KEY_LEFTCTRL", "KEY_V"] } },
      ]),
    );
    expect(await api.applyRemapProfile(onDock.id)).toMatchObject({
      activeProfileId: onDock.id,
      injectionState: "RUNNING",
    });

    // Docked again: applying on the dock is refused and the mouse doesn't
    // claim the dock's profile.
    api.controls.liftFromDock(false);
    await rejectsWith(api.applyRemapProfile(onDock.id), "unsupported");
    expect(await api.deviceRemapState(MOCK_IDS.dockedMouse)).toMatchObject({
      activeProfileId: null,
      injectionState: "RUNNING",
    });
    await api.stopRemap(MOCK_IDS.dockedMouse);
    expect((await api.deviceRemapState(MOCK_IDS.dock)).injectionState).toBe("STOPPED");
  });

  it("rejects gestures without support and invalid profiles", async () => {
    const api = createMockApi();
    const p = await api.saveRemapProfile(
      newRemapProfile(MOCK_IDS.mouse, "G", [
        { input: "BTN_SIDE", action: { kind: "gesture", gesture: defaultGesture() } },
      ]),
    );
    api.controls.setRemapper("noGestures");
    await rejectsWith(api.applyRemapProfile(p.id), "unsupported");
    await rejectsWith(
      api.saveRemapProfile(
        newRemapProfile(MOCK_IDS.mouse, "Bad", [
          { input: "BTN_LEFT", action: { kind: "disable" } },
          { input: "BTN_RIGHT", action: { kind: "disable" } },
        ]),
      ),
      "invalid",
    );
  });
});
