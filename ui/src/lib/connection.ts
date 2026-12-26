// SPDX-License-Identifier: GPL-3.0-or-later
// How a device reaches the host (cable, receiver, dock, Bluetooth) and the
// parent/child grouping that follows from `Device.parentId`.
import type { ConnectionKind } from "../bindings/ConnectionKind";
import type { Device } from "../bindings/Device";

const CONNECTION_SUFFIX = /\s*\((?:docked|wired|wireless|bluetooth)\)(?=(?:\s*\(mock\))?\s*$)/i;

/**
 * Name without the connection suffix OpenRazer appends, e.g.
 * "Razer Cobra HyperSpeed (Docked)" → "Razer Cobra HyperSpeed". A trailing
 * " (mock)" marker is kept. Names without such a suffix are returned as-is.
 */
export function displayName(name: string): string {
  const stripped = name.replace(CONNECTION_SUFFIX, "").trim();
  return stripped || name;
}

/** Short visible text for the device header. `unknown` has none. */
export const CONNECTION_LABELS: Record<Exclude<ConnectionKind, "unknown">, string> = {
  wired: "Wired",
  wireless: "Wireless receiver",
  docked: "Docked",
  bluetooth: "Bluetooth",
};

/**
 * Accessible description of how `device` is connected, e.g. "Connected via
 * Mouse Dock Pro". `parentName` is the display name of `device.parentId`, when
 * that device is known. Returns null for `unknown`.
 */
export function connectionDescription(device: Device, parentName?: string | null): string | null {
  switch (device.connection) {
    case "wired":
      return "Connected by cable";
    case "wireless":
      return "Connected via wireless receiver";
    case "docked":
      return parentName ? `Connected via ${parentName}` : "Connected via a dock";
    case "bluetooth":
      return "Connected via Bluetooth";
    case "unknown":
      return null;
  }
}

export interface DeviceNode<T> {
  item: T;
  children: DeviceNode<T>[];
}

/**
 * Groups items under their parent device (`device.parentId`). Items whose
 * parent is not in the list stay at the top level; order is preserved.
 * Defensive against self-references and cycles: every item appears once.
 */
export function groupByParent<T extends { device: Device }>(items: readonly T[]): DeviceNode<T>[] {
  const byId = new Map(items.map((i) => [i.device.id, i]));
  const childrenOf = new Map<string, T[]>();
  const isRoot = (i: T) => {
    const p = i.device.parentId;
    return p === null || p === i.device.id || !byId.has(p);
  };
  for (const i of items) {
    if (isRoot(i)) continue;
    const p = i.device.parentId as string;
    childrenOf.set(p, [...(childrenOf.get(p) ?? []), i]);
  }
  const seen = new Set<string>();
  const build = (i: T): DeviceNode<T> => {
    seen.add(i.device.id);
    const kids = (childrenOf.get(i.device.id) ?? []).filter((c) => !seen.has(c.device.id));
    return { item: i, children: kids.map(build) };
  };
  const roots = items.filter(isRoot).map(build);
  // Items caught in a parent cycle are never reached from a root.
  for (const i of items) if (!seen.has(i.device.id)) roots.push(build(i));
  return roots;
}
