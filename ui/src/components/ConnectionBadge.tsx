// SPDX-License-Identifier: GPL-3.0-or-later
import type { ConnectionKind } from "../bindings/ConnectionKind";
import type { Device } from "../bindings/Device";
import { connectionDescription } from "../lib/connection";
import { BluetoothIcon, DockIcon, PlugIcon, WirelessIcon } from "./icons";

const ICONS: Record<Exclude<ConnectionKind, "unknown">, typeof PlugIcon> = {
  wired: PlugIcon,
  wireless: WirelessIcon,
  docked: DockIcon,
  bluetooth: BluetoothIcon,
};

/**
 * Small icon for how the device is connected, with its description as
 * screen-reader text and tooltip. Renders nothing for `unknown`.
 */
export function ConnectionBadge({
  device,
  parentName,
}: {
  device: Device;
  parentName?: string | null;
}) {
  const label = connectionDescription(device, parentName);
  if (device.connection === "unknown" || !label) return null;
  const Icon = ICONS[device.connection];
  return (
    <span className="conn-badge" title={label} data-connection={device.connection}>
      <Icon size={14} />
      <span className="sr-only">{label}</span>
    </span>
  );
}
