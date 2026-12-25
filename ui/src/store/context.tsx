// SPDX-License-Identifier: GPL-3.0-or-later
import { createContext, useContext, useSyncExternalStore, type ReactNode } from "react";
import type { TuxApi } from "../api/types";
import type { AppState, AppStore, DeviceEntry } from "./appStore";

const StoreContext = createContext<AppStore | null>(null);

export function StoreProvider({ store, children }: { store: AppStore; children: ReactNode }) {
  return <StoreContext.Provider value={store}>{children}</StoreContext.Provider>;
}

export function useStore(): AppStore {
  const store = useContext(StoreContext);
  if (!store) throw new Error("useStore must be used inside <StoreProvider>");
  return store;
}

export function useApi(): TuxApi {
  return useStore().api;
}

export function useAppState(): AppState {
  const store = useStore();
  return useSyncExternalStore(store.subscribe, store.getState, store.getState);
}

export function useSelectedEntry(): DeviceEntry | null {
  const s = useAppState();
  return s.devices.find((e) => e.device.id === s.selectedId) ?? null;
}
