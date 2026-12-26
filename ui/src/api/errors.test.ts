// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import {
  GENERIC_MESSAGE,
  TIMEOUT_MESSAGE,
  TuxApiError,
  errorDetail,
  errorMessage,
  errorTitle,
  toTuxError,
} from "./errors";
import { selectApiKind } from "./index";

describe("toTuxError", () => {
  it("keeps a serialized TuxError from the backend", () => {
    const e = toTuxError({ kind: "permissionDenied", message: "nope", detail: "plugdev" });
    expect(e).toBeInstanceOf(TuxApiError);
    expect(e.toJSON()).toEqual({ kind: "permissionDenied", message: "nope", detail: "plugdev" });
  });

  it("parses a JSON string payload", () => {
    const e = toTuxError(JSON.stringify({ kind: "timeout", message: "slow", detail: null }));
    expect(e.kind).toBe("timeout");
    expect(e.message).toBe("slow");
  });

  it("wraps plain strings, Errors and junk as internal", () => {
    expect(toTuxError("boom").toJSON()).toEqual({
      kind: "internal",
      message: GENERIC_MESSAGE,
      detail: "boom",
    });
    expect(toTuxError(new Error("bad")).kind).toBe("internal");
    expect(toTuxError(42).message).toBe("Unknown error");
    expect(toTuxError({ kind: "notAKind", message: "x" }).kind).toBe("internal");
  });

  it("returns the same instance for TuxApiError", () => {
    const e = new TuxApiError("io", "disk");
    expect(toTuxError(e)).toBe(e);
  });
});

describe("selectApiKind", () => {
  it("uses tauri when __TAURI_INTERNALS__ exists", () => {
    expect(selectApiKind({ location: { search: "" }, __TAURI_INTERNALS__: {} })).toBe("tauri");
  });
  it("falls back to mock in a plain browser", () => {
    expect(selectApiKind({ location: { search: "" } })).toBe("mock");
  });
  it("honors ?mock=1 even inside tauri", () => {
    expect(selectApiKind({ location: { search: "?mock=1" }, __TAURI_INTERNALS__: {} })).toBe(
      "mock",
    );
  });
});

describe("timeout copy", () => {
  const timeout = { kind: "timeout" as const, message: "Device is disconnected", detail: "dbus" };

  it("says the device did not acknowledge, never that it disconnected", () => {
    expect(errorMessage(timeout)).toBe(TIMEOUT_MESSAGE);
    expect(TIMEOUT_MESSAGE).toMatch(/^The device did not acknowledge the command\./);
    expect(`${errorTitle("timeout")} ${errorMessage(timeout)}`).not.toMatch(/disconnect/i);
  });

  it("keeps the backend message as technical detail", () => {
    expect(errorDetail(timeout)).toBe("Device is disconnected\ndbus");
    expect(errorDetail({ ...timeout, detail: null })).toBe("Device is disconnected");
  });

  it("leaves other kinds, including disconnected, untouched", () => {
    const gone = { kind: "disconnected" as const, message: "Mouse is disconnected.", detail: null };
    expect(errorTitle("disconnected")).toBe("Device disconnected");
    expect(errorMessage(gone)).toBe("Mouse is disconnected.");
    expect(errorDetail(gone)).toBeNull();
  });
});
