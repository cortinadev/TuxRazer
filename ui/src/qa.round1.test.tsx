// SPDX-License-Identifier: GPL-3.0-or-later
// QA round 1: race conditions, revert, keyboard-only flow and error hygiene.
// Tests marked `it.fails` document known bugs (see docs/qa/test-report-round1.md);
// they start failing (i.e. turn red) once the bug is fixed, so flip them to `it`.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { TuxApiError } from "./api/errors";
import { MOCK_IDS, createMockApi, type MockApi } from "./api/mock";
import type { ApplyReport } from "./bindings/ApplyReport";
import type { Device } from "./bindings/Device";
import type { DeviceState } from "./bindings/DeviceState";
import { DeviceDetail } from "./components/DeviceDetail";
import { AppStore } from "./store/appStore";
import { useAppState } from "./store/context";
import { renderApp, renderWithStore, setup } from "./test/utils";
import { ProfilesView } from "./views/ProfilesView";

const TRACEBACK =
  "org.freedesktop.DBus.Python.PermissionError: Traceback (most recent call last):\n" +
  '  File "/usr/lib/python3/dist-packages/dbus/service.py", line 715, in _message_cb\n' +
  "    retval = candidate_method(self, *args, **keywords)\n" +
  "PermissionError: [Errno 13] Permission denied: '/sys/bus/hid/devices/0003:1532:026B.0001/matrix_brightness'";

interface Deferred<T> {
  promise: Promise<T>;
  resolve: (v: T) => void;
  reject: (e: unknown) => void;
}

function deferred<T>(): Deferred<T> {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function Selected({ id }: { id: string }) {
  const entry = useAppState().devices.find((d) => d.device.id === id);
  return entry ? <DeviceDetail entry={entry} /> : null;
}

async function renderDevice(id: string, api: MockApi = createMockApi()) {
  const store = new AppStore(api);
  api.onDeviceEvent((e) => act(() => store.handleEvent(e)));
  await store.load();
  const utils = renderWithStore(<Selected id={id} />, store);
  return { api, store, ...utils };
}

const card = (name: string | RegExp) => screen.getByRole("region", { name });

/** Presses Tab until `match(activeElement)` holds; fails after `max` presses. */
async function tabUntil(
  user: ReturnType<typeof userEvent.setup>,
  match: (el: Element) => boolean,
  max = 60,
): Promise<Element> {
  for (let i = 0; i < max; i++) {
    await user.tab();
    const el = document.activeElement;
    if (el && match(el)) return el;
  }
  throw new Error("focus never reached the expected element");
}

/** Text visible to the user: everything except the body of collapsed <details>. */
function visibleText(root: Element = document.body): string {
  const clone = root.cloneNode(true) as Element;
  for (const d of clone.querySelectorAll("details:not([open])")) {
    for (const child of [...d.children]) {
      if (child.tagName !== "SUMMARY") child.remove();
    }
  }
  return clone.textContent;
}

describe("QA: rapid repeated Apply", () => {
  it("writes once when Apply is clicked twice while the first write is pending", async () => {
    const { api } = await renderDevice(MOCK_IDS.keyboard);
    const real = api.applySetting.bind(api);
    const gate = deferred<null>();
    const spy = vi.spyOn(api, "applySetting").mockImplementation(async (id, change) => {
      await gate.promise;
      return real(id, change);
    });
    const poll = card("Polling rate");
    fireEvent.click(within(poll).getByRole("radio", { name: "8 kHz" }));
    const applyBtn = within(poll).getByRole("button", { name: "Apply" });
    fireEvent.click(applyBtn);
    fireEvent.click(applyBtn);
    fireEvent.click(applyBtn);
    expect(within(poll).getByRole("button", { name: "Applying…" })).toBeDisabled();
    await act(async () => {
      gate.resolve(null);
      await gate.promise;
    });
    await waitFor(() => expect(within(poll).getByRole("status")).toHaveTextContent("Applied"));
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("writes once on a double click with real user events", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.mouse);
    const spy = vi.spyOn(api, "applySetting");
    const poll = card("Polling rate");
    await user.click(within(poll).getByRole("radio", { name: "500 Hz" }));
    await user.dblClick(within(poll).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(within(poll).getByRole("status")).toHaveTextContent("Applied"));
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("applies a profile once on a double click", async () => {
    const api = createMockApi();
    const ctx = setup(api);
    await ctx.store.load();
    renderWithStore(<ProfilesView />, ctx.store);
    await screen.findByRole("heading", { name: "Night (mock)" });
    const real = api.applyProfile.bind(api);
    const gate = deferred<null>();
    const spy = vi.spyOn(api, "applyProfile").mockImplementation(async (p, d) => {
      await gate.promise;
      return real(p, d);
    });
    const btn = screen.getByRole("button", { name: "Apply Night (mock)" });
    fireEvent.click(btn);
    fireEvent.click(btn);
    expect(btn).toBeDisabled();
    await act(async () => {
      gate.resolve(null);
      await gate.promise;
    });
    await screen.findByRole("status", { name: /Apply report/ });
    expect(spy).toHaveBeenCalledTimes(1);
  });
});

describe("QA: Revert", () => {
  it("restores the polling rate shown to the device value without writing", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.keyboard);
    const spy = vi.spyOn(api, "applySetting");
    const poll = card("Polling rate");
    expect(within(poll).getByRole("radio", { name: "1 kHz" })).toBeChecked();
    await user.click(within(poll).getByRole("radio", { name: "8 kHz" }));
    expect(within(poll).getByRole("status")).toHaveTextContent("Pending");
    await user.click(within(poll).getByRole("button", { name: "Revert" }));
    expect(within(poll).getByRole("radio", { name: "1 kHz" })).toBeChecked();
    expect(within(poll).getByRole("status")).toHaveTextContent("");
    expect(within(poll).getByRole("button", { name: "Apply" })).toBeDisabled();
    expect(within(poll).getByRole("button", { name: "Revert" })).toBeDisabled();
    expect(spy).not.toHaveBeenCalled();
  });

  it("restores lighting effect and brightness drafts together", async () => {
    const user = userEvent.setup();
    const { api, store } = await renderDevice(MOCK_IDS.keyboard);
    const spy = vi.spyOn(api, "applySetting");
    const before = store.getState().devices.find((d) => d.device.id === MOCK_IDS.keyboard)?.state
      ?.lighting[0];
    const light = card("Lighting");
    const select = within(light).getByRole("combobox", { name: "Effect" });
    const originalKind = (select as HTMLSelectElement).value;
    await user.selectOptions(select, originalKind === "spectrum" ? "breathRandom" : "spectrum");
    const slider = within(light).getByRole("slider");
    const originalBrightness = (slider as HTMLInputElement).value;
    fireEvent.change(slider, { target: { value: originalBrightness === "10" ? "90" : "10" } });
    expect(within(light).getByText("Pending")).toHaveClass("badge");
    await user.click(within(light).getByRole("button", { name: "Revert" }));
    expect(select).toHaveValue(originalKind);
    expect(slider).toHaveValue(originalBrightness);
    expect(spy).not.toHaveBeenCalled();
    expect(
      store.getState().devices.find((d) => d.device.id === MOCK_IDS.keyboard)?.state?.lighting[0],
    ).toEqual(before);
  });
});

describe("QA: disconnect while a write is pending", () => {
  async function startPendingWrite() {
    const ctx = await renderDevice(MOCK_IDS.keyboard);
    const pending = deferred<DeviceState>();
    const spy = vi.spyOn(ctx.api, "applySetting").mockReturnValue(pending.promise);
    const refresh = vi.spyOn(ctx.store, "refreshDevice");
    const poll = card("Polling rate");
    fireEvent.click(within(poll).getByRole("radio", { name: "8 kHz" }));
    fireEvent.click(within(poll).getByRole("button", { name: "Apply" }));
    expect(within(poll).getByRole("button", { name: "Applying…" })).toBeDisabled();
    act(() => ctx.api.controls.disconnect(MOCK_IDS.keyboard));
    expect(screen.getByRole("heading", { name: "Device disconnected" })).toBeInTheDocument();
    return { ...ctx, pending, spy, refresh, poll };
  }

  it("keeps the overlay and shows a disconnected error when the write fails", async () => {
    const { pending, store, refresh, poll } = await startPendingWrite();
    await act(async () => {
      pending.reject(new TuxApiError("disconnected", "The device is no longer available"));
      await pending.promise.catch(() => undefined);
    });
    expect(await within(poll).findByRole("alert")).toHaveTextContent(
      "The device is no longer available",
    );
    expect(within(poll).getByRole("status")).toHaveTextContent("Not applied");
    // The draft is dropped: the card shows the last known value again.
    expect(within(poll).getByRole("radio", { name: "1 kHz" })).toBeChecked();
    expect(screen.getByRole("heading", { name: "Device disconnected" })).toBeInTheDocument();
    expect(store.getState().devices.find((d) => d.device.id === MOCK_IDS.keyboard)?.connected).toBe(
      false,
    );
    // No pointless re-read of a device that is gone.
    expect(refresh).not.toHaveBeenCalled();
  });

  // BUG: appStore.applySetting sets `connected: true` on any late success, so a
  // write that was in flight when `removed` arrived marks a removed device as
  // connected again and hides the overlay (ui/src/store/appStore.ts applySetting).
  it.fails("does not mark a removed device connected when a stale write resolves", async () => {
    const { pending, store } = await startPendingWrite();
    const last = store.getState().devices.find((d) => d.device.id === MOCK_IDS.keyboard)?.state;
    if (!last) throw new Error("no state");
    const state: DeviceState = last;
    await act(async () => {
      pending.resolve({ ...state, pollRate: 8000 });
      await pending.promise;
    });
    expect(store.getState().devices.find((d) => d.device.id === MOCK_IDS.keyboard)?.connected).toBe(
      false,
    );
  });
});

describe("QA: BackendDown during the initial load", () => {
  function slowList(api: MockApi) {
    const gate = deferred<Device[]>();
    const spy = vi.spyOn(api, "listDevices").mockReturnValue(gate.promise);
    return { gate, spy };
  }

  it("shows the banner when backendDown arrives and the list then fails", async () => {
    const api = createMockApi();
    const { gate, spy } = slowList(api);
    renderApp(api);
    await waitFor(() => expect(spy).toHaveBeenCalled());
    act(() => api.controls.setDaemonDown(true));
    await act(async () => {
      gate.reject(new TuxApiError("backendUnavailable", "The OpenRazer daemon is not running."));
      await gate.promise.catch(() => undefined);
    });
    expect(await screen.findByRole("alert")).toHaveTextContent("OpenRazer backend unavailable");
    expect(screen.getByText("Unavailable while the backend is down.")).toBeInTheDocument();
  });

  // A stale list that resolves after backendDown briefly clears the flag, but
  // the follow-up state reads fail with backendUnavailable and restore it.
  it("ends with the banner when a stale device list resolves after backendDown", async () => {
    const api = createMockApi();
    const devices = await api.listDevices();
    const { gate, spy } = slowList(api);
    renderApp(api);
    await waitFor(() => expect(spy).toHaveBeenCalled());
    act(() => api.controls.setDaemonDown(true));
    await act(async () => {
      gate.resolve(devices);
      await gate.promise;
    });
    // Give the store a chance to settle.
    await act(async () => {
      await new Promise((r) => setTimeout(r, 0));
    });
    expect(screen.getByRole("alert")).toHaveTextContent("OpenRazer backend unavailable");
  });
});

describe("QA: profile apply report with failures", () => {
  it("summarises several failures and hides backend tracebacks", async () => {
    const user = userEvent.setup();
    const api = createMockApi();
    const report: ApplyReport = {
      applied: [{ kind: "pollRate", hz: 500 }],
      unchanged: [],
      failed: [
        {
          change: { kind: "brightness", zone: "main", value: 40 },
          error: {
            kind: "permissionDenied",
            message: "Permission denied by the OpenRazer daemon",
            detail: TRACEBACK,
          },
        },
        {
          change: { kind: "effect", zone: "main", effect: { kind: "spectrum" } },
          error: {
            kind: "disconnected",
            message: "The device did not respond",
            detail: "org.freedesktop.DBus.Python.TimeoutError: Traceback (most recent call last)",
          },
        },
      ],
    };
    vi.spyOn(api, "applyProfile").mockResolvedValue(report);
    const ctx = setup(api);
    await ctx.store.load();
    renderWithStore(<ProfilesView />, ctx.store);
    await screen.findByRole("heading", { name: "Night (mock)" });
    await user.click(screen.getByRole("button", { name: "Apply Night (mock)" }));
    const view = await screen.findByRole("status", { name: /Apply report/ });
    expect(view).toHaveTextContent("Applied with 2 failures");
    expect(view).toHaveTextContent("1 applied, 0 unchanged, 2 failed");
    expect(within(view).getByRole("heading", { name: /Failed \(2\)/ })).toBeInTheDocument();
    expect(view).toHaveTextContent("Permission denied");
    expect(view).toHaveTextContent("Device disconnected");
    expect(visibleText()).not.toMatch(/Traceback|PermissionError|dbus\/service\.py/);
  });

  it("shows only the message when the whole apply rejects", async () => {
    const user = userEvent.setup();
    const api = createMockApi();
    vi.spyOn(api, "applyProfile").mockRejectedValue(
      new TuxApiError("permissionDenied", "Permission denied by the OpenRazer daemon", TRACEBACK),
    );
    const ctx = setup(api);
    await ctx.store.load();
    renderWithStore(<ProfilesView />, ctx.store);
    await screen.findByRole("heading", { name: "Night (mock)" });
    await user.click(screen.getByRole("button", { name: "Apply Night (mock)" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Permission denied: Permission denied by the OpenRazer daemon",
    );
    expect(visibleText()).not.toMatch(/Traceback/);
  });
});

describe("QA: keyboard-only navigation", () => {
  it("reaches a device, a setting and Apply with the keyboard alone", async () => {
    const user = userEvent.setup();
    const { api } = renderApp();
    await screen.findByRole("heading", { level: 1, name: /Huntsman/ });
    // Go to Profiles and back via keyboard to prove nav works.
    await tabUntil(user, (el) => el.textContent.trim() === "Profiles");
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("heading", { level: 1, name: "Profiles" })).toBeInTheDocument();
    // Pick the keyboard in the sidebar device list.
    document.body.focus();
    await tabUntil(
      user,
      (el) => el.classList.contains("device-item") && /Huntsman/.test(el.textContent),
    );
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("heading", { level: 1, name: /Huntsman/ })).toBeInTheDocument();
    const poll = card("Polling rate");
    // Into the polling-rate radio group (lands on the checked radio).
    const radio = await tabUntil(
      user,
      (el) => poll.contains(el) && el.getAttribute("type") === "radio",
    );
    expect(radio).toBeChecked();
    expect(radio).toHaveAccessibleName("1 kHz");
    await user.keyboard("{ArrowRight}");
    expect(within(poll).getByRole("radio", { name: "2 kHz" })).toBeChecked();
    expect(within(poll).getByRole("status")).toHaveTextContent("Pending");
    const apply = await tabUntil(user, (el) => poll.contains(el) && el.textContent === "Apply");
    expect(apply).toHaveFocus();
    await user.keyboard("{Enter}");
    await waitFor(async () =>
      expect((await api.deviceState(MOCK_IDS.keyboard)).pollRate).toBe(2000),
    );
    await waitFor(() => expect(within(poll).getByRole("status")).toHaveTextContent("Applied"));
  });
});

describe("QA: error text never shows raw Python tracebacks", () => {
  it("card inline error shows the message only", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.keyboard);
    vi.spyOn(api, "applySetting").mockRejectedValue(
      new TuxApiError("permissionDenied", "Permission denied by the OpenRazer daemon", TRACEBACK),
    );
    const poll = card("Polling rate");
    await user.click(within(poll).getByRole("radio", { name: "8 kHz" }));
    await user.click(within(poll).getByRole("button", { name: "Apply" }));
    expect(await within(poll).findByRole("alert")).toHaveTextContent(
      "Permission denied: Permission denied by the OpenRazer daemon",
    );
    expect(document.body.textContent).not.toMatch(/Traceback/);
  });

  it("device state error keeps the traceback inside collapsed technical details", async () => {
    const api = createMockApi();
    vi.spyOn(api, "deviceState").mockRejectedValue(
      new TuxApiError("io", "The OpenRazer daemon could not access the device", TRACEBACK),
    );
    await renderDevice(MOCK_IDS.keyboard, api);
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("I/O error");
    const details = within(alert).getByText("Technical details").closest("details");
    expect(details).not.toBeNull();
    expect(details?.open).toBe(false);
    expect(details).toHaveTextContent("Traceback");
    expect(visibleText()).not.toMatch(/Traceback/);
  });

  it("a JS Error rejection shows its message, with the stack only in details", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.keyboard);
    vi.spyOn(api, "applySetting").mockRejectedValue(new Error("IPC channel closed"));
    const poll = card("Polling rate");
    await user.click(within(poll).getByRole("radio", { name: "8 kHz" }));
    await user.click(within(poll).getByRole("button", { name: "Apply" }));
    expect(await within(poll).findByRole("alert")).toHaveTextContent("IPC channel closed");
    expect(document.body.textContent).not.toMatch(/at .*qa\.round1/);
  });

  // BUG: toTuxError() turns a non-JSON string rejection into the *message*
  // (ui/src/api/errors.ts toTuxError, `typeof err === "string"` branch). If the
  // backend or Tauri ever rejects with a raw string (e.g. a panic message or a
  // forwarded traceback) it is shown verbatim. Expected: generic message, raw
  // text in `detail`.
  it.fails("a raw string rejection with a traceback is not shown verbatim", async () => {
    const user = userEvent.setup();
    const { api } = await renderDevice(MOCK_IDS.keyboard);
    vi.spyOn(api, "applySetting").mockRejectedValue(TRACEBACK);
    const poll = card("Polling rate");
    await user.click(within(poll).getByRole("radio", { name: "8 kHz" }));
    await user.click(within(poll).getByRole("button", { name: "Apply" }));
    await within(poll).findByRole("alert");
    expect(visibleText()).not.toMatch(/Traceback/);
  });
});
