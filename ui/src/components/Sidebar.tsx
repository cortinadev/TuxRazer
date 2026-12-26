// SPDX-License-Identifier: GPL-3.0-or-later
import type { DeviceEntry, View } from "../store/appStore";
import { useAppState, useStore } from "../store/context";
import { displayName, groupByParent, type DeviceNode } from "../lib/connection";
import { KIND_LABELS } from "../lib/format";
import { ConnectionBadge } from "./ConnectionBadge";
import { BoltIcon, DeviceIcon, DevicesIcon, DiagnosticsIcon, ProfilesIcon } from "./icons";

const NAV: { view: View; label: string; Icon: typeof DevicesIcon }[] = [
  { view: "devices", label: "Devices", Icon: DevicesIcon },
  { view: "profiles", label: "Profiles", Icon: ProfilesIcon },
  { view: "diagnostics", label: "Diagnostics", Icon: DiagnosticsIcon },
];

export function Sidebar() {
  const store = useStore();
  const s = useAppState();
  return (
    <aside className="sidebar">
      <div className="brand">
        <span className="brand-mark" aria-hidden="true" />
        <span className="brand-name">TuxRazer</span>
      </div>
      <nav aria-label="Main">
        <ul className="nav-list">
          {NAV.map(({ view, label, Icon }) => (
            <li key={view}>
              <button
                type="button"
                className="nav-item"
                aria-current={s.view === view ? "page" : undefined}
                onClick={() => store.setView(view)}
              >
                <Icon /> {label}
              </button>
            </li>
          ))}
        </ul>
      </nav>
      <section className="device-list-section" aria-labelledby="sidebar-devices">
        <h2 id="sidebar-devices" className="section-label">
          Your devices
        </h2>
        <DeviceList />
      </section>
      <footer className="sidebar-footer muted">
        <span>
          Backend: {s.backend?.backend ?? "unknown"}
          {store.api.kind === "mock" && " (simulated)"}
        </span>
        <span>Unofficial. Not affiliated with Razer.</span>
      </footer>
    </aside>
  );
}

function DeviceList() {
  const store = useStore();
  const s = useAppState();
  if (s.phase === "loading" && s.devices.length === 0) {
    return (
      <ul className="device-list" aria-busy="true" aria-label="Loading devices">
        {[0, 1, 2].map((i) => (
          <li key={i} className="skeleton skeleton-device" aria-hidden="true" />
        ))}
      </ul>
    );
  }
  if (s.backendDown) return <p className="muted small">Unavailable while the backend is down.</p>;
  if (s.devices.length === 0) return <p className="muted small">No devices found.</p>;
  const tree = groupByParent(s.devices);
  const nameOf = (id: string | null) => {
    const parent = id ? s.devices.find((e) => e.device.id === id) : undefined;
    return parent ? displayName(parent.device.name) : null;
  };
  const renderNodes = (nodes: DeviceNode<DeviceEntry>[], parent: DeviceEntry | null) => (
    <ul
      className={parent ? "device-list device-children" : "device-list"}
      aria-label={parent ? `Connected via ${displayName(parent.device.name)}` : undefined}
    >
      {nodes.map(({ item, children }) => (
        <li key={item.device.id}>
          <DeviceItem
            entry={item}
            parentName={nameOf(item.device.parentId)}
            selected={s.view === "devices" && s.selectedId === item.device.id}
            onSelect={() => store.select(item.device.id)}
          />
          {children.length > 0 && renderNodes(children, item)}
        </li>
      ))}
    </ul>
  );
  return renderNodes(tree, null);
}

function DeviceItem({
  entry: { device, connected, state },
  parentName,
  selected,
  onSelect,
}: {
  entry: DeviceEntry;
  parentName: string | null;
  selected: boolean;
  onSelect: () => void;
}) {
  const battery = device.capabilities.battery ? state?.battery : null;
  const name = displayName(device.name);
  return (
    <button
      type="button"
      className={`device-item ${connected ? "" : "is-off"}`}
      aria-current={selected ? "true" : undefined}
      onClick={onSelect}
    >
      <DeviceIcon kind={device.kind} />
      <span className="device-item-text">
        <span className="device-item-name" title={name === device.name ? undefined : device.name}>
          {name}
        </span>
        <span className="device-item-sub">
          <span className={`dot ${connected ? "dot-on" : "dot-off"}`} aria-hidden="true" />
          {connected ? KIND_LABELS[device.kind] : "Disconnected"}
          {connected && <ConnectionBadge device={device} parentName={parentName} />}
        </span>
      </span>
      {battery && (
        <span
          className={`chip-battery ${battery.percent <= 15 ? "is-low" : ""}`}
          aria-label={`Battery ${Math.round(battery.percent)}%${battery.charging ? ", charging" : ""}`}
        >
          {battery.charging && <BoltIcon size={12} />}
          {Math.round(battery.percent)}%
        </span>
      )}
    </button>
  );
}
