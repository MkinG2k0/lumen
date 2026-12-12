import { useState } from "react";

import { formatBytes, formatRate, percent } from "@shared/lib/format";
import { notify } from "@shared/notifications";
import type { KillResult, MachineStats } from "@shared/model/types";
import { cpuItems, gpuItems, memItems, shareSlices, TopRows } from "@shared/ui";
import { seriesStats, useLoadHistory } from "./history";
import { MiniBars, RingGauge, SegmentedBar, Sparkline, SpectrumPill, StatusBadge } from "./widgets";

const WIDGET_CARD =
  "aw-widget rounded-[18px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_40%),var(--color-surface)] p-3";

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
  const history = useLoadHistory(stats);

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
  const memPct = Math.round(percent(stats.memUsed, stats.memTotal));
  const memFree = Math.max(0, stats.memTotal - stats.memUsed);
  const gpu = stats.gpuLoad == null ? null : Math.round(stats.gpuLoad);
  const vramPct = Math.round(percent(stats.gpuMemUsed, stats.gpuMemTotal));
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

  const cpuAccent = loadAccent(cpu, "var(--color-signal)");
  const gpuAccent = gpu == null ? "var(--color-signal-3)" : loadAccent(gpu, "var(--color-signal-3)");
  const ramAccent = loadAccent(memPct, "var(--color-signal-2)");
  const vramAccent = loadAccent(vramPct, "var(--color-signal-4)");

  const cpuHist = seriesStats(history.cpu);
  const gpuHist = seriesStats(history.gpu);
  const rxPeak = seriesStats(history.netRx).max;
  const txPeak = seriesStats(history.netTx).max;
  const corePeak = stats.cores.length > 0 ? Math.round(Math.max(...stats.cores)) : 0;

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {/* CPU Widget */}
      <section
        className={`${WIDGET_CARD} ${cpu >= 90 ? "border-[color-mix(in_srgb,var(--color-warn)_40%,transparent)]" : ""}`}
      >
        <div className="flex items-start justify-between gap-2">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <CpuMark accent={cpuAccent} />
              <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
                Процессор
              </span>
            </div>
            {stats.cpuName ? (
              <p className="mt-0.5 truncate text-[13px] font-medium tracking-tight text-ink" title={stats.cpuName}>
                {stats.cpuName}
              </p>
            ) : null}
          </div>
          <StatusBadge label={loadStatus(cpu)} accent={cpuAccent} />
        </div>

        <div className="mt-3 flex items-center gap-3.5">
          <RingGauge value={cpu} accent={cpuAccent} caption="CPU" />
          <Sparkline
            data={history.cpu}
            accent={cpuAccent}
            maxHint={Math.max(40, Math.ceil(cpuHist.max / 10) * 10)}
            minLabel={`${Math.round(cpuHist.min)}%`}
            peakLabel={`${Math.round(cpuHist.max)}%`}
          />
        </div>

        <div className="mt-3 grid grid-cols-3 gap-2">
          <SpectrumPill
            label="темп."
            value={degrees(stats.cpuTemp)}
            ratio={tempRatio(stats.cpuTemp)}
            gradient="linear-gradient(90deg, var(--color-signal-2), var(--color-signal), var(--color-mid), var(--color-warn))"
            dotColor={tempAccent(stats.cpuTemp)}
          />
          <SpectrumPill
            label="мощность"
            value={watts(stats.cpuWatts)}
            ratio={wattsRatio(stats.cpuWatts, 200)}
            gradient="linear-gradient(90deg, var(--color-signal-5), var(--color-mid))"
            dotColor="var(--color-signal-5)"
          />
          <SpectrumPill
            label="частота"
            value={gigahertz(stats.cpuMhz)}
            ratio={mhzRatio(stats.cpuMhz, 6000)}
            gradient="linear-gradient(90deg, var(--color-signal-4), var(--color-signal-2))"
            dotColor="var(--color-signal-2)"
          />
        </div>

        {stats.cores.length > 0 ? (
          <div className="aw-subcard mt-2.5 rounded-xl border border-line bg-raised px-2.5 py-2">
            <div className="mb-1.5 flex items-center justify-between gap-2 text-[10px] font-semibold uppercase tracking-[0.06em]">
              <span className="text-faint">Ядра · {stats.cores.length}</span>
              <span className="font-mono text-muted tabular-nums">пик {corePeak}%</span>
            </div>
            <div className="flex h-7 w-full items-end gap-[2.5px]">
              {stats.cores.map((load, index) => {
                const kind = stats.coreKinds?.[index];
                const kindTag = kind ? ` (${kind})` : "";
                const pct = Math.max(10, Math.min(100, load));
                return (
                  <div
                    key={index}
                    title={`Ядро ${index}${kindTag}: ${Math.round(load)}%`}
                    className="relative flex h-full min-w-[4px] flex-1 items-end overflow-hidden rounded-full"
                    style={{ background: "var(--aw-track)" }}
                  >
                    <span
                      className="block w-full rounded-full transition-[height,background-color] duration-200"
                      style={{
                        height: `${pct}%`,
                        background: coreColor(load),
                      }}
                    />
                  </div>
                );
              })}
            </div>
          </div>
        ) : null}

        {colorApps ? (
          <div className="mt-2.5">
            <div className="mb-1.5 flex items-baseline justify-between text-[10.5px] font-medium">
              <span className="uppercase tracking-[0.06em] text-faint">По приложениям</span>
              <span className="font-mono text-muted tabular-nums">{cpu}%</span>
            </div>
            <SegmentedBar
              value={cpu}
              gradient={`linear-gradient(90deg, ${cpuAccent}, var(--color-signal-2))`}
              slices={cpuSlices}
            />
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

      {/* RAM Widget */}
      <section className={WIDGET_CARD}>
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <MemoryMark accent={ramAccent} />
            <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
              Память
            </span>
          </div>
          <div className="flex items-center gap-2">
            <span className="font-mono text-[11px] text-muted tabular-nums">
              {formatBytes(memFree)} своб.
            </span>
            <StatusBadge label={`${memPct}%`} accent={ramAccent} />
          </div>
        </div>

        <div className="mt-2 flex items-baseline justify-between gap-2">
          <div className="flex items-baseline gap-1.5">
            <span className="font-mono text-[22px] font-semibold tracking-[-0.03em] text-ink tabular-nums">
              {formatBytes(stats.memUsed)}
            </span>
            <span className="font-mono text-[11.5px] text-faint tabular-nums">
              / {formatBytes(stats.memTotal)}
            </span>
          </div>
          <div className="w-24 shrink-0">
            <MiniBars data={history.ram} accent={ramAccent} bars={14} height={20} />
          </div>
        </div>

        <div className="mt-2.5">
          <SegmentedBar
            value={memPct}
            gradient="linear-gradient(90deg, var(--color-signal-4), var(--color-signal-2), var(--color-signal))"
            slices={ramSlices}
          />
        </div>

        <TopRows
          items={memItems(stats.ramTop ?? [])}
          busy={busy}
          onClose={closeProgram}
          colors={colorApps}
          reserveRow
        />
      </section>

      {/* GPU Widget */}
      <section className={WIDGET_CARD}>
        <div className="flex items-start justify-between gap-2">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <GpuMark accent={gpuAccent} />
              <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
                Видеокарта
              </span>
            </div>
            <p className="mt-0.5 truncate text-[13px] font-medium tracking-tight text-ink">
              {stats.gpuName || "Не найдена"}
            </p>
          </div>
          {gpu != null ? <StatusBadge label={loadStatus(gpu)} accent={gpuAccent} /> : null}
        </div>

        {gpu != null ? (
          <>
            <div className="mt-3 flex items-center gap-3.5">
              <RingGauge value={gpu} accent={gpuAccent} caption="GPU" />
              <Sparkline
                data={history.gpu}
                accent={gpuAccent}
                maxHint={Math.max(40, Math.ceil(gpuHist.max / 10) * 10)}
                minLabel={`${Math.round(gpuHist.min)}%`}
                peakLabel={`${Math.round(gpuHist.max)}%`}
              />
            </div>

            <div className="mt-3 grid grid-cols-3 gap-2">
              <SpectrumPill
                label="темп."
                value={degrees(stats.gpuTemp)}
                ratio={tempRatio(stats.gpuTemp)}
                gradient="linear-gradient(90deg, var(--color-signal-2), var(--color-signal), var(--color-mid), var(--color-warn))"
                dotColor={tempAccent(stats.gpuTemp)}
              />
              <SpectrumPill
                label="мощность"
                value={watts(stats.gpuWatts)}
                ratio={wattsRatio(stats.gpuWatts, 350)}
                gradient="linear-gradient(90deg, var(--color-signal-5), var(--color-mid))"
                dotColor="var(--color-signal-5)"
              />
              <SpectrumPill
                label="частота"
                value={megahertz(stats.gpuMhz)}
                ratio={mhzRatio(stats.gpuMhz, 3000)}
                gradient="linear-gradient(90deg, var(--color-signal-3), var(--color-signal-2))"
                dotColor="var(--color-signal-3)"
              />
            </div>

            {colorApps ? (
              <div className="mt-2.5">
                <div className="mb-1.5 flex items-baseline justify-between text-[10.5px] font-medium">
                  <span className="uppercase tracking-[0.06em] text-faint">Нагрузка по приложениям</span>
                  <span className="font-mono text-muted tabular-nums">{gpu}%</span>
                </div>
                <SegmentedBar
                  value={gpu}
                  gradient={`linear-gradient(90deg, ${gpuAccent}, var(--color-signal-2))`}
                  slices={gpuSlices}
                />
              </div>
            ) : null}

            <div className="aw-subcard mt-2.5 rounded-xl border border-line bg-raised px-2.5 py-2">
              <div className="mb-1.5 flex items-center justify-between gap-2 text-[10.5px]">
                <span className="font-semibold uppercase tracking-[0.06em] text-faint">VRAM</span>
                <div className="flex items-center gap-1.5 font-mono tabular-nums">
                  <span className="text-ink">{formatBytes(stats.gpuMemUsed)}</span>
                  <span className="text-faint">/ {formatBytes(stats.gpuMemTotal)}</span>
                  <span
                    className="rounded-full px-1.5 py-px text-[9.5px] font-semibold"
                    style={{
                      color: vramAccent,
                      background: `color-mix(in srgb, ${vramAccent} 15%, transparent)`,
                    }}
                  >
                    {vramPct}%
                  </span>
                </div>
              </div>
              <SegmentedBar
                value={vramPct}
                gradient="linear-gradient(90deg, var(--color-signal-3), var(--color-signal-4), var(--color-signal-2))"
                slices={vramSlices}
              />
            </div>
          </>
        ) : null}

        <TopRows
          items={gpuItems(stats.gpuTop ?? [])}
          busy={busy}
          onClose={closeProgram}
          colors={colorApps}
          reserveRow={gpu != null}
        />
      </section>

      {/* Network Widget */}
      <section className={WIDGET_CARD}>
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <NetMark accent="var(--color-signal-2)" />
            <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
              Сеть
            </span>
          </div>
          <span className="inline-flex min-w-0 items-center gap-1.5 truncate font-mono text-[10.5px] text-muted">
            <i
              className="size-1.5 shrink-0 rounded-full"
              style={{
                background: stats.netIp ? "var(--color-signal)" : "var(--color-faint)",
                boxShadow: stats.netIp ? "0 0 6px var(--color-signal)" : "none",
              }}
              aria-hidden="true"
            />
            <span className="truncate">
              {[stats.netName, stats.netIp].filter(Boolean).join(" · ") || "Нет подключения"}
            </span>
          </span>
        </div>

        <div className="mt-2.5 grid grid-cols-2 gap-2">
          <div className="aw-subcard min-w-0 rounded-xl border border-line bg-raised px-2.5 py-2">
            <div className="flex items-center justify-between gap-1 text-[10px] font-semibold uppercase tracking-[0.06em]">
              <span style={{ color: "var(--color-signal-2)" }}>↓ Скачивание</span>
              <span className="font-mono text-[9.5px] font-normal text-faint tabular-nums">
                пик {formatRate(rxPeak)}
              </span>
            </div>
            <div className="mt-1 font-mono text-[15px] font-semibold tracking-tight text-ink tabular-nums">
              {formatRate(stats.netRxBps ?? 0)}
            </div>
            <div className="mt-2">
              <MiniBars data={history.netRx} accent="var(--color-signal-2)" bars={18} height={26} />
            </div>
          </div>

          <div className="aw-subcard min-w-0 rounded-xl border border-line bg-raised px-2.5 py-2">
            <div className="flex items-center justify-between gap-1 text-[10px] font-semibold uppercase tracking-[0.06em]">
              <span style={{ color: "var(--color-signal)" }}>↑ Отдача</span>
              <span className="font-mono text-[9.5px] font-normal text-faint tabular-nums">
                пик {formatRate(txPeak)}
              </span>
            </div>
            <div className="mt-1 font-mono text-[15px] font-semibold tracking-tight text-ink tabular-nums">
              {formatRate(stats.netTxBps ?? 0)}
            </div>
            <div className="mt-2">
              <MiniBars data={history.netTx} accent="var(--color-signal)" bars={18} height={26} />
            </div>
          </div>
        </div>
      </section>

      {/* Disks Widget */}
      {(stats.disks ?? []).length > 0 ? (
        <section className={WIDGET_CARD}>
          <div className="mb-2.5 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <DiskMark accent="var(--color-signal-5)" />
              <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
                Диски
              </span>
            </div>
            {(() => {
              const list = stats.disks ?? [];
              const peak = Math.round(Math.max(0, ...list.map((d) => d.load ?? 0)));
              return <StatusBadge label={`пик ${peak}%`} accent={loadAccent(peak, "var(--color-signal-5)")} />;
            })()}
          </div>

          <div className="flex flex-col gap-2">
            {(stats.disks ?? []).map((disk) => {
              const pct = Math.round(percent(disk.used, disk.total));
              const free = Math.max(0, disk.total - disk.used);
              const meta = [disk.name, disk.kind, disk.fs].filter(Boolean).join(" · ");
              const loadPct = Math.round(disk.load ?? 0);
              const readBps = disk.readBps ?? 0;
              const writeBps = disk.writeBps ?? 0;
              const ioAccent = loadAccent(loadPct, "var(--color-signal)");
              const capAccent = pct >= 90 ? "var(--color-warn)" : pct >= 75 ? "var(--color-mid)" : "var(--color-signal-2)";

              return (
                <div
                  key={disk.mount}
                  className="aw-subcard rounded-xl border border-line bg-raised px-2.5 py-2"
                >
                  <div className="mb-1.5 flex items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-1.5">
                      <span className="rounded-md bg-[var(--aw-track)] px-1.5 py-0.5 font-mono text-[10.5px] font-semibold text-ink">
                        {disk.mount}
                      </span>
                      {meta ? <span className="truncate text-[10.5px] text-faint">{meta}</span> : null}
                    </div>
                    <span className="shrink-0 font-mono text-[10.5px] text-muted tabular-nums">
                      {formatBytes(free)} своб. · <span style={{ color: capAccent }}>{pct}%</span>
                    </span>
                  </div>

                  <SegmentedBar
                    value={pct}
                    gradient={`linear-gradient(90deg, var(--color-signal-4), ${capAccent})`}
                  />

                  <div className="mt-2 flex items-center justify-between gap-2 font-mono text-[10px] tabular-nums">
                    <div className="flex items-center gap-1.5">
                      <span style={{ color: ioAccent }}>IO {loadPct}%</span>
                      <span
                        className="inline-block h-1 w-12 overflow-hidden rounded-full"
                        style={{ background: "var(--aw-track)" }}
                      >
                        <span
                          className="block h-full rounded-full transition-[width] duration-200"
                          style={{
                            width: `${Math.min(100, Math.max(0, loadPct))}%`,
                            background: ioAccent,
                          }}
                        />
                      </span>
                    </div>
                    <div className="flex items-center gap-2 text-muted">
                      <span>
                        <span style={{ color: "var(--color-signal-2)" }}>Чт</span> {formatRate(readBps)}
                      </span>
                      <span>
                        <span style={{ color: "var(--color-signal-5)" }}>Зп</span> {formatRate(writeBps)}
                      </span>
                    </div>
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

function loadAccent(value: number, normal: string) {
  if (value >= 90) return "var(--color-warn)";
  if (value >= 72) return "var(--color-mid)";
  return normal;
}

function loadStatus(value: number) {
  if (value >= 90) return "ПИК";
  if (value >= 70) return "ВЫСОКАЯ";
  if (value >= 25) return "АКТИВЕН";
  return "ТИХО";
}

function coreColor(load: number) {
  if (load >= 88) return "var(--color-warn)";
  if (load >= 65) return "var(--color-mid)";
  if (load >= 25) return "var(--color-signal)";
  if (load >= 8) return "var(--color-signal-2)";
  return "color-mix(in srgb, var(--color-signal-2) 42%, var(--aw-track))";
}

function tempAccent(value: number | null) {
  if (value == null) return "var(--color-faint)";
  if (value >= 85) return "var(--color-warn)";
  if (value >= 68) return "var(--color-mid)";
  if (value >= 45) return "var(--color-signal)";
  return "var(--color-signal-2)";
}

function tempRatio(value: number | null) {
  if (value == null) return null;
  return (value - 20) / 80;
}

function wattsRatio(value: number | null, max: number) {
  if (value == null) return null;
  return value / max;
}

function mhzRatio(mhz: number, max: number) {
  if (mhz <= 0) return null;
  return mhz / max;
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

function CpuMark({ accent }: { accent: string }) {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
      <rect x="3" y="3" width="6" height="6" rx="1.4" stroke={accent} strokeWidth="1.25" />
      <path
        d="M4.5 1.2v1.3M7.5 1.2v1.3M4.5 9.5v1.3M7.5 9.5v1.3M1.2 4.5h1.3M1.2 7.5h1.3M9.5 4.5h1.3M9.5 7.5h1.3"
        stroke={accent}
        strokeWidth="1.15"
        strokeLinecap="round"
      />
    </svg>
  );
}

function MemoryMark({ accent }: { accent: string }) {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
      <rect x="1.5" y="3.2" width="9" height="5.6" rx="1.3" stroke={accent} strokeWidth="1.2" />
      <path d="M4 5.2v1.6M6 5.2v1.6M8 5.2v1.6" stroke={accent} strokeWidth="1.2" strokeLinecap="round" />
    </svg>
  );
}

function GpuMark({ accent }: { accent: string }) {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
      <rect x="1.5" y="2.6" width="9" height="6.8" rx="1.5" stroke={accent} strokeWidth="1.2" />
      <circle cx="4.6" cy="6" r="1.5" stroke={accent} strokeWidth="1.15" />
      <path d="M7.6 4.8h1.4M7.6 7.2h1.4" stroke={accent} strokeWidth="1.15" strokeLinecap="round" />
    </svg>
  );
}

function NetMark({ accent }: { accent: string }) {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
      <path
        d="M2 5.2a5.8 5.8 0 0 1 8 0M3.8 7.2a3.3 3.3 0 0 1 4.4 0"
        stroke={accent}
        strokeWidth="1.2"
        strokeLinecap="round"
      />
      <circle cx="6" cy="9.2" r="1" fill={accent} />
    </svg>
  );
}

function DiskMark({ accent }: { accent: string }) {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
      <rect x="2" y="2" width="8" height="8" rx="1.6" stroke={accent} strokeWidth="1.2" />
      <circle cx="6" cy="5.5" r="1.5" stroke={accent} strokeWidth="1.15" />
      <path d="M4.2 8.4h3.6" stroke={accent} strokeWidth="1.15" strokeLinecap="round" />
    </svg>
  );
}
