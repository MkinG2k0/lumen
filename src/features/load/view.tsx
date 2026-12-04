import { useState } from "react";

import { formatBytes, percent } from "../../lib/format";
import type { KillResult, MachineStats } from "../../types";
import { appColor, cpuItems, gpuItems, memItems, shareSlices, TopRows } from "../../shared/top-load";

export function LoadView({
  stats,
  colorApps = false,
  onKillProgram,
  onToast,
}: {
  stats: MachineStats;
  colorApps?: boolean;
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
    return <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Считаю нагрузку…</p>;
  }
  const hours = Math.floor(stats.uptimeSecs / 3600);
  const minutes = Math.floor((stats.uptimeSecs % 3600) / 60);
  const cpu = Math.round(stats.cpu);
  const memPct = percent(stats.memUsed, stats.memTotal);
  const gpu = stats.gpuLoad == null ? null : Math.round(stats.gpuLoad);
  const ramShown = (stats.ramTop ?? []).slice(0, 4);
  const gpuShown = (stats.gpuTop ?? []).slice(0, 4).filter((row) => row.gpu >= 1 || row.gpuMem > 0);
  const cpuSlices = colorApps
    ? shareSlices(
        (stats.cpuTop ?? [])
          .slice(0, 4)
          .filter((row) => row.cpu >= 1)
          .map((row) => ({ name: row.name, amount: row.cpu })),
        stats.cpu,
        100,
      )
    : undefined;
  const ramSlices = colorApps
    ? shareSlices(
        ramShown.map((row) => ({ name: row.name, amount: row.memory })),
        stats.memUsed,
        stats.memTotal,
      )
    : undefined;
  const vramSlices = colorApps
    ? shareSlices(
        gpuShown.filter((row) => row.gpuMem > 0).map((row) => ({ name: row.name, amount: row.gpuMem })),
        stats.gpuMemUsed,
        stats.gpuMemTotal,
      )
    : undefined;
  const gpuSlices = colorApps
    ? shareSlices(
        gpuShown.filter((row) => row.gpu >= 1).map((row) => ({ name: row.name, amount: row.gpu })),
        stats.gpuLoad ?? 0,
        100,
      )
    : undefined;

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <div className="flex items-baseline justify-end px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-faint">
        <span title="Время работы">
          {hours} ч {minutes} мин
        </span>
      </div>

      <section className={`rounded-[14px] border bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 ${cpu >= 90 ? "border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)]" : "border-line"}`}>
        <div className="flex items-start justify-between gap-3">
          <div>
            <p className="text-[12px] text-faint">Процессор</p>
            {stats.cpuName ? (
              <p className="mt-1 truncate text-[13.5px] tracking-tight text-ink" title={stats.cpuName}>
                {stats.cpuName}
              </p>
            ) : null}
            <p className={`m-0 font-mono text-[48px] font-[420] leading-[0.92] tracking-[-0.05em] text-ink tabular-nums ${stats.cpuName ? "mt-2" : "mt-1"}${cpuTone(cpu)}`}>
              {cpu}
              <span className="ml-[0.5em] text-[16px] font-[450] tracking-normal text-faint">%</span>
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
            <div className="flex flex-wrap gap-[3px]">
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
        {colorApps ? (
          <div className="mt-3">
            <Meter label="Загрузка" value={cpu} text={`${cpu}%`} slices={cpuSlices} />
          </div>
        ) : null}
        <TopRows
          items={cpuItems(stats.cpuTop ?? [])}
          busy={busy}
          onClose={closeProgram}
          colors={colorApps}
        />
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <Meter
          label="Память"
          value={memPct}
          text={`${formatBytes(stats.memUsed)} из ${formatBytes(stats.memTotal)}`}
          slices={ramSlices}
        />
        <TopRows
          items={memItems(stats.ramTop ?? [])}
          busy={busy}
          onClose={closeProgram}
          colors={colorApps}
        />
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <p className="text-[12px] text-faint">Видеокарта</p>
        <p className="mt-1 truncate text-[13.5px] tracking-tight text-ink">
          {stats.gpuName || "Не найдена"}
        </p>
        {gpu != null && (
          <>
            <p className={`m-0 font-mono text-[48px] font-[420] leading-[0.92] tracking-[-0.05em] text-ink tabular-nums mt-2${cpuTone(gpu)}`}>
              {gpu}
              <span className="ml-[0.5em] text-[16px] font-[450] tracking-normal text-faint">%</span>
            </p>
            <div className="mt-3 grid grid-cols-3 gap-2">
              <Cell label="температура" value={degrees(stats.gpuTemp)} />
              <Cell label="мощность" value={watts(stats.gpuWatts)} />
              <Cell label="частота" value={megahertz(stats.gpuMhz)} />
            </div>
            {colorApps ? (
              <div className="mt-3">
                <Meter label="Загрузка" value={gpu} text={`${gpu}%`} slices={gpuSlices} />
              </div>
            ) : null}
            <div className="mt-3">
              <Meter
                label="Память видеокарты"
                value={percent(stats.gpuMemUsed, stats.gpuMemTotal)}
                text={`${formatBytes(stats.gpuMemUsed)} из ${formatBytes(stats.gpuMemTotal)}`}
                slices={vramSlices}
              />
            </div>
          </>
        )}
        <TopRows
          items={gpuItems(stats.gpuTop ?? [])}
          busy={busy}
          onClose={closeProgram}
          colors={colorApps}
        />
      </section>
    </div>
  );
}

function Meter({
  label,
  value,
  text,
  slices,
}: {
  label?: string;
  value: number;
  text?: string;
  slices?: { name: string; share: number }[];
}) {
  const fill = Math.max(0, Math.min(100, value));
  const colored = (slices ?? []).filter((slice) => slice.share > 0.2);
  const coloredSum = colored.reduce((sum, slice) => sum + slice.share, 0);
  const white = Math.max(0, fill - coloredSum);
  const split = colored.length > 0;
  return (
    <div>
      {label ? (
        <div className="mb-2 flex justify-between gap-3 text-[12px]">
          <span className="text-ink">{label}</span>
          <span className="truncate font-mono text-muted">{text}</span>
        </div>
      ) : null}
      <div className={split ? "meter is-split" : "meter"}>
        {split ? (
          <>
            {colored.map((slice) => (
              <i
                key={slice.name}
                title={slice.name}
                style={{ width: `${slice.share}%`, background: appColor(slice.name) }}
              />
            ))}
            {white > 0.3 ? <i style={{ width: `${white}%` }} /> : null}
          </>
        ) : (
          <i style={{ width: `${fill}%` }} />
        )}
      </div>
    </div>
  );
}

function Cell({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-line bg-[var(--color-sheen)] px-2.5 py-2">
      <div className="text-[11px] text-faint">{label}</div>
      <div className="mt-1 font-mono text-[12px] text-ink tabular-nums">{value}</div>
    </div>
  );
}

function cpuTone(value: number) {
  if (value >= 90) return " !text-warn";
  if (value >= 75) return " !text-mid";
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
