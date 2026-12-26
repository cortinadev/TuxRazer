// SPDX-License-Identifier: GPL-3.0-or-later
import { CONNECTION_LABELS, displayName } from "../lib/connection";
import { KIND_LABELS, formatVidPid } from "../lib/format";
import { hasAnyFeature, usableZones, zonesCoveredByMain } from "../lib/capabilities";
import { Fragment } from "react";
import type { Device } from "../bindings/Device";
import type { DeviceEntry } from "../store/appStore";
import { useAppState, useStore } from "../store/context";
import { BatteryCard } from "./cards/BatteryCard";
import { DpiCard } from "./cards/DpiCard";
import { LightingCard } from "./cards/LightingCard";
import { PollRateCard } from "./cards/PollRateCard";
import { PowerCard } from "./cards/PowerCard";
import { DeviceIcon } from "./icons";
import { ButtonsSection } from "./remap/ButtonsSection";
import { ErrorNotice, LoadingCards, Notice, PermissionDenied } from "./StateViews";

export function DeviceDetail({ entry }: { entry: DeviceEntry }) {
  const store = useStore();
  const { devices } = useAppState();
  const { device, state, stateError, connected } = entry;
  const caps = device.capabilities;
  const vidPid = formatVidPid(device.vidPid);
  const coveredByMain = zonesCoveredByMain(caps);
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
    body = (
      <>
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
          {usableZones(caps).map((z) => (
            <LightingCard
              key={z.zone}
              deviceId={device.id}
              caps={z}
              state={s?.lighting.find((l) => l.zone === z.zone)}
              coveredZones={z.zone === "main" ? coveredByMain : undefined}
              mayBeOutdated={entry.staleZones.some((m) => m.zone === z.zone)}
            />
          ))}
        </div>
        {connected && <ButtonsSection key={device.id} device={device} />}
      </>
    );
  }

  return (
    <article className="device-detail" aria-labelledby="device-title">
      <header className="device-header">
        <span className="device-header-icon">
          <DeviceIcon kind={device.kind} size={32} />
        </span>
        <div>
          <h1 id="device-title" title={name === device.name ? undefined : device.name}>
            {name}
          </h1>
          <p className="muted device-meta">
            {KIND_LABELS[device.kind]}
            {vidPid && <> · {vidPid}</>}
            {device.firmware && <> · Firmware {device.firmware}</>}
            {" · "}via {device.backend}
          </p>
          <ConnectionLine device={device} parent={parent?.device} onSelect={store.select} />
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
        <span className={`conn conn-${connected ? "on" : "off"}`}>
          {connected ? "Connected" : "Disconnected"}
        </span>
      </header>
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
  if (device.connection === "docked" && parent) {
    return (
      <p className="muted device-connection">
        Docked on{" "}
        <button type="button" className="link-button" onClick={() => onSelect(parent.id)}>
          {displayName(parent.name)}
        </button>
      </p>
    );
  }
  return <p className="muted device-connection">{CONNECTION_LABELS[device.connection]}</p>;
}
