// SPDX-License-Identifier: GPL-3.0-or-later
import type { RemapStatus } from "../../bindings/RemapStatus";
import { DiagnosticsLink, Notice } from "../StateViews";

/**
 * Explains what input-remapper can and cannot do right now. It only links to
 * Diagnostics (which lists commands for the user to run); it never runs any.
 */
export function RemapStatusBanner({
  status,
  group,
  onRecheck,
}: {
  status: RemapStatus;
  /** input-remapper device group; null when it does not see the device. */
  group: string | null;
  onRecheck: () => void;
}) {
  const recheck = (
    <button type="button" className="btn btn-ghost" onClick={onRecheck}>
      Check again
    </button>
  );
  const actions = (
    <>
      {recheck}
      <DiagnosticsLink>Open diagnostics</DiagnosticsLink>
    </>
  );
  const detail = status.detail && <p className="muted small">{status.detail}</p>;

  if (!status.installed) {
    return (
      <Notice title="input-remapper is not installed" tone="fail" role="status" actions={actions}>
        <p>
          TuxRazer remaps buttons and keys through input-remapper, a system service that captures
          the device and sends your remapped input. You can still create and save profiles here;
          applying them needs input-remapper installed and running. Diagnostics shows how to install
          it for your distribution.
        </p>
        {detail}
      </Notice>
    );
  }
  if (!status.daemonRunning) {
    return (
      <Notice title="input-remapper is not running" tone="warn" role="status" actions={actions}>
        <p>
          input-remapper is installed, but its service is not running, so remaps cannot be applied.
          Diagnostics shows the command to start it; then press Check again.
        </p>
        {detail}
      </Notice>
    );
  }
  if (group === null) {
    return (
      <Notice
        title="input-remapper does not see this device"
        tone="warn"
        role="status"
        actions={actions}
      >
        <p>
          The service is running but did not list this device. Reconnect it or restart
          input-remapper, then check again.
        </p>
      </Notice>
    );
  }
  if (!status.gesturesSupported) {
    return (
      <Notice title="Gestures are unavailable" tone="info" role="status" actions={actions}>
        <p>
          input-remapper{status.version ? ` ${status.version}` : ""} is running, but this build has
          no gesture support. Keys, combinations, macros and disabling work; gestures cannot be
          applied.
        </p>
        {detail}
      </Notice>
    );
  }
  return (
    <p className="muted small remap-ok" role="status">
      input-remapper{status.version ? ` ${status.version}` : ""} is running · gestures supported
    </p>
  );
}
