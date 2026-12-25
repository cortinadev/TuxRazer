// SPDX-License-Identifier: GPL-3.0-or-later
import type { ErrorKind } from "../bindings/ErrorKind";
import type { TuxError } from "../bindings/TuxError";

const ERROR_KINDS: readonly ErrorKind[] = [
  "backendUnavailable",
  "permissionDenied",
  "unsupported",
  "disconnected",
  "invalid",
  "notFound",
  "timeout",
  "io",
  "internal",
];

export const GENERIC_MESSAGE = "Something went wrong while talking to the backend.";

/** A `TuxError` that is also an `Error`, so it can be thrown and caught safely. */
export class TuxApiError extends Error implements TuxError {
  readonly kind: ErrorKind;
  readonly detail: string | null;

  constructor(kind: ErrorKind, message: string, detail: string | null = null) {
    super(message);
    this.name = "TuxApiError";
    this.kind = kind;
    this.detail = detail;
  }

  toJSON(): TuxError {
    return { kind: this.kind, message: this.message, detail: this.detail };
  }
}

function isErrorKind(value: unknown): value is ErrorKind {
  return typeof value === "string" && (ERROR_KINDS as readonly string[]).includes(value);
}

export function isTuxErrorShape(value: unknown): value is TuxError {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  return isErrorKind(v.kind) && typeof v.message === "string";
}

/** Normalizes anything a rejected promise may carry into a `TuxApiError`. */
export function toTuxError(err: unknown): TuxApiError {
  if (err instanceof TuxApiError) return err;
  if (isTuxErrorShape(err)) {
    const detail = typeof err.detail === "string" ? err.detail : null;
    return new TuxApiError(err.kind, err.message, detail);
  }
  if (typeof err === "string") {
    try {
      const parsed: unknown = JSON.parse(err);
      if (isTuxErrorShape(parsed)) return toTuxError(parsed);
    } catch {
      // not JSON: fall through
    }
    // A bare string is an internal/transport error (e.g. a panic message or
    // traceback): never show it verbatim, keep it only as technical detail.
    return new TuxApiError("internal", GENERIC_MESSAGE, err || null);
  }
  if (err instanceof Error) {
    return new TuxApiError("internal", err.message || "Unknown error", err.stack ?? null);
  }
  return new TuxApiError("internal", "Unknown error", safeStringify(err));
}

function safeStringify(value: unknown): string | null {
  try {
    const text = JSON.stringify(value) as string | undefined;
    return text ?? null;
  } catch {
    return null;
  }
}

/** Short, user-facing title for an error kind. */
export function errorTitle(kind: ErrorKind): string {
  switch (kind) {
    case "backendUnavailable":
      return "Backend unavailable";
    case "permissionDenied":
      return "Permission denied";
    case "unsupported":
      return "Not supported";
    case "disconnected":
      return "Device disconnected";
    case "invalid":
      return "Invalid value";
    case "notFound":
      return "Not found";
    case "timeout":
      return "Timed out";
    case "io":
      return "I/O error";
    case "internal":
      return "Internal error";
  }
}
