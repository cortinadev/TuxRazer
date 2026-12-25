// SPDX-License-Identifier: GPL-3.0-or-later
import { createMockApi } from "./mock";
import { createTauriApi } from "./tauri";
import type { TuxApi } from "./types";

export type { TuxApi } from "./types";
export { TuxApiError, toTuxError, errorTitle } from "./errors";

/**
 * Picks the Tauri backend when running inside the Tauri webview, otherwise the
 * in-memory mock. `?mock=1` forces the mock (e.g. for demos inside Tauri).
 */
export function selectApiKind(
  win: { location: { search: string }; __TAURI_INTERNALS__?: unknown } = window,
): "tauri" | "mock" {
  const params = new URLSearchParams(win.location.search);
  if (params.get("mock") === "1") return "mock";
  return "__TAURI_INTERNALS__" in win ? "tauri" : "mock";
}

export function createApi(kind: "tauri" | "mock" = selectApiKind()): TuxApi {
  return kind === "tauri" ? createTauriApi() : createMockApi({ latencyMs: 250 });
}
