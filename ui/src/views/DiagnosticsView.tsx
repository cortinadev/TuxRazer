// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useState } from "react";
import { toTuxError, type TuxApiError } from "../api/errors";
import type { CheckStatus } from "../bindings/CheckStatus";
import type { DiagnosticReport } from "../bindings/DiagnosticReport";
import type { Distro } from "../bindings/Distro";
import type { FixHint } from "../bindings/FixHint";
import { CheckIcon, CrossIcon, SkipIcon, WarnIcon } from "../components/icons";
import { ImagePrefsSetting } from "../components/ProductImage";
import { ErrorNotice, Skeleton } from "../components/StateViews";
import { formatTimestamp } from "../lib/format";
import { useApi, useAppState } from "../store/context";

const STATUS: Record<CheckStatus, { label: string; Icon: typeof CheckIcon }> = {
  pass: { label: "Pass", Icon: CheckIcon },
  warn: { label: "Warning", Icon: WarnIcon },
  fail: { label: "Fail", Icon: CrossIcon },
  skipped: { label: "Skipped", Icon: SkipIcon },
};

const DISTRO: Record<Distro, string> = {
  arch: "Arch Linux (or derivative)",
  debian: "Debian / Ubuntu",
  fedora: "Fedora",
  openSuse: "openSUSE",
  other: "Other / unknown",
};

export function DiagnosticsView() {
  const api = useApi();
  const { backend } = useAppState();
  const [report, setReport] = useState<DiagnosticReport | null>(null);
  const [error, setError] = useState<TuxApiError | null>(null);
  const [running, setRunning] = useState(false);

  const run = useCallback(async () => {
    setRunning(true);
    setError(null);
    try {
      setReport(await api.runDiagnostics());
    } catch (err) {
      setError(toTuxError(err));
    } finally {
      setRunning(false);
    }
  }, [api]);

  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- initial run on open
    void run();
  }, [run]);

  const counts = report?.checks.reduce<Record<CheckStatus, number>>(
    (acc, c) => ({ ...acc, [c.status]: acc[c.status] + 1 }),
    { pass: 0, warn: 0, fail: 0, skipped: 0 },
  );

  return (
    <div className="page">
      <header className="page-header page-header-row">
        <div>
          <h1>Diagnostics</h1>
          <p className="muted">
            Checks your OpenRazer setup. Suggested fixes are shown for you to run;{" "}
            <strong>TuxRazer never executes them</strong>.
          </p>
        </div>
        <button
          type="button"
          className="btn btn-primary"
          onClick={() => void run()}
          disabled={running}
        >
          {running ? "Running…" : "Run again"}
        </button>
      </header>

      <dl className="facts">
        <div>
          <dt>Backend</dt>
          <dd>
            {backend
              ? `${backend.backend} ${backend.version ?? ""} (${backend.available ? "available" : "unavailable"})`
              : "unknown"}
          </dd>
        </div>
        {report && (
          <>
            <div>
              <dt>Distribution</dt>
              <dd>{DISTRO[report.distro]}</dd>
            </div>
            <div>
              <dt>Generated</dt>
              <dd>{formatTimestamp(report.generatedAt)}</dd>
            </div>
          </>
        )}
      </dl>

      <ImagePrefsSetting />

      {error && <ErrorNotice error={error} onRetry={() => void run()} />}
      {!report && !error && (
        <div role="status" aria-busy="true" aria-label="Running diagnostics">
          <Skeleton lines={4} />
        </div>
      )}
      {report && counts && (
        <>
          <p className="muted" role="status">
            {counts.pass} passed, {counts.warn} warnings, {counts.fail} failed, {counts.skipped}{" "}
            skipped.
          </p>
          <ul className="check-list" aria-busy={running}>
            {report.checks.map((c) => {
              const { label, Icon } = STATUS[c.status];
              return (
                <li key={c.id} className={`check check-${c.status}`}>
                  <div className="check-head">
                    <span className={`status-pill status-${c.status}`}>
                      <Icon size={14} /> {label}
                    </span>
                    <h2 className="h3">{c.title}</h2>
                  </div>
                  <p>{c.detail}</p>
                  {c.fix && <FixView fix={c.fix} />}
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}

function FixView({ fix }: { fix: FixHint }) {
  const script = fix.commands.join("\n");
  return (
    <div className={`fix ${fix.requiresRoot ? "fix-root" : ""}`}>
      <p className="fix-summary">
        <strong>How to fix:</strong> {fix.summary}
      </p>
      {fix.requiresRoot && (
        <p className="root-warning">
          <WarnIcon size={14} /> Requires root. Run this yourself in a terminal after reading it.
        </p>
      )}
      {fix.commands.length > 0 && (
        <div className="command-block">
          <pre>
            <code>{script}</code>
          </pre>
          <CopyButton text={script} />
        </div>
      )}
    </div>
  );
}

function CopyButton({ text }: { text: string }) {
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setState("copied");
    } catch {
      setState("failed");
    }
  };
  return (
    <button type="button" className="btn btn-secondary btn-small" onClick={() => void copy()}>
      {state === "copied" ? "Copied" : state === "failed" ? "Copy failed: select manually" : "Copy"}
      <span className="sr-only" role="status">
        {state === "copied" ? "Commands copied to clipboard" : ""}
      </span>
    </button>
  );
}
