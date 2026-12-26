// SPDX-License-Identifier: GPL-3.0-or-later
// Small external store (consumed with useSyncExternalStore). State is replaced
// immutably on every change so snapshots can be compared by reference.
import { toTuxError, type TuxApiError } from "../api/errors";
import type { TuxApi } from "../api/types";
import type { BackendStatus } from "../bindings/BackendStatus";
import type { Device } from "../bindings/Device";
import type { DeviceEvent } from "../bindings/DeviceEvent";
import type { DeviceState } from "../bindings/DeviceState";
import type { SettingChange } from "../bindings/SettingChange";
import type { ZoneState } from "../bindings/ZoneState";
import { zonesCoveredByMain } from "../lib/capabilities";

export type View = "devices" | "profiles" | "diagnostics";

export interface DeviceEntry {
  device: Device;
  /** False after a `removed` event or a `disconnected` error; last state is kept. */
  connected: boolean;
  state: DeviceState | null;
  stateError: TuxApiError | null;
  loadingState: boolean;
  /**
   * Zones repainted by a write to `main` ("All LEDs") whose reported state may
   * be outdated: the daemon caches per-zone state, so it keeps reporting the
   * zone's previous effect. Each entry is the reported state at that moment;
   * the mark clears when the zone is applied or the reported value changes.
   */
  staleZones: ZoneState[];
}

export interface AppState {
  /** "loading" only until the first load finishes (or on explicit retry). */
  phase: "loading" | "ready";
  backend: BackendStatus | null;
  backendDown: boolean;
  /** Error from backend_status / list_devices that is not "backend down". */
  listError: TuxApiError | null;
  devices: DeviceEntry[];
  selectedId: string | null;
  view: View;
  /**
   * Bumped when something outside the remap UI may have changed
   * input-remapper's state (e.g. the mock toolbar); remap views re-fetch.
   */
  remapRevision: number;
}

type Listener = () => void;

export const initialState: AppState = {
  phase: "loading",
  backend: null,
  backendDown: false,
  listError: null,
  devices: [],
  selectedId: null,
  view: "devices",
  remapRevision: 0,
};

export class AppStore {
  private state: AppState = initialState;
  private readonly listeners = new Set<Listener>();
  private loadGeneration = 0;

  constructor(readonly api: TuxApi) {}

  getState = (): AppState => this.state;

  subscribe = (listener: Listener): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  private set(patch: Partial<AppState> | ((s: AppState) => Partial<AppState>)): void {
    const p = typeof patch === "function" ? patch(this.state) : patch;
    this.state = { ...this.state, ...p };
    for (const l of [...this.listeners]) l();
  }

  private updateEntry(id: string, fn: (e: DeviceEntry) => DeviceEntry): void {
    this.set((s) => ({ devices: s.devices.map((e) => (e.device.id === id ? fn(e) : e)) }));
  }

  /** Subscribes to backend events and performs the first load. Returns a cleanup. */
  start(): () => void {
    const unsubscribe = this.api.onDeviceEvent((e) => this.handleEvent(e));
    void this.load();
    return unsubscribe;
  }

  setView = (view: View): void => this.set({ view });

  invalidateRemap = (): void => this.set((s) => ({ remapRevision: s.remapRevision + 1 }));

  select = (id: string): void => this.set({ selectedId: id, view: "devices" });

  /** (Re)loads backend status, devices and their states. */
  load = async (): Promise<void> => {
    const gen = ++this.loadGeneration;
    const stale = () => gen !== this.loadGeneration;
    this.set({ phase: "loading", listError: null });

    let backend: BackendStatus;
    try {
      backend = await this.api.backendStatus();
    } catch (err) {
      if (stale()) return;
      const e = toTuxError(err);
      this.set({
        phase: "ready",
        backend: null,
        backendDown: e.kind === "backendUnavailable",
        listError: e.kind === "backendUnavailable" ? null : e,
      });
      return;
    }
    if (stale()) return;
    if (!backend.available) {
      this.set({ phase: "ready", backend, backendDown: true });
      return;
    }

    let devices: Device[];
    try {
      devices = await this.api.listDevices();
    } catch (err) {
      if (stale()) return;
      const e = toTuxError(err);
      this.set({
        phase: "ready",
        backend,
        backendDown: e.kind === "backendUnavailable",
        listError: e.kind === "backendUnavailable" ? null : e,
        devices: [],
      });
      return;
    }
    if (stale()) return;

    this.set((s) => {
      const entries: DeviceEntry[] = devices.map((device) => {
        const prev = s.devices.find((e) => e.device.id === device.id);
        return {
          device,
          connected: true,
          state: prev?.state ?? null,
          stateError: null,
          loadingState: true,
          staleZones: prev?.staleZones ?? [],
        };
      });
      const selectedId =
        s.selectedId && entries.some((e) => e.device.id === s.selectedId)
          ? s.selectedId
          : (entries[0]?.device.id ?? null);
      return {
        phase: "ready",
        backend,
        backendDown: false,
        listError: null,
        devices: entries,
        selectedId,
      };
    });
    await Promise.all(devices.map((d) => this.refreshDevice(d.id)));
  };

  /** Re-reads one device's state. Never throws; errors land on the entry. */
  refreshDevice = async (id: string): Promise<DeviceState | null> => {
    this.updateEntry(id, (e) => ({ ...e, loadingState: true }));
    try {
      const state = await this.api.deviceState(id);
      this.updateEntry(id, (e) => ({
        ...e,
        state,
        stateError: null,
        loadingState: false,
        staleZones: pruneStale(e.staleZones, state),
      }));
      return state;
    } catch (err) {
      const e = toTuxError(err);
      this.noteError(e, id);
      this.updateEntry(id, (entry) => ({ ...entry, stateError: e, loadingState: false }));
      return null;
    }
  };

  /**
   * Writes one setting. On failure the device state is re-read (so the UI
   * reverts to what the hardware reports) and the normalized error rethrown.
   */
  applySetting = async (id: string, change: SettingChange): Promise<DeviceState> => {
    try {
      const state = await this.api.applySetting(id, change);
      // Connection state is owned by events and list refreshes: a write that
      // resolves after the device was removed must not resurrect it.
      this.updateEntry(id, (e) =>
        e.connected
          ? { ...e, state, stateError: null, staleZones: staleAfterApply(e, change, state) }
          : e,
      );
      return state;
    } catch (err) {
      const e = toTuxError(err);
      this.noteError(e, id);
      if (e.kind !== "disconnected" && e.kind !== "backendUnavailable") {
        await this.refreshDevice(id);
      }
      throw e;
    }
  };

  private noteError(e: TuxApiError, id: string): void {
    if (e.kind === "disconnected") this.updateEntry(id, (x) => ({ ...x, connected: false }));
    if (e.kind === "backendUnavailable") this.set({ backendDown: true });
  }

  handleEvent = (event: DeviceEvent): void => {
    switch (event.kind) {
      case "added": {
        const { device } = event;
        this.set((s) => {
          const exists = s.devices.some((e) => e.device.id === device.id);
          const devices = exists
            ? s.devices.map((e) =>
                e.device.id === device.id ? { ...e, device, connected: true, stateError: null } : e,
              )
            : [
                ...s.devices,
                {
                  device,
                  connected: true,
                  state: null,
                  stateError: null,
                  loadingState: true,
                  staleZones: [],
                },
              ];
          return { devices, selectedId: s.selectedId ?? device.id };
        });
        void this.refreshDevice(device.id);
        return;
      }
      case "removed":
        this.updateEntry(event.id, (e) => ({ ...e, connected: false }));
        return;
      case "stateChanged":
        this.updateEntry(event.id, (e) => ({
          ...e,
          state: event.state,
          stateError: null,
          staleZones: pruneStale(e.staleZones, event.state),
        }));
        return;
      case "backendDown":
        this.set({ backendDown: true, backend: event.status });
        return;
      case "backendUp":
        this.set({ backend: event.status });
        void this.load();
        return;
    }
  };
}

const sameJson = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

function reportedZone(state: DeviceState, zone: ZoneState["zone"]): ZoneState {
  return state.lighting.find((z) => z.zone === zone) ?? { zone, brightness: null, effect: null };
}

/** Keeps only the stale marks whose zone still reports the value it had when marked. */
function pruneStale(stale: ZoneState[], state: DeviceState): ZoneState[] {
  if (stale.length === 0) return stale;
  return stale.filter((m) => sameJson(reportedZone(state, m.zone), m));
}

/** Stale marks after a successful write of `change` that produced `state`. */
function staleAfterApply(entry: DeviceEntry, change: SettingChange, state: DeviceState) {
  if (change.kind !== "effect" && change.kind !== "brightness") {
    return pruneStale(entry.staleZones, state);
  }
  // Applying a zone directly makes its reported state trustworthy again.
  const kept = pruneStale(
    entry.staleZones.filter((m) => m.zone !== change.zone),
    state,
  );
  if (change.zone !== "main") return kept;
  // A write to "All LEDs" repaints every other zone without updating what the
  // daemon reports for them. No extra writes: just flag them.
  const covered = zonesCoveredByMain(entry.device.capabilities);
  return [
    ...kept.filter((m) => !covered.includes(m.zone)),
    ...covered.map((zone) => reportedZone(state, zone)),
  ];
}
