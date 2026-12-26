// SPDX-License-Identifier: GPL-3.0-or-later
import { useAppState, useStore } from "../store/context";

/** Discreet backend indicator at the bottom of the sidebar. */
export function DaemonStatus() {
  const store = useStore();
  const s = useAppState();
  const simulated = store.api.kind === "mock" || s.backend?.backend === "mock";
  const name = simulated ? "Simulated backend" : "OpenRazer daemon";
  let tone: "on" | "off" | "pending";
  let text: string;
  if (s.backendDown || s.backend?.available === false) {
    tone = "off";
    text = `${name} unavailable`;
  } else if (s.backend) {
    tone = "on";
    text = `${name} active`;
  } else {
    tone = "pending";
    text = `Connecting to ${simulated ? "the simulated backend" : "the OpenRazer daemon"}…`;
  }
  const version = s.backend?.version;
  return (
    <p
      className="daemon-status"
      title={version ? `${s.backend?.backend ?? ""} ${version}`.trim() : undefined}
    >
      <span className={`dot dot-${tone}`} aria-hidden="true" />
      <span>{text}</span>
    </p>
  );
}
