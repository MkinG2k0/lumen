import { useEffect, useState } from "react";

import { api } from "@shared/api";
import type { UpsStatus } from "@shared/model/types";
import { FlyoutCard } from "./shell";

export const UPS_FLYOUT_WIDTH = 280;
export const UPS_FLYOUT_HEIGHT = 296;
const UPS_FLYOUT_HEIGHT_WITH_TEMP = 324;

function num(value: number | null, digits = 0) {
  if (value == null || !Number.isFinite(value)) return "—";
  return digits === 0 ? String(Math.round(value)) : value.toFixed(digits);
}

export function UpsFlyout({ seq }: { seq: number }) {
  const [status, setStatus] = useState<UpsStatus | null>(null);
  const [showTemperature, setShowTemperature] = useState(false);

  useEffect(() => {
    let stop = false;
    void api.dockFlyoutResize(UPS_FLYOUT_WIDTH, UPS_FLYOUT_HEIGHT);
    void api
      .upsStatus()
      .then((next) => {
        if (!stop) setStatus(next);
      })
      .catch(() => undefined);
    void api
      .windowPrefs()
      .then((prefs) => {
        if (stop) return;
        const showTemp = prefs.upsShowTemperature === true;
        setShowTemperature(showTemp);
        void api.dockFlyoutResize(
          UPS_FLYOUT_WIDTH,
          showTemp ? UPS_FLYOUT_HEIGHT_WITH_TEMP : UPS_FLYOUT_HEIGHT,
        );
      })
      .catch(() => undefined);
    return () => {
      stop = true;
    };
  }, [seq]);

  const mode = !status
    ? "Нет связи с NUT"
    : status.lowBattery
      ? "Низкий заряд"
      : status.onBattery
        ? "От батареи"
        : "От сети";

  return (
    <FlyoutCard style={{ width: UPS_FLYOUT_WIDTH }}>
      <div className="flyout-head">
        <span className="flyout-title">{status?.model || "ИБП"}</span>
        <span className="flyout-ups-mode">{mode}</span>
      </div>
      <div className="flyout-ups-charge">
        <b>{status ? `${status.charge}%` : "—"}</b>
        <span>{status?.firmware ? `прошивка ${status.firmware}` : "ExeGate LLB-2000"}</span>
      </div>
      <dl className="flyout-ups-rows">
        <div>
          <dt>Батарея</dt>
          <dd>{status?.voltage != null ? `${num(status.voltage, 1)} В` : "—"}</dd>
        </div>
        <div>
          <dt>Вход</dt>
          <dd>{status?.inputVoltage != null ? `${num(status.inputVoltage)} В` : "—"}</dd>
        </div>
        <div>
          <dt>Выход</dt>
          <dd>{status?.outputVoltage != null ? `${num(status.outputVoltage)} В` : "—"}</dd>
        </div>
        {showTemperature ? (
          <div>
            <dt>Температура</dt>
            <dd>{status?.temperature != null ? `${num(status.temperature, 1)} °C` : "—"}</dd>
          </div>
        ) : null}
        <div>
          <dt>Нагрузка</dt>
          <dd>
            {status?.load != null
              ? `${status.load}%${status.watts != null ? ` · ${status.watts} Вт` : ""}`
              : "—"}
          </dd>
        </div>
      </dl>
    </FlyoutCard>
  );
}
