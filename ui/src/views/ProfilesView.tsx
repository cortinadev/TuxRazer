// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useId, useState, type SyntheticEvent } from "react";
import { errorMessage, errorTitle, toTuxError, type TuxApiError } from "../api/errors";
import type { ApplyReport } from "../bindings/ApplyReport";
import type { Profile } from "../bindings/Profile";
import { ApplyReportView } from "../components/ApplyReportView";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Skeleton } from "../components/StateViews";
import { formatTimestamp } from "../lib/format";
import type { DeviceEntry } from "../store/appStore";
import { useApi, useAppState } from "../store/context";

function InlineError({ error }: { error: TuxApiError | null }) {
  if (!error) return null;
  return (
    <p className="inline-error" role="alert">
      <strong>{errorTitle(error.kind)}:</strong> {errorMessage(error)}
    </p>
  );
}

export function ProfilesView() {
  const api = useApi();
  const { devices } = useAppState();
  const connected = devices.filter((d) => d.connected);
  const [profiles, setProfiles] = useState<Profile[] | null>(null);
  const [error, setError] = useState<TuxApiError | null>(null);

  const reload = useCallback(async () => {
    try {
      setProfiles(await api.listProfiles());
      setError(null);
    } catch (err) {
      setError(toTuxError(err));
      setProfiles((p) => p ?? []);
    }
  }, [api]);

  useEffect(() => {
    // Initial fetch; setState happens after the await, not synchronously.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    void reload();
  }, [reload]);

  return (
    <div className="page">
      <header className="page-header">
        <h1>Profiles</h1>
        <p className="muted">
          A profile stores settings for one device. Applying writes only what differs from the
          device&apos;s current state.
        </p>
      </header>

      <SaveProfileForm devices={connected} onSaved={() => void reload()} />

      <section aria-labelledby="saved-profiles">
        <h2 id="saved-profiles">Saved profiles</h2>
        <InlineError error={error} />
        {profiles === null ? (
          <div role="status" aria-busy="true" aria-label="Loading profiles">
            <Skeleton lines={2} />
          </div>
        ) : profiles.length === 0 ? (
          <p className="muted">No profiles yet. Save the current settings of a device above.</p>
        ) : (
          <ul className="profile-list">
            {profiles.map((p) => (
              <ProfileItem
                key={p.id}
                profile={p}
                devices={devices}
                onChanged={() => void reload()}
              />
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}

function SaveProfileForm({ devices, onSaved }: { devices: DeviceEntry[]; onSaved: () => void }) {
  const api = useApi();
  const id = useId();
  const [deviceId, setDeviceId] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<TuxApiError | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const effectiveDevice = devices.some((d) => d.device.id === deviceId)
    ? deviceId
    : (devices[0]?.device.id ?? "");

  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    const trimmed = name.trim();
    if (!effectiveDevice || !trimmed) return;
    setBusy(true);
    setError(null);
    setSaved(null);
    try {
      const draft = await api.profileFromDevice(effectiveDevice, trimmed);
      const profile = await api.saveProfile(draft);
      setSaved(profile.name);
      setName("");
      onSaved();
    } catch (err) {
      setError(toTuxError(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="card" aria-labelledby={`${id}-h`}>
      <header className="card-header">
        <h2 id={`${id}-h`} className="h3">
          Save current settings as profile
        </h2>
      </header>
      <form className="card-body save-form" onSubmit={(e) => void submit(e)}>
        {devices.length === 0 ? (
          <p className="muted">Connect a device to save its settings.</p>
        ) : (
          <>
            <div className="field">
              <label htmlFor={`${id}-device`}>Device</label>
              <select
                id={`${id}-device`}
                value={effectiveDevice}
                onChange={(e) => setDeviceId(e.target.value)}
              >
                {devices.map((d) => (
                  <option key={d.device.id} value={d.device.id}>
                    {d.device.name}
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label htmlFor={`${id}-name`}>Profile name</label>
              <input
                id={`${id}-name`}
                type="text"
                value={name}
                maxLength={80}
                onChange={(e) => setName(e.target.value)}
                required
              />
            </div>
            <button type="submit" className="btn btn-primary" disabled={busy || !name.trim()}>
              {busy ? "Saving…" : "Save profile"}
            </button>
          </>
        )}
        <InlineError error={error} />
        {saved && (
          <p className="ok-text" role="status">
            Saved &ldquo;{saved}&rdquo;.
          </p>
        )}
      </form>
    </section>
  );
}

function ProfileItem({
  profile,
  devices,
  onChanged,
}: {
  profile: Profile;
  devices: DeviceEntry[];
  onChanged: () => void;
}) {
  const api = useApi();
  const id = useId();
  const connected = devices.filter((d) => d.connected);
  const target = devices.find((d) => d.device.id === profile.deviceId);
  const defaultTarget =
    target?.connected === true ? target.device.id : (connected[0]?.device.id ?? "");
  const [deviceId, setDeviceId] = useState<string | null>(null);
  const chosen = deviceId ?? defaultTarget;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<TuxApiError | null>(null);
  const [report, setReport] = useState<{ report: ApplyReport; deviceName: string } | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
    } catch (err) {
      setError(toTuxError(err));
    } finally {
      setBusy(false);
    }
  };

  const applyNow = () =>
    run(async () => {
      setReport(null);
      const r = await api.applyProfile(profile.id, chosen);
      const deviceName = devices.find((d) => d.device.id === chosen)?.device.name ?? chosen;
      setReport({ report: r, deviceName });
    });

  const rename = (e: SyntheticEvent) => {
    e.preventDefault();
    const next = renaming?.trim();
    if (!next) return;
    void run(async () => {
      await api.saveProfile({ ...profile, name: next });
      setRenaming(null);
      onChanged();
    });
  };

  const remove = () =>
    run(async () => {
      setConfirmDelete(false);
      await api.deleteProfile(profile.id);
      onChanged();
    });

  return (
    <li className="profile card" aria-labelledby={`${id}-name`}>
      <div className="profile-head">
        {renaming === null ? (
          <h3 id={`${id}-name`}>{profile.name}</h3>
        ) : (
          <form className="rename-form" onSubmit={rename}>
            <label htmlFor={`${id}-rename`} className="sr-only">
              New name for {profile.name}
            </label>
            <input
              id={`${id}-rename`}
              type="text"
              value={renaming}
              maxLength={80}
              onChange={(e) => setRenaming(e.target.value)}
              onKeyDown={(e) => e.key === "Escape" && setRenaming(null)}
              // eslint-disable-next-line jsx-a11y/no-autofocus -- user just asked to rename
              autoFocus
            />
            <button type="submit" className="btn btn-primary" disabled={busy || !renaming.trim()}>
              Save name
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => setRenaming(null)}>
              Cancel
            </button>
          </form>
        )}
        <p className="muted small" id={`${id}-meta`}>
          {profile.settings.length} setting{profile.settings.length === 1 ? "" : "s"} · for{" "}
          {target?.device.name ?? profile.deviceId ?? "any compatible device"} · updated{" "}
          {formatTimestamp(profile.updatedAt)}
        </p>
      </div>
      <div className="profile-actions">
        {connected.length > 0 ? (
          <>
            <label htmlFor={`${id}-target`} className="sr-only">
              Device to apply {profile.name} to
            </label>
            <select
              id={`${id}-target`}
              value={chosen}
              onChange={(e) => setDeviceId(e.target.value)}
            >
              {connected.map((d) => (
                <option key={d.device.id} value={d.device.id}>
                  {d.device.name}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy || !chosen}
              onClick={() => void applyNow()}
              aria-label={`Apply ${profile.name}`}
            >
              Apply
            </button>
          </>
        ) : (
          <span className="muted small">No device connected</span>
        )}
        <button
          type="button"
          className="btn btn-ghost"
          disabled={busy}
          onClick={() => setRenaming(profile.name)}
          aria-label={`Rename ${profile.name}`}
        >
          Rename
        </button>
        <button
          type="button"
          className="btn btn-ghost btn-danger-text"
          disabled={busy}
          onClick={() => setConfirmDelete(true)}
          aria-label={`Delete ${profile.name}`}
        >
          Delete
        </button>
      </div>
      <InlineError error={error} />
      {report && <ApplyReportView report={report.report} deviceName={report.deviceName} />}
      {confirmDelete && (
        <ConfirmDialog
          title="Delete profile?"
          confirmLabel="Delete"
          danger
          onConfirm={() => void remove()}
          onCancel={() => setConfirmDelete(false)}
        >
          <p>
            &ldquo;{profile.name}&rdquo; will be removed permanently. Device settings are not
            changed.
          </p>
        </ConfirmDialog>
      )}
    </li>
  );
}
