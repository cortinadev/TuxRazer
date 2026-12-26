// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef } from "react";
import type { MockApi } from "./api/mock";
import { MockToolbar } from "./components/MockToolbar";
import { Sidebar } from "./components/Sidebar";
import { BackendBanner } from "./components/StateViews";
import { TopBar } from "./components/TopBar";
import { useAppState, useStore } from "./store/context";
import { DevicesView } from "./views/DevicesView";
import { DiagnosticsView } from "./views/DiagnosticsView";
import { ProfilesView } from "./views/ProfilesView";

export function App() {
  const store = useStore();
  const s = useAppState();
  const mainRef = useRef<HTMLElement>(null);
  const firstView = useRef(true);

  useEffect(() => store.start(), [store]);

  // Move focus to the main region when the top-level view changes.
  useEffect(() => {
    if (firstView.current) {
      firstView.current = false;
      return;
    }
    mainRef.current?.focus();
  }, [s.view]);

  const mock = store.api.kind === "mock" ? (store.api as MockApi) : null;

  return (
    <div className="app">
      <a className="skip-link" href="#main">
        Skip to content
      </a>
      <TopBar />
      <div className="app-body">
        <Sidebar />
        <main id="main" ref={mainRef} tabIndex={-1} className="main">
          {s.backendDown && <BackendBanner />}
          {s.view === "devices" && <DevicesView />}
          {s.view === "profiles" && <ProfilesView />}
          {s.view === "diagnostics" && <DiagnosticsView />}
        </main>
      </div>
      {mock && <MockToolbar controls={mock.controls} />}
    </div>
  );
}
