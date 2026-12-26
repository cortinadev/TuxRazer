// SPDX-License-Identifier: GPL-3.0-or-later
import { DeviceDetail } from "../components/DeviceDetail";
import {
  DiagnosticsLink,
  ErrorNotice,
  LoadingCards,
  Notice,
  PermissionDenied,
} from "../components/StateViews";
import { useState } from "react";
import type { DeviceTab } from "../lib/deviceTabs";
import { useAppState, useStore } from "../store/context";

export function DevicesView() {
  const store = useStore();
  const s = useAppState();
  const entry = s.devices.find((e) => e.device.id === s.selectedId) ?? null;
  // The chosen tab carries over when switching devices (when the next one has it).
  const [tab, setTab] = useState<DeviceTab>("performance");

  if (s.phase === "loading" && s.devices.length === 0) {
    return <LoadingCards label="Loading devices" />;
  }
  if (s.backendDown) {
    return (
      <Notice title="Waiting for the backend" role="status">
        <p>
          Devices appear here once the OpenRazer daemon is reachable. TuxRazer reconnects
          automatically when it comes back.
        </p>
      </Notice>
    );
  }
  if (s.listError?.kind === "permissionDenied") return <PermissionDenied error={s.listError} />;
  if (s.listError) return <ErrorNotice error={s.listError} onRetry={() => void store.load()} />;
  if (s.devices.length === 0) {
    return (
      <Notice
        title="No devices found"
        role="status"
        actions={
          <>
            <button type="button" className="btn btn-secondary" onClick={() => void store.load()}>
              Scan again
            </button>
            <DiagnosticsLink />
          </>
        }
      >
        <p>
          Plug in a supported device. If it is already connected, the kernel driver or the daemon
          may not recognize it yet.
        </p>
      </Notice>
    );
  }
  if (!entry) return <p className="muted">Select a device.</p>;
  return <DeviceDetail key={entry.device.id} entry={entry} tab={tab} onTabChange={setTab} />;
}
