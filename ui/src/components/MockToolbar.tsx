// SPDX-License-Identifier: GPL-3.0-or-later
// Developer-only controls for the in-memory mock backend.
import { useReducer } from "react";
import { MOCK_IDS, REMAPPER_MODES, type MockControls, type RemapperMode } from "../api/mock";
import type { ErrorKind } from "../bindings/ErrorKind";
import { useAppState, useStore } from "../store/context";

const FAIL_KINDS: ErrorKind[] = ["timeout", "io", "invalid", "disconnected", "permissionDenied"];

export function MockToolbar({ controls }: { controls: MockControls }) {
  const store = useStore();
  const { devices } = useAppState();
  const [, rerender] = useReducer((n: number) => n + 1, 0);
  const flags = controls.flags;
  const nameOf = (id: string) => devices.find((d) => d.device.id === id)?.device.name ?? id;

  const act = (fn: () => void, reload = false) => {
    fn();
    rerender();
    if (reload) void store.load();
  };

  return (
    <details className="mock-toolbar">
      <summary>Mock backend controls</summary>
      <div className="mock-body">
        <label className="checkbox">
          <input
            type="checkbox"
            checked={flags.daemonDown}
            onChange={(e) => act(() => controls.setDaemonDown(e.target.checked))}
          />
          Daemon down
        </label>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={flags.permissionDenied}
            onChange={(e) => act(() => controls.setPermissionDenied(e.target.checked), true)}
          />
          Permission denied
        </label>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={flags.disconnected.includes(MOCK_IDS.dockedMouse)}
            onChange={(e) => act(() => controls.liftFromDock(e.target.checked))}
          />
          Lift mouse from dock
        </label>
        <fieldset>
          <legend>Connected</legend>
          {controls.allDeviceIds.map((id) => (
            <label key={id} className="checkbox">
              <input
                type="checkbox"
                checked={!flags.disconnected.includes(id)}
                onChange={(e) =>
                  act(() => (e.target.checked ? controls.reconnect(id) : controls.disconnect(id)))
                }
              />
              {nameOf(id)}
            </label>
          ))}
        </fieldset>
        <fieldset>
          <legend>input-remapper</legend>
          {REMAPPER_MODES.map((m) => (
            <label key={m.value} className="checkbox">
              <input
                type="radio"
                name="mock-remapper"
                value={m.value}
                checked={flags.remapper === m.value}
                onChange={() =>
                  act(() => {
                    controls.setRemapper(m.value satisfies RemapperMode);
                    store.invalidateRemap();
                  })
                }
              />
              {m.label}
            </label>
          ))}
        </fieldset>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={flags.presetStale}
            onChange={(e) =>
              act(() => {
                controls.setPresetStale(e.target.checked);
                store.invalidateRemap();
              })
            }
          />
          Applied remap preset is stale
        </label>
        <label className="field">
          <span>Fail next write with</span>
          <select
            value={flags.failNext ?? ""}
            onChange={(e) =>
              act(() => controls.failNextWrite((e.target.value || null) as ErrorKind | null))
            }
          >
            <option value="">(no failure)</option>
            {FAIL_KINDS.map((k) => (
              <option key={k} value={k}>
                {k}
              </option>
            ))}
          </select>
        </label>
      </div>
    </details>
  );
}
