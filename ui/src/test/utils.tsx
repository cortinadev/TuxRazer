// SPDX-License-Identifier: GPL-3.0-or-later
import { fireEvent, render, screen } from "@testing-library/react";
import type { ReactElement } from "react";
import { App } from "../App";
import { createMockApi, type MockApi } from "../api/mock";
import { AppStore } from "../store/appStore";
import { StoreProvider } from "../store/context";

export function setup(api: MockApi = createMockApi()) {
  const store = new AppStore(api);
  return { api, store };
}

export function renderWithStore(ui: ReactElement, store: AppStore) {
  return render(<StoreProvider store={store}>{ui}</StoreProvider>);
}

/** Renders the whole app on a fresh mock backend. */
export function renderApp(api: MockApi = createMockApi()) {
  const ctx = setup(api);
  const utils = renderWithStore(<App />, ctx.store);
  return { ...ctx, ...utils };
}

/** Selects a device page tab (Performance, Lighting, Buttons) once it appears. */
export async function openTab(name: string) {
  const tab = await screen.findByRole("tab", { name });
  fireEvent.click(tab);
  return tab;
}
