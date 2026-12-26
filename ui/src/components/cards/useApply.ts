// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useState } from "react";
import { toTuxError, type TuxApiError } from "../../api/errors";
import type { SettingChange } from "../../bindings/SettingChange";
import { useStore } from "../../store/context";

export type ApplyStatus = "idle" | "applying" | "applied" | "error";

/**
 * Explicit-apply flow shared by every settings card. Changes are written in
 * order (`AppStore.applyChanges`); on the first failure the store has
 * already re-read the device, so the caller drops its draft and the card
 * shows the real (reverted) state.
 */
export function useApply(deviceId: string) {
  const store = useStore();
  const [status, setStatus] = useState<ApplyStatus>("idle");
  const [error, setError] = useState<TuxApiError | null>(null);

  const apply = useCallback(
    async (changes: SettingChange[], onSettled: () => void): Promise<boolean> => {
      if (changes.length === 0) return true;
      setStatus("applying");
      setError(null);
      try {
        // In order; a write to All LEDs also re-applies the zone overrides.
        await store.applyChanges(deviceId, changes);
        setStatus("applied");
        return true;
      } catch (err) {
        setError(toTuxError(err));
        setStatus("error");
        return false;
      } finally {
        onSettled();
      }
    },
    [store, deviceId],
  );

  /** Call when the user edits again, so a stale "Applied"/error clears. */
  const touch = useCallback(() => {
    setStatus((s) => (s === "applying" ? s : "idle"));
  }, []);

  return { status, error, apply, touch };
}
