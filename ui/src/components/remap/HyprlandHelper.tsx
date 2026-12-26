// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, useState } from "react";
import type { Binding } from "../../bindings/Binding";
import type { RemapInput } from "../../bindings/RemapInput";
import { hyprlandSuggestions, hyprlandWarnings } from "../../lib/remap";

/**
 * Suggested `bind =` lines for the combos a profile sends. They are templates
 * for the user to edit and copy; TuxRazer never writes Hyprland's config.
 */
export function HyprlandHelper({
  bindings,
  inputs,
}: {
  bindings: readonly Binding[];
  inputs: readonly RemapInput[];
}) {
  const id = useId();
  const suggestions = hyprlandSuggestions(bindings, inputs);
  const warnings = hyprlandWarnings(bindings, inputs);
  const [edits, setEdits] = useState<Record<string, string>>({});
  const [copied, setCopied] = useState<string | null>(null);
  const [copyError, setCopyError] = useState(false);

  if (suggestions.length === 0 && warnings.length === 0) return null;

  const lineOf = (key: string, fallback: string) => edits[key] ?? fallback;

  const copy = async (key: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(key);
      setCopyError(false);
    } catch {
      setCopyError(true);
      setCopied(null);
    }
  };

  const all = suggestions.map((s) => lineOf(s.key, s.line)).join("\n");

  return (
    <section className="card hypr-helper" aria-labelledby={`${id}-h`}>
      <header className="card-header">
        <h3 id={`${id}-h`} className="h3">
          Hyprland shortcuts
        </h3>
      </header>
      <div className="card-body">
        <p className="muted small">
          These buttons send key combinations. To make them do something, add lines like these to{" "}
          <code>~/.config/hypr/hyprland.conf</code>. Edit the action after the key to taste;
          TuxRazer does not change your configuration.
        </p>
        {warnings.length > 0 && (
          <ul className="hypr-warnings" aria-label="Combos without a suggestion">
            {warnings.map((w) => (
              <li key={w.key} className="small">
                <strong>{w.source}:</strong> {w.message}
              </li>
            ))}
          </ul>
        )}
        {suggestions.length > 0 && (
          <ul className="hypr-lines">
            {suggestions.map((s) => {
              const value = lineOf(s.key, s.line);
              return (
                <li key={s.key} className="hypr-line">
                  <label htmlFor={`${id}-${s.key}`} className="small">
                    {s.source}
                  </label>
                  <div className="hypr-line-row">
                    <input
                      id={`${id}-${s.key}`}
                      type="text"
                      className="mono-input"
                      spellCheck={false}
                      value={value}
                      onChange={(e) => setEdits((m) => ({ ...m, [s.key]: e.target.value }))}
                    />
                    <button
                      type="button"
                      className="btn btn-secondary btn-small"
                      aria-label={`Copy line for ${s.source}`}
                      onClick={() => void copy(s.key, value)}
                    >
                      {copied === s.key ? "Copied" : "Copy"}
                    </button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
        {suggestions.length > 0 && (
          <div className="card-actions">
            <button
              type="button"
              className="btn btn-ghost btn-small"
              onClick={() => void copy("__all", all)}
            >
              {copied === "__all" ? "Copied all" : "Copy all"}
            </button>
          </div>
        )}
        <p className="sr-only" role="status">
          {copied ? "Copied to the clipboard." : ""}
        </p>
        {copyError && (
          <p className="field-error" role="alert">
            Could not access the clipboard. Select the text and copy it manually.
          </p>
        )}
      </div>
    </section>
  );
}
