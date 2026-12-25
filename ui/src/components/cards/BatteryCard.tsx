// SPDX-License-Identifier: GPL-3.0-or-later
import type { BatteryState } from "../../bindings/BatteryState";
import { BoltIcon } from "../icons";
import { SettingCard } from "./SettingCard";

interface Props {
  battery: BatteryState | null;
  chargingSupported: boolean;
}

export function BatteryCard({ battery, chargingSupported }: Props) {
  if (!battery) {
    return (
      <SettingCard title="Battery">
        <p className="muted">
          Battery level is not readable right now. Wireless devices often report nothing while
          asleep; move the device to wake it.
        </p>
      </SettingCard>
    );
  }
  const pct = Math.round(battery.percent);
  const level = pct <= 15 ? "low" : pct <= 35 ? "mid" : "ok";
  return (
    <SettingCard title="Battery">
      <div className="battery">
        <span className="battery-pct">{pct}%</span>
        <meter
          className={`battery-meter battery-${level}`}
          min={0}
          max={100}
          low={16}
          high={36}
          optimum={100}
          value={pct}
          aria-label="Battery level"
        />
      </div>
      {chargingSupported && (
        <p className="battery-status">
          {battery.charging === true && (
            <>
              <BoltIcon size={16} /> Charging
            </>
          )}
          {battery.charging === false && "On battery"}
          {battery.charging === null && <span className="muted">Charging state unknown</span>}
        </p>
      )}
    </SettingCard>
  );
}
