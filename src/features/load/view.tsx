import { useState } from "react";

import { formatBytes, formatRate, percent } from "@shared/lib/format";
import { notify } from "@shared/notifications";
import type { KillResult, MachineStats } from "@shared/model/types";
import { appColor, cpuItems, gpuItems, memItems, shareSlices, TopRows } from "@shared/ui";

export function LoadView({
  stats,
  colorApps = false,
  onKillProgram,
}: {
  stats: MachineStats;
  colorApps?: boolean;
  onKillProgram: (name: string) => Promise<KillResult>;
}) {
  const [busy, setBusy] = useState<string | null>(null);

  const closeProgram = (name: string) => {
    setBusy(name);
    void onKillProgram(name)
      .then((result) => notify.info(result.message, undefined, { source: "Нагрузка" }))
      .catch((reason: unknown) => {
        notify.fromError(reason, "Не закрылось", { source: "Нагрузка" });
      })
      .finally(() => setBusy(null));
  };

  if (stats.memTotal === 0) {
    return <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Считаю нагрузку…</p>;
  }
  const cpu = Math.round(stats.cpu);
  const memPct = percent(stats.memUsed, stats.memTotal);
  const gpu = stats.gpuLoad == null ? null : Math.round(stats.gpuLoad);
  const ramShown = stats.ramTop ?? [];
  const gpuShown = (stats.gpuTop ?? []).filter((row) => row.gpu >= 1 || row.gpuMem > 0);
  const cpuSlices = colorApps
    ? shareSlices(
        (stats.cpuTop ?? [])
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
      <section className={`rounded-[14px] border bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 ${cpu >= 90 ? "border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)]" : "border-line"}`}>
        <p className="text-[12px] text-faint">Процессор</p>
        {stats.cpuName ? (
          <p className="mt-1 truncate text-[13.5px] tracking-tight text-ink" title={stats.cpuName}>
            {stats.cpuName}
          </p>
        ) : null}
        <div className={`flex items-center gap-3 ${stats.cpuName ? "mt-2.5" : "mt-1.5"}`}>
          <p
            className={`m-0 min-w-[104px] shrink-0 whitespace-nowrap font-mono text-[48px] font-[420] leading-[0.92] tracking-[-0.05em] tabular-nums ${cpuTone(cpu)}`}
          >
            {cpu}
            <span className="ml-[0.5em] text-[16px] font-[450] tracking-normal text-faint">%</span>
          </p>
          <div className="grid min-w-0 flex-1 grid-cols-3 gap-2">
            <Cell label="температура" value={degrees(stats.cpuTemp)} />
            <Cell label="мощность" value={watts(stats.cpuWatts)} />
            <Cell label="частота" value={gigahertz(stats.cpuMhz)} />
          </div>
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
          reserveRow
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
          reserveRow
        />
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <p className="text-[12px] text-faint">Видеокарта</p>
        <p className="mt-1 truncate text-[13.5px] tracking-tight text-ink">
          {stats.gpuName || "Не найдена"}
        </p>
        {gpu != null && (
          <>
            <div className="mt-2.5 flex items-center gap-3">
              <p
                className={`m-0 min-w-[104px] shrink-0 whitespace-nowrap font-mono text-[48px] font-[420] leading-[0.92] tracking-[-0.05em] tabular-nums ${cpuTone(gpu)}`}
              >
                {gpu}
                <span className="ml-[0.5em] text-[16px] font-[450] tracking-normal text-faint">%</span>
              </p>
              <div className="grid min-w-0 flex-1 grid-cols-3 gap-2">
                <Cell label="температура" value={degrees(stats.gpuTemp)} />
                <Cell label="мощность" value={watts(stats.gpuWatts)} />
                <Cell label="частота" value={megahertz(stats.gpuMhz)} />
              </div>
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
          reserveRow={gpu != null}
        />
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <div className="flex items-baseline justify-between gap-2">
          <p className="text-[12px] text-faint">Сеть</p>
          <span className="truncate font-mono text-[11px] text-muted">
            {[stats.netName, stats.netIp].filter(Boolean).join(" · ") || "Нет подключения"}
          </span>
        </div>
        <div className="mt-2.5 grid grid-cols-2 gap-2">
          <Cell label="↓ скачивание" value={formatRate(stats.netRxBps ?? 0)} />
          <Cell label="↑ отдача" value={formatRate(stats.netTxBps ?? 0)} />
        </div>
      </section>

      {(stats.disks ?? []).length > 0 ? (
        <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <div className="mb-2 flex items-baseline justify-between gap-2">
            <p className="text-[12px] text-faint">Диски</p>
            <span className="font-mono text-[11px] text-muted tabular-nums">
              {(() => {
                const list = stats.disks ?? [];
                const peak = Math.round(Math.max(0, ...list.map((d) => d.load ?? 0)));
                return `пик ${peak}%`;
              })()}
            </span>
          </div>
          <div className="flex flex-col gap-3">
            {(stats.disks ?? []).map((disk) => {
              const pct = percent(disk.used, disk.total);
              const free = Math.max(0, disk.total - disk.used);
              const meta = [disk.name, disk.kind, disk.fs].filter(Boolean).join(" · ");
              const loadPct = Math.round(disk.load ?? 0);
              const readBps = disk.readBps ?? 0;
              const writeBps = disk.writeBps ?? 0;
              const activeIo = loadPct > 0 || readBps > 0 || writeBps > 0;
              return (
                <div key={disk.mount}>
                  <div className="mb-1.5 flex items-baseline justify-between gap-2 text-[12px]">
                    <span className="min-w-0 truncate text-ink">
                      <span className="font-mono">{disk.mount}</span>
                      {meta ? <span className="ml-1.5 text-[11px] text-faint">{meta}</span> : null}
                    </span>
                    <span className="shrink-0 font-mono text-[11.5px] text-muted tabular-nums">
                      {formatBytes(free)} своб. · {Math.round(pct)}%
                    </span>
                  </div>
                  <div className="meter">
                    <i style={{ width: `${pct}%` }} />
                  </div>
                  <div className="mt-1.5 flex items-center justify-between gap-2 text-[11px] tabular-nums">
                    <div className="flex items-center gap-2">
                      <span className={`font-mono ${cpuTone(loadPct)}`}>
                        нагрузка {loadPct}%
                      </span>
                      <span className="inline-block h-1 w-14 overflow-hidden rounded-full bg-meter">
                        <span
                          className="block h-full rounded-full bg-signal transition-[width] duration-200"
                          style={{ width: `${Math.min(100, Math.max(0, loadPct))}%` }}
                        />
                      </span>
                    </div>
                    <span className={`font-mono ${activeIo ? "text-ink" : "text-faint"}`}>
                      Чт {formatRate(readBps)} · Зп {formatRate(writeBps)}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      ) : null}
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
    <div className="min-w-0 rounded-xl border border-line bg-raised px-2.5 py-2">
      <div className="truncate text-[11px] text-faint">{label}</div>
      <div className="mt-1 whitespace-nowrap font-mono text-[12px] text-ink tabular-nums">{value}</div>
    </div>
  );
}

function cpuTone(value: number) {
  if (value >= 90) return "text-warn";
  if (value >= 75) return "text-mid";
  return "text-ink";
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
