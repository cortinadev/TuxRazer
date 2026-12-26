// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, type ReactNode } from "react";
import { errorMessage, errorTitle, type TuxApiError } from "../../api/errors";
import type { ApplyStatus } from "./useApply";

interface Props {
  title: string;
  /** Short explanation shown under the title (and used as the region's description). */
  hint?: string;
  icon?: ReactNode;
  children: ReactNode;
  /** Omit for read-only cards (no Apply/Revert footer). */
  editable?: {
    dirty: boolean;
    status: ApplyStatus;
    error: TuxApiError | null;
    onApply: () => void;
    onRevert: () => void;
  };
  className?: string;
}

export function SettingCard({ title, hint, icon, children, editable, className }: Props) {
  const headingId = useId();
  const hintId = useId();
  return (
    <section
      className={`card ${className ?? ""}`}
      aria-labelledby={headingId}
      aria-describedby={hint ? hintId : undefined}
    >
      <header className="card-header">
        {icon}
        <h2 id={headingId} className="h3">
          {title}
        </h2>
        {editable && <StatusBadge dirty={editable.dirty} status={editable.status} />}
      </header>
      {hint && (
        <p id={hintId} className="card-hint muted small">
          {hint}
        </p>
      )}
      <div className="card-body">{children}</div>
      {editable && (
        <footer className="card-footer">
          {editable.error && (
            <div className="inline-error" role="alert">
              <strong>{errorTitle(editable.error.kind)}:</strong> {errorMessage(editable.error)}
              <span className="inline-error-note"> Showing the state re-read from the device.</span>
            </div>
          )}
          <div className="card-actions">
            <button
              type="button"
              className="btn btn-ghost"
              onClick={editable.onRevert}
              disabled={!editable.dirty || editable.status === "applying"}
            >
              Revert
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={editable.onApply}
              disabled={!editable.dirty || editable.status === "applying"}
            >
              {editable.status === "applying" ? "Applying…" : "Apply"}
            </button>
          </div>
        </footer>
      )}
    </section>
  );
}

function StatusBadge({ dirty, status }: { dirty: boolean; status: ApplyStatus }) {
  let text = "";
  let cls = "";
  if (status === "applying") {
    text = "Applying…";
    cls = "badge-pending";
  } else if (dirty) {
    text = "Pending";
    cls = "badge-pending";
  } else if (status === "applied") {
    text = "Applied";
    cls = "badge-ok";
  } else if (status === "error") {
    text = "Not applied";
    cls = "badge-fail";
  }
  return (
    <span className={`badge ${cls}`} role="status" aria-live="polite">
      {text}
    </span>
  );
}
