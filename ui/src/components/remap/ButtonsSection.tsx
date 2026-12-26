// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useId, useState } from "react";
import { errorMessage, errorTitle, toTuxError, type TuxApiError } from "../../api/errors";
import type { Device } from "../../bindings/Device";
import type { DeviceRemapState } from "../../bindings/DeviceRemapState";
import type { RemapAction } from "../../bindings/RemapAction";
import type { RemapInput } from "../../bindings/RemapInput";
import type { RemapProfile } from "../../bindings/RemapProfile";
import type { RemapStatus } from "../../bindings/RemapStatus";
import { isMouseDiagramInput } from "../../lib/mouseLayout";
import {
  LEFT,
  injectionLabel,
  newRemapProfile,
  profileChanged,
  profileIssues,
  setBinding,
} from "../../lib/remap";
import { useApi, useAppState } from "../../store/context";
import { ConfirmDialog } from "../ConfirmDialog";
import { BindingEditor } from "./BindingEditor";
import { HyprlandHelper } from "./HyprlandHelper";
import { KeyInputList, MouseInputList } from "./InputList";
import { NameDialog, ProfileBar } from "./ProfileBar";
import { RemapStatusBanner } from "./RemapStatusBanner";

type Confirm =
  { kind: "left"; input: RemapInput } | { kind: "discard"; then: () => void } | { kind: "delete" };

function InlineError({ error }: { error: TuxApiError | null }) {
  if (!error) return null;
  return (
    <p className="inline-error" role="alert">
      <strong>{errorTitle(error.kind)}:</strong> {errorMessage(error)}
    </p>
  );
}

/**
 * "Buttons" section of the device page: remap profiles for this device, edited
 * as a local draft and applied through input-remapper only on request.
 */
export function ButtonsSection({
  device,
  onAvailableChange,
}: {
  device: Device;
  /** Reports whether the section has something to show (inputs, or a load error). */
  onAvailableChange?: (available: boolean) => void;
}) {
  const api = useApi();
  const { remapRevision } = useAppState();
  const headingId = useId();
  const [status, setStatus] = useState<RemapStatus | null>(null);
  const [remap, setRemap] = useState<DeviceRemapState | null>(null);
  const [profiles, setProfiles] = useState<RemapProfile[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState<RemapProfile | null>(null);
  const [loadError, setLoadError] = useState<TuxApiError | null>(null);
  const [error, setError] = useState<TuxApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [editing, setEditing] = useState<RemapInput | null>(null);
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [naming, setNaming] = useState<"new" | "rename" | null>(null);
  /** updatedAt of each profile as applied in this session. */
  const [appliedVersion, setAppliedVersion] = useState<Record<string, string>>({});

  const choose = useCallback((list: RemapProfile[], id: string | null) => {
    const p = list.find((x) => x.id === id) ?? list[0] ?? null;
    setSelectedId(p?.id ?? null);
    setDraft(p ? structuredClone(p) : null);
  }, []);

  const load = useCallback(async () => {
    try {
      const [st, rs, list] = await Promise.all([
        api.remapStatus(),
        api.deviceRemapState(device.id),
        api.listRemapProfiles(device.id),
      ]);
      setStatus(st);
      setRemap(rs);
      setProfiles(list);
      setLoadError(null);
      return { rs, list };
    } catch (err) {
      setLoadError(toTuxError(err));
      return null;
    }
  }, [api, device.id]);

  // First load picks the active profile; later reloads keep the selection/draft.
  useEffect(() => {
    let cancelled = false;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- initial fetch; state is set after the await
    void load().then((r) => {
      if (!cancelled && r) choose(r.list, r.rs.activeProfileId);
    });
    return () => {
      cancelled = true;
    };
  }, [load, choose]);

  const recheck = useCallback(async () => {
    try {
      const [st, rs] = await Promise.all([api.remapStatus(), api.deviceRemapState(device.id)]);
      setStatus(st);
      setRemap(rs);
    } catch (err) {
      setLoadError(toTuxError(err));
    }
  }, [api, device.id]);

  // External changes (mock toolbar) and returning to the window re-check status.
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- re-fetch on revision bump
    if (remapRevision > 0) void recheck();
  }, [remapRevision, recheck]);
  useEffect(() => {
    const onFocus = () => void recheck();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [recheck]);

  const available = Boolean(loadError && !remap) || Boolean(remap && status && remap.inputs.length);
  useEffect(() => {
    onAvailableChange?.(available);
  }, [available, onAvailableChange]);

  if (loadError && !remap) {
    return (
      <section className="card buttons-section" aria-labelledby={headingId}>
        <header className="card-header">
          <h2 id={headingId} className="h3">
            Buttons
          </h2>
        </header>
        <div className="card-body">
          <InlineError error={loadError} />
          <button type="button" className="btn btn-secondary" onClick={() => void load()}>
            Retry
          </button>
        </div>
      </section>
    );
  }
  if (!remap || !status || remap.inputs.length === 0) return null;

  const inputs = remap.inputs;
  const saved = profiles.find((p) => p.id === selectedId) ?? null;
  const dirty = Boolean(draft && saved && profileChanged(draft, saved));
  const issues = draft ? profileIssues(draft, inputs, status) : [];
  const running = status.installed && status.daemonRunning;
  const active = profiles.find((p) => p.id === remap.activeProfileId) ?? null;
  const injection = injectionLabel(remap.injectionState);
  const isActive = remap.activeProfileId !== null || remap.injectionState === "RUNNING";
  const staleApplied =
    saved !== null &&
    saved.id === remap.activeProfileId &&
    appliedVersion[saved.id] !== undefined &&
    appliedVersion[saved.id] !== saved.updatedAt;
  const changed = new Set(
    inputs
      .map((i) => i.code)
      .filter((code) => {
        const a = draft?.bindings.find((b) => b.input === code);
        const b = saved?.bindings.find((x) => x.input === code);
        return JSON.stringify(a?.action) !== JSON.stringify(b?.action);
      }),
  );

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      await fn();
    } catch (err) {
      setError(toTuxError(err));
    } finally {
      setBusy(false);
    }
  };

  const guard = (then: () => void) => {
    if (dirty) setConfirm({ kind: "discard", then });
    else then();
  };

  const storeSaved = (p: RemapProfile) => {
    setProfiles((list) => {
      const rest = list.filter((x) => x.id !== p.id);
      return [...rest, p].sort((a, b) => a.name.localeCompare(b.name));
    });
  };

  const saveDraft = async (): Promise<RemapProfile | null> => {
    if (!draft) return null;
    const p = await api.saveRemapProfile(draft);
    storeSaved(p);
    setDraft(structuredClone(p));
    return p;
  };

  const save = () =>
    run(async () => {
      const p = await saveDraft();
      if (p) setMessage(`Saved “${p.name}”. Not applied: press Save and apply to use it.`);
    });

  const saveAndApply = () =>
    run(async () => {
      const p = dirty ? await saveDraft() : saved;
      if (!p) return;
      const rs = await api.applyRemapProfile(p.id);
      setRemap(rs);
      setAppliedVersion((m) => ({ ...m, [p.id]: p.updatedAt }));
      setMessage(`“${p.name}” is applied.`);
    });

  const stop = () =>
    run(async () => {
      setRemap(await api.stopRemap(device.id));
      setMessage("Remapping stopped. The device behaves as normal.");
    });

  const create = (name: string) =>
    run(async () => {
      setNaming(null);
      const p = await api.saveRemapProfile(newRemapProfile(device.id, name));
      storeSaved(p);
      setSelectedId(p.id);
      setDraft(structuredClone(p));
    });

  const rename = (name: string) =>
    run(async () => {
      setNaming(null);
      if (!saved) return;
      const p = await api.saveRemapProfile({ ...saved, name });
      storeSaved(p);
      setDraft((d) => (d ? { ...d, name: p.name, updatedAt: p.updatedAt } : d));
    });

  const duplicate = () =>
    run(async () => {
      if (!saved) return;
      const copy = newRemapProfile(
        device.id,
        `${saved.name} (copy)`,
        structuredClone(saved.bindings),
      );
      const p = await api.saveRemapProfile(copy);
      storeSaved(p);
      setSelectedId(p.id);
      setDraft(structuredClone(p));
    });

  const remove = () =>
    run(async () => {
      setConfirm(null);
      if (!saved) return;
      await api.deleteRemapProfile(saved.id);
      const list = profiles.filter((p) => p.id !== saved.id);
      setProfiles(list);
      choose(list, remap.activeProfileId === saved.id ? null : remap.activeProfileId);
      setRemap(await api.deviceRemapState(device.id));
    });

  const setAction = (input: string, action: RemapAction | null) =>
    setDraft((d) => (d ? { ...d, bindings: setBinding(d.bindings, input, action) } : d));

  const edit = (input: RemapInput) => {
    if (input.code === LEFT) setConfirm({ kind: "left", input });
    else setEditing(input);
  };

  const List = inputs.every(isMouseDiagramInput) ? MouseInputList : KeyInputList;
  const hasDpiInputs = inputs.some((i) => i.requiresDriverMode);

  const reapply = () =>
    run(async () => {
      if (!remap.activeProfileId) return;
      const rs = await api.applyRemapProfile(remap.activeProfileId);
      setRemap(rs);
      setMessage(`“${active?.name ?? "The profile"}” is applied again.`);
    });

  return (
    <section className="card buttons-section" aria-labelledby={headingId}>
      <header className="card-header">
        <h2 id={headingId} className="h3">
          Buttons
        </h2>
        <span
          className={`badge badge-${injection.tone === "ok" ? "ok" : injection.tone === "fail" ? "fail" : "pending"}`}
          role="status"
          aria-label={`Remapping: ${injection.text}${active ? `, profile ${active.name}` : ""}`}
        >
          {injection.text}
          {active && injection.tone === "ok" ? `: ${active.name}` : ""}
        </span>
      </header>
      <p className="card-hint muted small">
        Remap buttons and keys to other keys, combinations, macros or gestures. Changes apply only
        when you press Save and apply, and you can stop remapping at any time.
      </p>
      <div className="card-body">
        <RemapStatusBanner status={status} group={remap.group} onRecheck={() => void recheck()} />
        {remap.presetStale && remap.activeProfileId && (
          <div className="banner remap-stale" role="status">
            <p className="banner-text">
              <strong>The applied profile is out of date.</strong> This device changed since
              {active ? ` “${active.name}”` : " the profile"} was applied (for example after a
              driver update), so some bindings may no longer work. Apply it again to update it.
            </p>
            <div className="banner-actions">
              <button
                type="button"
                className="btn btn-secondary"
                disabled={busy || !running}
                onClick={() => void reapply()}
              >
                Re-apply
              </button>
            </div>
          </div>
        )}
        {hasDpiInputs && remap.driverMode !== null && (
          <p className="muted small driver-mode-state" role="status">
            <span className={`status-dot${remap.driverMode ? " is-on" : ""}`} aria-hidden="true" />
            {remap.driverMode
              ? "DPI button: driver mode (TuxRazer handles it while remapping)"
              : "DPI button: normal mode (the mouse cycles DPI itself)"}
          </p>
        )}
        {remap.dpiCycleNote && (
          <p className="muted small dpi-cycle-note" role="note">
            {remap.dpiCycleNote}
          </p>
        )}
        <ProfileBar
          profiles={profiles}
          selectedId={selectedId}
          activeId={remap.activeProfileId}
          disabled={busy}
          onSelect={(id) => guard(() => choose(profiles, id))}
          onNew={() => guard(() => setNaming("new"))}
          onRename={() => setNaming("rename")}
          onDuplicate={() => guard(() => void duplicate())}
          onDelete={() => setConfirm({ kind: "delete" })}
        />
        {!draft ? (
          <p className="muted">
            No remap profiles for this device yet. Create one to start remapping.
          </p>
        ) : (
          <>
            <List
              deviceId={device.id}
              inputs={inputs}
              bindings={draft.bindings}
              changed={changed}
              disabled={busy}
              onEdit={edit}
              onReset={(i) => setAction(i.code, null)}
            />
            {issues.length > 0 && (
              <ul className="inline-error remap-issues" aria-label="Problems to fix before saving">
                {issues.map((i) => (
                  <li key={`${i.input ?? ""}:${i.message}`}>{i.message}</li>
                ))}
              </ul>
            )}
            <HyprlandHelper bindings={draft.bindings} inputs={inputs} />
          </>
        )}
        <InlineError error={error} />
        {message && (
          <p className="ok-text" role="status">
            {message}
          </p>
        )}
        {staleApplied && !dirty && (
          <p className="muted small" role="status">
            The saved version differs from what is applied. Press Save and apply to update it.
          </p>
        )}
      </div>
      <footer className="card-footer">
        <span className={`badge ${dirty ? "badge-pending" : ""}`} role="status" aria-live="polite">
          {draft ? (dirty ? "Unsaved changes" : "All changes saved") : ""}
        </span>
        <div className="card-actions">
          <button
            type="button"
            className="btn btn-ghost"
            disabled={busy || !isActive || !running}
            onClick={() => void stop()}
          >
            Stop remapping
          </button>
          <button
            type="button"
            className="btn btn-ghost"
            disabled={busy || !dirty}
            onClick={() => saved && setDraft(structuredClone(saved))}
          >
            Discard changes
          </button>
          <button
            type="button"
            className="btn btn-secondary"
            disabled={busy || !dirty || issues.length > 0}
            onClick={() => void save()}
          >
            Save
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={busy || !draft || issues.length > 0 || !running}
            title={running ? undefined : "input-remapper must be running to apply"}
            onClick={() => void saveAndApply()}
          >
            {busy ? "Working…" : "Save and apply"}
          </button>
        </div>
      </footer>

      {editing && draft && (
        <BindingEditor
          input={editing}
          action={draft.bindings.find((b) => b.input === editing.code)?.action ?? null}
          bindings={draft.bindings}
          status={status}
          onClose={() => setEditing(null)}
          onSave={(action) => {
            setAction(editing.code, action);
            setEditing(null);
          }}
        />
      )}
      {naming && (
        <NameDialog
          title={naming === "new" ? "New remap profile" : "Rename remap profile"}
          initial={naming === "rename" ? (saved?.name ?? "") : ""}
          confirmLabel={naming === "new" ? "Create" : "Rename"}
          onClose={() => setNaming(null)}
          onSubmit={(name) => void (naming === "new" ? create(name) : rename(name))}
        />
      )}
      {confirm?.kind === "left" && (
        <ConfirmDialog
          title="Remap the left button?"
          confirmLabel="Remap anyway"
          onCancel={() => setConfirm(null)}
          onConfirm={() => {
            setEditing(confirm.input);
            setConfirm(null);
          }}
        >
          <p>
            The left button is your primary click. If you remap it, keep another way to click (for
            example the right button) until you have checked the result. You can always press Stop
            remapping.
          </p>
        </ConfirmDialog>
      )}
      {confirm?.kind === "discard" && (
        <ConfirmDialog
          title="Discard unsaved changes?"
          confirmLabel="Discard"
          danger
          onCancel={() => setConfirm(null)}
          onConfirm={() => {
            const then = confirm.then;
            setConfirm(null);
            then();
          }}
        >
          <p>Your edits to &ldquo;{draft?.name}&rdquo; have not been saved.</p>
        </ConfirmDialog>
      )}
      {confirm?.kind === "delete" && saved && (
        <ConfirmDialog
          title="Delete remap profile?"
          confirmLabel="Delete"
          danger
          onCancel={() => setConfirm(null)}
          onConfirm={() => void remove()}
        >
          <p>
            &ldquo;{saved.name}&rdquo; will be removed permanently.
            {saved.id === remap.activeProfileId && " It is applied now, so remapping stops."}
          </p>
        </ConfirmDialog>
      )}
    </section>
  );
}
