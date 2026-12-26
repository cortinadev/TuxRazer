// SPDX-License-Identifier: GPL-3.0-or-later
import type { View } from "../store/appStore";
import { useAppState, useStore } from "../store/context";
import { Brand } from "./Brand";
import { DevicesIcon, DiagnosticsIcon, ProfilesIcon } from "./icons";

const NAV: { view: View; label: string; Icon: typeof DevicesIcon }[] = [
  { view: "devices", label: "Devices", Icon: DevicesIcon },
  { view: "profiles", label: "Profiles", Icon: ProfilesIcon },
  { view: "diagnostics", label: "Diagnostics", Icon: DiagnosticsIcon },
];

/** App identity and the top-level sections. */
export function TopBar() {
  const store = useStore();
  const s = useAppState();
  return (
    <header className="topbar">
      <Brand />
      <nav aria-label="Main" className="topnav">
        <ul className="nav-list">
          {NAV.map(({ view, label, Icon }) => (
            <li key={view}>
              <button
                type="button"
                className="nav-item"
                aria-current={s.view === view ? "page" : undefined}
                onClick={() => store.setView(view)}
              >
                <Icon size={18} /> {label}
              </button>
            </li>
          ))}
        </ul>
      </nav>
      {store.api.kind === "mock" && (
        <span className="topbar-chip" title="Devices and settings are simulated in memory">
          Simulated
        </span>
      )}
    </header>
  );
}
