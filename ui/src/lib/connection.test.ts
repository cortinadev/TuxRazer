// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { ConnectionKind } from "../bindings/ConnectionKind";
import type { Device } from "../bindings/Device";
import { connectionDescription, displayName, groupByParent } from "./connection";

function dev(id: string, parentId: string | null = null, connection: ConnectionKind = "wired") {
  return {
    device: {
      id,
      name: id,
      kind: "mouse",
      vidPid: null,
      firmware: null,
      backend: "mock",
      connection,
      parentId,
      capabilities: {
        dpi: null,
        pollRates: [],
        battery: false,
        chargingStatus: false,
        idleTime: null,
        lowBatteryThreshold: null,
        lighting: [],
      },
    } satisfies Device,
  };
}

const ids = (nodes: ReturnType<typeof groupByParent<ReturnType<typeof dev>>>): unknown =>
  nodes.map((n) => [n.item.device.id, ids(n.children)]);

describe("displayName", () => {
  it.each([
    ["Razer Cobra HyperSpeed (Docked)", "Razer Cobra HyperSpeed"],
    ["Razer Cobra HyperSpeed (Wired)", "Razer Cobra HyperSpeed"],
    ["Razer Cobra HyperSpeed (Wireless)", "Razer Cobra HyperSpeed"],
    ["Razer Basilisk (Bluetooth)", "Razer Basilisk"],
    ["Razer Cobra HyperSpeed (wired)  ", "Razer Cobra HyperSpeed"],
    ["Cobra HyperSpeed (Docked) (mock)", "Cobra HyperSpeed (mock)"],
  ])("strips the connection suffix from %j", (name, expected) => {
    expect(displayName(name)).toBe(expected);
  });

  it.each([
    "Razer Mouse Dock Pro",
    "Huntsman V2 TKL (mock)",
    "Razer DeathAdder V2 Pro (Wired) Edition",
    "Razer Viper (2019)",
    "(Wired)",
  ])("leaves %j unchanged", (name) => {
    expect(displayName(name)).toBe(name);
  });
});

describe("connectionDescription", () => {
  it("names the parent for docked devices", () => {
    expect(connectionDescription(dev("m", "d", "docked").device, "Mouse Dock Pro")).toBe(
      "Connected via Mouse Dock Pro",
    );
    expect(connectionDescription(dev("m", "d", "docked").device)).toBe("Connected via a dock");
  });

  it("describes the other kinds and has nothing for unknown", () => {
    expect(connectionDescription(dev("a", null, "wired").device)).toBe("Connected by cable");
    expect(connectionDescription(dev("a", null, "wireless").device)).toBe(
      "Connected via wireless receiver",
    );
    expect(connectionDescription(dev("a", null, "bluetooth").device)).toBe(
      "Connected via Bluetooth",
    );
    expect(connectionDescription(dev("a", null, "unknown").device)).toBeNull();
  });
});

describe("groupByParent", () => {
  it("nests children under their parent, keeping order", () => {
    const tree = groupByParent([dev("kbd"), dev("mouse", "dock"), dev("dock"), dev("mat")]);
    expect(ids(tree)).toEqual([
      ["kbd", []],
      ["dock", [["mouse", []]]],
      ["mat", []],
    ]);
  });

  it("keeps a child at the top level when its parent is not listed", () => {
    expect(ids(groupByParent([dev("mouse", "dock"), dev("kbd")]))).toEqual([
      ["mouse", []],
      ["kbd", []],
    ]);
  });

  it("survives self-references and cycles", () => {
    expect(ids(groupByParent([dev("a", "a")]))).toEqual([["a", []]]);
    expect(ids(groupByParent([dev("a", "b"), dev("b", "a")]))).toEqual([["a", [["b", []]]]]);
  });
});
