// SPDX-License-Identifier: GPL-3.0-or-later
import { errorMessage, errorTitle } from "../api/errors";
import type { ApplyReport } from "../bindings/ApplyReport";
import { describeChange } from "../lib/format";
import { CheckIcon, CrossIcon, SkipIcon } from "./icons";

export function ApplyReportView({
  report,
  deviceName,
}: {
  report: ApplyReport;
  deviceName: string;
}) {
  const { applied, unchanged, failed } = report;
  const summary =
    failed.length > 0
      ? `Applied with ${failed.length} failure${failed.length === 1 ? "" : "s"}`
      : "Profile applied";
  return (
    <section
      className={`apply-report ${failed.length ? "has-failures" : ""}`}
      aria-label={`Apply report for ${deviceName}`}
      role="status"
    >
      <h4>
        {summary} to {deviceName}: {applied.length} applied, {unchanged.length} unchanged,{" "}
        {failed.length} failed.
      </h4>
      {applied.length > 0 && (
        <div>
          <h5>
            <CheckIcon size={14} /> Applied ({applied.length})
          </h5>
          <ul>
            {applied.map((c, i) => (
              <li key={i}>{describeChange(c)}</li>
            ))}
          </ul>
        </div>
      )}
      {unchanged.length > 0 && (
        <div>
          <h5>
            <SkipIcon size={14} /> Unchanged, already set ({unchanged.length})
          </h5>
          <ul>
            {unchanged.map((c, i) => (
              <li key={i}>{describeChange(c)}</li>
            ))}
          </ul>
        </div>
      )}
      {failed.length > 0 && (
        <div>
          <h5>
            <CrossIcon size={14} /> Failed ({failed.length})
          </h5>
          <ul>
            {failed.map((f, i) => (
              <li key={i}>
                {describeChange(f.change)}: <strong>{errorTitle(f.error.kind)}</strong>,{" "}
                {errorMessage(f.error)}
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}
