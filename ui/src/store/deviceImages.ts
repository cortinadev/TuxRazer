// SPDX-License-Identifier: GPL-3.0-or-later
// Opt-in product images: the user's preference and each device's image, kept
// apart from the main store. The backend downloads nothing while the
// preference is off; then `src` is null and the UI keeps the line-art.
import { useEffect, useSyncExternalStore } from "react";
import type { TuxApi } from "../api/types";
import type { DeviceImage } from "../bindings/DeviceImage";
import type { ImagePrefs } from "../bindings/ImagePrefs";
import { useApi } from "./context";

export interface ImagesState {
  /** null until loaded. */
  prefs: ImagePrefs | null;
  /** Per device id: absent = not loaded yet, null = the backend has none. */
  images: Readonly<Record<string, DeviceImage | null>>;
}

type Listener = () => void;

export class DeviceImageStore {
  private state: ImagesState = { prefs: null, images: {} };
  private readonly listeners = new Set<Listener>();
  private readonly pending = new Set<string>();
  private prefsPending = false;
  /** Bumped when the preference changes, so older replies are dropped. */
  private generation = 0;

  constructor(private readonly api: TuxApi) {}

  getState = (): ImagesState => this.state;

  subscribe = (listener: Listener): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  private set(patch: Partial<ImagesState>): void {
    this.state = { ...this.state, ...patch };
    for (const l of [...this.listeners]) l();
  }

  ensurePrefs(): void {
    if (this.state.prefs || this.prefsPending) return;
    this.prefsPending = true;
    this.api
      .imagePrefs()
      .then((prefs) => this.set({ prefs }))
      .catch((err: unknown) => console.warn("Cannot read the image preference", err))
      .finally(() => {
        this.prefsPending = false;
      });
  }

  ensureImage(deviceId: string): void {
    if (deviceId in this.state.images || this.pending.has(deviceId)) return;
    const gen = this.generation;
    this.pending.add(deviceId);
    this.api
      .deviceImage(deviceId)
      .then((image) => {
        if (gen !== this.generation) return;
        this.set({ images: { ...this.state.images, [deviceId]: image } });
      })
      // Not cached: asked again when the device page is opened again.
      .catch((err: unknown) => console.warn("Cannot read the device image", err))
      .finally(() => this.pending.delete(deviceId));
  }

  /** Saves the choice; images are fetched again with the new preference. */
  async setEnabled(enabled: boolean): Promise<void> {
    const prefs = await this.api.setImagePrefs(enabled);
    this.generation += 1;
    this.pending.clear();
    this.set({ prefs, images: {} });
  }
}

const stores = new WeakMap<TuxApi, DeviceImageStore>();

export function imageStoreFor(api: TuxApi): DeviceImageStore {
  let s = stores.get(api);
  if (!s) {
    s = new DeviceImageStore(api);
    stores.set(api, s);
  }
  return s;
}

/** The preference (loaded on first use) and the store to change it. */
export function useImagePrefs(): { prefs: ImagePrefs | null; store: DeviceImageStore } {
  const store = imageStoreFor(useApi());
  const { prefs } = useSyncExternalStore(store.subscribe, store.getState, store.getState);
  useEffect(() => store.ensurePrefs(), [store]);
  return { prefs, store };
}

/**
 * A device's image (undefined while loading, null when it has none) plus the
 * preference. Only `image.src` means a picture can be shown.
 */
export function useDeviceImage(deviceId: string): {
  image: DeviceImage | null | undefined;
  prefs: ImagePrefs | null;
  store: DeviceImageStore;
} {
  const { prefs, store } = useImagePrefs();
  const image = useSyncExternalStore(
    store.subscribe,
    () => store.getState().images[deviceId],
    () => store.getState().images[deviceId],
  );
  useEffect(() => {
    if (image === undefined) store.ensureImage(deviceId);
  }, [store, deviceId, image]);
  return { image, prefs, store };
}
