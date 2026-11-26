import { useState } from "react";

import { formatBytes, percent } from "../lib/format";
import type { KillResult, MachineStats } from "../types";
import { cpuItems, gpuItems, memItems, TopRows } from "./top-load";

export function LoadView({
  stats,
  onKillProgram,
  onToast,
}: {
  stats: MachineStats;
  onKillProgram: (name: string) => Promise<KillResult>;
  onToast: (text: string) => void;
}) {
  const [busy, setBusy] = useState<string | null>(null);

  const closeProgram = (name: string) => {
    setBusy(name);
    void onKillProgram(name)
      .then((result) => onToast(result.message))
      .catch((reason: unknown) => {
        onToast(reason instanceof Error ? reason.message : "Не закрылось");
      })
      .finally(() => setBusy(null));
  };

  if (stats.memTotal === 0) {
    return <p className="empty">Считаю нагрузку…</p>;
  }
  const hours = Math.floor(stats.uptimeSecs / 3600);
  const minutes = Math.floor((stats.uptimeSecs % 3600) / 60);
  const cpu = Math.round(stats.cpu);
  const memPct = percent(stats.memUsed, stats.memTotal);
  const gpu = stats.gpuLoad == null ? null : Math.round(stats.gpuLoad);

  return (
    <div className="view-stack">
      <div className="view-summary">
        <span>система</span>
        <span className="text-faint">
          {hours} ч {minutes} мин
        </span>
      </div>

      <section className={`surface${cpu <= 15 ? "" : cpu >= 90 ? " is-warn" : ""}`}>
        <div className="flex items-start justify-between gap-3">
          <div>
            <p className="text-[12px] text-faint">Процессор</p>
            <p className={`stat mt-1 text-[40px]${cpuTone(cpu)}`}>
              {cpu}
              <span>%</span>
            </p>
          </div>
        </div>
        <div className="mt-3 grid grid-cols-3 gap-2">
          <Cell label="температура" value={degrees(stats.cpuTemp)} />
          <Cell label="мощность" value={watts(stats.cpuWatts)} />
          <Cell label="частота" value={gigahertz(stats.cpuMhz)} />
        </div>
        {stats.cores.length > 0 && (
          <div className="mt-3">
            <p className="mb-1.5 text-[11px] text-faint">Логические ядра</p>
            <div className="core-bars">
              {stats.cores.map((load, index) => (
                <div
                  key={index}
                  title={`${index}: ${Math.round(load)}%`}
                  className="core-bar"
                >
                  <i style={{ height: `${Math.max(8, Math.min(100, load))}%` }} />
                </div>
              ))}
            </div>
          </div>
        )}
        <TopRows items={cpuItems(stats.cpuTop ?? [])} busy={busy} onClose={closeProgram} />
      </section>

      <section className="surface">
        <Meter
          label="Память"
          value={memPct}
          text={`${formatBytes(stats.memUsed)} из ${formatBytes(stats.memTotal)}`}
        />
        <TopRows items={memItems(stats.ramTop ?? [])} busy={busy} onClose={closeProgram} />
      </section>

      <section className="surface">
        <p className="text-[12px] text-faint">Видеокарта</p>
        <p className="mt-1 truncate text-[13.5px] tracking-tight text-ink">
          {stats.gpuName || "Не найдена"}
        </p>
        {gpu != null && (
          <>
            <p className={`stat mt-2 text-[40px]${cpuTone(gpu)}`}>
              {gpu}
              <span>%</span>
            </p>
            <div className="mt-3 grid grid-cols-3 gap-2">
              <Cell label="температура" value={degrees(stats.gpuTemp)} />
              <Cell label="мощность" value={watts(stats.gpuWatts)} />
              <Cell label="частота" value={megahertz(stats.gpuMhz)} />
            </div>
            <div className="mt-3">
              <Meter
                label="Память видеокарты"
                value={percent(stats.gpuMemUsed, stats.gpuMemTotal)}
                text={`${formatBytes(stats.gpuMemUsed)} из ${formatBytes(stats.gpuMemTotal)}`}
              />
            </div>
          </>
        )}
        <TopRows items={gpuItems(stats.gpuTop ?? [])} busy={busy} onClose={closeProgram} />
      </section>
    </div>
  );
}

function Meter({ label, value, text }: { label: string; value: number; text: string }) {
  const tone = value >= 90 ? "is-low" : value >= 75 ? "is-mid" : "";
  return (
    <div>
      <div className="mb-2 flex justify-between gap-3 text-[12px]">
        <span className="text-ink">{label}</span>
        <span className="truncate font-mono text-muted">{text}</span>
      </div>
      <div className={`meter ${tone}`.trim()}>
        <i style={{ width: `${Math.max(0, Math.min(100, value))}%` }} />
      </div>
    </div>
  );
}

function Cell({ label, value }: { label: string; value: string }) {
  return (
    <div className="metric-cell">
      <div className="metric-cell-label">{label}</div>
      <div className="metric-cell-value">{value}</div>
    </div>
  );
}

function cpuTone(value: number) {
  if (value >= 90) return " is-low";
  if (value >= 75) return " is-mid";
  return "";
}

function degrees(value: number | null) {
  return value == null ? "—" : `${Math.round(value)} °C`;
}

function watts(value: number | null) {
  return value == null ? "—" : `${value.toFixed(1).replace(".", ",")} Вт`;
}

function gigahertz(mhz: number) {
  if (mhz <= 0) return "—";
  return `${(mhz / 1000).toFixed(2).replace(".", ",")} ГГц`;
}

function megahertz(mhz: number) {
  if (mhz <= 0) return "—";
  return `${mhz} МГц`;
}
