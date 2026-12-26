// SPDX-License-Identifier: GPL-3.0-or-later
import type { ReactNode } from "react";
import type { TuxApiError } from "../api/errors";
import { errorDetail, errorMessage, errorTitle } from "../api/errors";
import { useAppState, useStore } from "../store/context";
import { WarnIcon } from "./icons";

export function Skeleton({ lines = 3 }: { lines?: number }) {
  return (
    <div className="skeleton-card" aria-hidden="true">
      <div className="skeleton skeleton-title" />
      {Array.from({ length: lines }, (_, i) => (
        <div key={i} className="skeleton skeleton-line" />
      ))}
    </div>
  );
}

export function LoadingCards({ label }: { label: string }) {
  return (
    <div className="card-grid" role="status" aria-busy="true" aria-label={label}>
      <Skeleton />
      <Skeleton lines={2} />
      <Skeleton lines={4} />
    </div>
  );
}

export function Notice({
  title,
  children,
  tone = "info",
  role,
  actions,
}: {
  title: string;
  children?: ReactNode;
  tone?: "info" | "warn" | "fail";
  role?: "alert" | "status";
  actions?: ReactNode;
}) {
  return (
    <div className={`notice notice-${tone}`} role={role}>
      <div className="notice-text">
        <h2 className="notice-title">
          {tone !== "info" && <WarnIcon size={18} />} {title}
        </h2>
        {children}
      </div>
      {actions && <div className="notice-actions">{actions}</div>}
    </div>
  );
}

export function DiagnosticsLink({ children = "Open diagnostics" }: { children?: ReactNode }) {
  const store = useStore();
  return (
    <button
      type="button"
      className="btn btn-secondary"
      onClick={() => store.setView("diagnostics")}
    >
      {children}
    </button>
  );
}

export function PermissionDenied({ error }: { error: TuxApiError }) {
  return (
    <Notice
      title="Permission denied"
      tone="fail"
      role="alert"
      actions={<DiagnosticsLink>Show how to fix</DiagnosticsLink>}
    >
      <p>{error.message}</p>
      <p className="muted">
        On most distributions your user must belong to the <code>plugdev</code> group. TuxRazer
        never asks for root; Diagnostics lists the commands for you to run yourself.
      </p>
    </Notice>
  );
}

/** Raw backend detail, collapsed by default so it is never shown unasked. */
export function ErrorDetails({ detail }: { detail: string | null }) {
  if (!detail) return null;
  return (
    <details className="error-details">
      <summary>Technical details</summary>
      <pre className="detail">{detail}</pre>
    </details>
  );
}

export function ErrorNotice({ error, onRetry }: { error: TuxApiError; onRetry?: () => void }) {
  return (
    <Notice
      title={errorTitle(error.kind)}
      tone="fail"
      role="alert"
      actions={
        <>
          {onRetry && (
            <button type="button" className="btn btn-secondary" onClick={onRetry}>
              Retry
            </button>
          )}
          <DiagnosticsLink />
        </>
      }
    >
      <p>{errorMessage(error)}</p>
      <ErrorDetails detail={errorDetail(error)} />
    </Notice>
  );
}

export function BackendBanner() {
  const store = useStore();
  const { backend } = useAppState();
  return (
    <div className="banner" role="alert">
      <WarnIcon size={18} />
      <div className="banner-text">
        <strong>OpenRazer backend unavailable.</strong>{" "}
        {backend?.detail ?? "The daemon is not running or not reachable on D-Bus."}
      </div>
      <div className="banner-actions">
        <button type="button" className="btn btn-secondary" onClick={() => void store.load()}>
          Retry
        </button>
        <DiagnosticsLink />
      </div>
    </div>
  );
}
