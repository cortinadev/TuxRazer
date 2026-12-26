// SPDX-License-Identifier: GPL-3.0-or-later
import { CONNECTION_LABELS, displayName } from "../lib/connection";
import { KIND_LABELS, formatVidPid } from "../lib/format";
import { hasAnyFeature, usableZones, zonesCoveredByMain } from "../lib/capabilities";
import { rgbToHex } from "../lib/color";
import { DEVICE_TAB_LABELS, deviceTabs, type DeviceTab } from "../lib/deviceTabs";
import { effectColors } from "../lib/effects";
import { ALL_LEDS_LABEL } from "../lib/format";
import { followsMain } from "../lib/lighting";
import { Fragment, useId, useState, type ReactNode } from "react";
import type { LightingZone } from "../bindings/LightingZone";
import type { ZoneState } from "../bindings/ZoneState";
import type { Device } from "../bindings/Device";
import type { DeviceEntry } from "../store/appStore";
import { useAppState, useStore } from "../store/context";
import { BatteryCard } from "./cards/BatteryCard";
import { DpiCard } from "./cards/DpiCard";
import { LightingCard } from "./cards/LightingCard";
import { PollRateCard } from "./cards/PollRateCard";
import { PowerCard } from "./cards/PowerCard";
import { hasDeviceArt, type ZoneColors } from "./art/DeviceArt";
import { GaugeIcon, PointerIcon, SunIcon } from "./icons";
import { DeviceHero, ImagePrompt, LightingArt } from "./ProductImage";
import { ButtonsSection } from "./remap/ButtonsSection";
import { ErrorNotice, LoadingCards, Notice, PermissionDenied } from "./StateViews";
import { TabPanel, Tabs, type TabItem } from "./ui/Tabs";

const TAB_ICONS: Record<DeviceTab, ReactNode> = {
  performance: <GaugeIcon size={18} />,
  lighting: <SunIcon size={18} />,
  buttons: <PointerIcon size={18} />,
};

/**
 * First color of each zone's current effect, for the illustrations. Only
 * zones the device reports get a color; a zone without its own color shows
 * the main ("All LEDs") one, since main drives every LED.
 */
function zoneColorsOf(lighting: readonly ZoneState[]): ZoneColors {
  const out: ZoneColors = {};
  for (const z of lighting) {
    const c = effectColors(z.effect)[0];
    if (c && (z.brightness === null || z.brightness > 0)) out[z.zone] = rgbToHex(c);
  }
  if (out.main) {
    for (const z of lighting) {
      if (!(z.zone in out) && z.brightness !== 0) out[z.zone] = out.main;
    }
  }
  return out;
}

/**
 * What a zone shows. A zone that follows All LEDs and was repainted by an
 * All LEDs write shows the `main` effect, whatever the daemon still reports.
 */
function effectiveZone(
  entry: DeviceEntry,
  covered: readonly LightingZone[],
  zone: LightingZone,
): ZoneState | undefined {
  const lighting = entry.state?.lighting ?? [];
  const reported = lighting.find((z) => z.zone === zone);
  const repainted =
    covered.includes(zone) &&
    followsMain(entry.lightingPrefs, zone) &&
    entry.staleZones.some((m) => m.zone === zone);
  if (!repainted) return reported;
  const main = lighting.find((z) => z.zone === "main");
  return { zone, effect: main?.effect ?? null, brightness: main?.brightness ?? null };
}

/** `main` first: it is the primary zone when it covers the others. */
const mainFirst = <T extends { zone: LightingZone }>(zones: T[]): T[] => [
  ...zones.filter((z) => z.zone === "main"),
  ...zones.filter((z) => z.zone !== "main"),
];

interface TabControl {
  /** Preferred tab; falls back to the first available one. */
  tab?: DeviceTab;
  onTabChange?: (tab: DeviceTab) => void;
}

export function DeviceDetail({
  entry,
  tab: preferredTab,
  onTabChange,
}: { entry: DeviceEntry } & TabControl) {
  const store = useStore();
  const idBase = useId();
  const [ownTab, setOwnTab] = useState<DeviceTab>("performance");
  const [remapAvailable, setRemapAvailable] = useState(false);
  const { devices } = useAppState();
  const { device, state, stateError, connected } = entry;
  const caps = device.capabilities;
  const vidPid = formatVidPid(device.vidPid);
  const coveredByMain = zonesCoveredByMain(caps);
  const lighting = (state?.lighting ?? []).map(
    (z) => effectiveZone(entry, coveredByMain, z.zone) ?? z,
  );
  const overridesId = `${idBase}-overrides`;
  const name = displayName(device.name);
  const parent = device.parentId
    ? devices.find((e) => e.device.id === device.parentId && e.device.id !== device.id)
    : undefined;
  const children = devices.filter(
    (e) => e.device.parentId === device.id && e.device.id !== device.id && e.connected,
  );

  let body;
  if (!hasAnyFeature(caps) || (stateError?.kind === "unsupported" && !state)) {
    body = (
      <Notice title="Not configurable yet" tone="warn" role="status">
        <p>
          This device was detected, but the backend reports no settings TuxRazer can change. It may
          need a newer OpenRazer version, or the feature is not exposed over D-Bus.
        </p>
      </Notice>
    );
  } else if (stateError?.kind === "permissionDenied") {
    body = <PermissionDenied error={stateError} />;
  } else if (!state && entry.loadingState) {
    body = <LoadingCards label={`Loading ${device.name}`} />;
  } else if (!state && stateError && stateError.kind !== "disconnected") {
    body = <ErrorNotice error={stateError} onRetry={() => void store.refreshDevice(device.id)} />;
  } else {
    const s = state;
    const docked = connected && children.length > 0;
    const tabs = deviceTabs(caps, docked || (connected && remapAvailable));
    const wanted = preferredTab ?? ownTab;
    const current = tabs.includes(wanted) ? wanted : (tabs[0] ?? "performance");
    const select = (t: DeviceTab) => {
      setOwnTab(t);
      onTabChange?.(t);
    };
    const items: TabItem<DeviceTab>[] = tabs.map((t) => ({
      id: t,
      label: DEVICE_TAB_LABELS[t],
      icon: TAB_ICONS[t],
    }));
    const zones = mainFirst(usableZones(caps));
    const lightingCard = (z: (typeof zones)[number]) => {
      const covered = coveredByMain.includes(z.zone);
      const following = covered && followsMain(entry.lightingPrefs, z.zone);
      return (
        <LightingCard
          key={z.zone}
          deviceId={device.id}
          caps={z}
          state={effectiveZone(entry, coveredByMain, z.zone)}
          coveredZones={z.zone === "main" ? coveredByMain : undefined}
          // Unknown only when the zone keeps its own settings and they did not land.
          mayBeOutdated={!following && entry.staleZones.some((m) => m.zone === z.zone)}
          follow={
            covered
              ? {
                  on: following,
                  onChange: (on) => store.setFollowMain(device.id, z.zone, on),
                }
              : undefined
          }
          zoneError={entry.zoneErrors[z.zone] ?? null}
        />
      );
    };
    const overrides = zones.filter((z) => coveredByMain.includes(z.zone));
    body = (
      <>
        <Tabs
          label="Device settings"
          idBase={idBase}
          items={items}
          value={current}
          onChange={select}
        />
        {tabs.includes("performance") && (
          <TabPanel idBase={idBase} id="performance" active={current === "performance"}>
            <div className="card-grid">
              {caps.dpi && (
                <DpiCard
                  deviceId={device.id}
                  caps={caps.dpi}
                  dpi={s?.dpi ?? null}
                  stages={s?.dpiStages ?? null}
                />
              )}
              {caps.pollRates.length > 0 && (
                <PollRateCard
                  deviceId={device.id}
                  rates={caps.pollRates}
                  current={s?.pollRate ?? null}
                />
              )}
              {caps.battery && (
                <BatteryCard battery={s?.battery ?? null} chargingSupported={caps.chargingStatus} />
              )}
              {(caps.idleTime ?? caps.lowBatteryThreshold) && (
                <PowerCard
                  deviceId={device.id}
                  idleRange={caps.idleTime}
                  thresholdRange={caps.lowBatteryThreshold}
                  idleTime={s?.idleTime ?? null}
                  threshold={s?.lowBatteryThreshold ?? null}
                />
              )}
            </div>
          </TabPanel>
        )}
        {zones.length > 0 && (
          <TabPanel
            idBase={idBase}
            id="lighting"
            active={current === "lighting"}
            className={hasDeviceArt(device.kind) ? "lighting-layout" : undefined}
          >
            {hasDeviceArt(device.kind) && (
              <div className="lighting-art">
                <LightingArt
                  device={device}
                  lighting={lighting}
                  zoneColors={zoneColorsOf(lighting)}
                />
              </div>
            )}
            <div className="card-stack">
              {zones.filter((z) => !coveredByMain.includes(z.zone)).map(lightingCard)}
              {overrides.length > 0 && (
                <div className="zone-overrides" role="group" aria-labelledby={overridesId}>
                  <div className="zone-overrides-head">
                    <h2 id={overridesId} className="section-label">
                      Zone overrides
                    </h2>
                    <p className="muted small">
                      Every zone shows {ALL_LEDS_LABEL} unless you give it its own settings.
                    </p>
                  </div>
                  {overrides.map(lightingCard)}
                </div>
              )}
            </div>
          </TabPanel>
        )}
        {connected && (
          <TabPanel
            idBase={idBase}
            id="buttons"
            active={current === "buttons"}
            labelled={tabs.includes("buttons")}
          >
            {docked ? (
              // A dock and the mouse on it share one input-remapper group; the
              // backend exposes the buttons only on the mouse.
              <DockedButtonsNote docked={children.map((c) => c.device)} onSelect={store.select} />
            ) : (
              <ButtonsSection
                key={device.id}
                device={device}
                onAvailableChange={setRemapAvailable}
              />
            )}
          </TabPanel>
        )}
      </>
    );
  }

  return (
    <article className="device-detail" aria-labelledby="device-title">
      <header className="device-header">
        <div className="device-header-text">
          <h1 id="device-title" title={name === device.name ? undefined : device.name}>
            {name}
          </h1>
          <p className="device-status-line">
            <span className={`conn conn-${connected ? "on" : "off"}`}>
              {connected ? "Connected" : "Disconnected"}
            </span>
            <span className="sep" aria-hidden="true">
              ·
            </span>
            <span>{KIND_LABELS[device.kind]}</span>
            <ConnectionLine device={device} parent={parent?.device} onSelect={store.select} />
          </p>
          <p className="muted device-meta">
            {vidPid && <>{vidPid} · </>}
            {device.firmware && <>Firmware {device.firmware} · </>}
            via {device.backend}
          </p>
          {children.length > 0 && (
            <p className="muted device-connection">
              Connected devices:{" "}
              {children.map((c, i) => (
                <Fragment key={c.device.id}>
                  {i > 0 && listSeparator(i, children.length)}
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => store.select(c.device.id)}
                  >
                    {displayName(c.device.name)}
                  </button>
                </Fragment>
              ))}
            </p>
          )}
        </div>
        <DeviceHero device={device} zoneColors={zoneColorsOf(lighting)} />
      </header>
      <ImagePrompt deviceId={device.id} />
      <div className="device-body">
        <div inert={!connected} className={connected ? undefined : "dimmed"}>
          {body}
        </div>
        {!connected && (
          <div className="overlay" role="status">
            <div className="overlay-panel">
              <h2>Device disconnected</h2>
              <p>
                Reconnect or wake the device. Settings shown are the last known values and cannot be
                changed until it is back.
              </p>
              <button type="button" className="btn btn-secondary" onClick={() => void store.load()}>
                Check again
              </button>
            </div>
          </div>
        )}
      </div>
    </article>
  );
}

/** Stands in for the Buttons section on a dock while a mouse is docked on it. */
function DockedButtonsNote({
  docked,
  onSelect,
}: {
  docked: readonly Device[];
  onSelect: (id: string) => void;
}) {
  const headingId = useId();
  return (
    <section className="card buttons-section" aria-labelledby={headingId}>
      <header className="card-header">
        <h2 id={headingId} className="h3">
          Buttons
        </h2>
      </header>
      <div className="card-body">
        <p>
          Buttons are remapped on{" "}
          {docked.map((d, i) => (
            <Fragment key={d.id}>
              {i > 0 && listSeparator(i, docked.length)}
              <button type="button" className="link-button" onClick={() => onSelect(d.id)}>
                {displayName(d.name)}
              </button>
            </Fragment>
          ))}
          .
        </p>
        <p className="muted small">
          The dock passes the mouse&apos;s buttons through, so they are set up on the mouse&apos;s
          page.
        </p>
      </div>
    </section>
  );
}

/** Separator before item `i` of `n`, matching `formatList` ("A, B and C"). */
function listSeparator(i: number, n: number): string {
  return i === n - 1 ? " and " : ", ";
}

function ConnectionLine({
  device,
  parent,
  onSelect,
}: {
  device: Device;
  parent: Device | undefined;
  onSelect: (id: string) => void;
}) {
  if (device.connection === "unknown") return null;
  const sep = (
    <span className="sep" aria-hidden="true">
      ·
    </span>
  );
  if (device.connection === "docked" && parent) {
    return (
      <>
        {sep}
        <span className="device-connection">
          Docked on{" "}
          <button type="button" className="link-button" onClick={() => onSelect(parent.id)}>
            {displayName(parent.name)}
          </button>
        </span>
      </>
    );
  }
  return (
    <>
      {sep}
      <span className="device-connection">{CONNECTION_LABELS[device.connection]}</span>
    </>
  );
}
