import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { sampleStats } from "@shared/api/mocks";
import { formatBytes, formatRate } from "@shared/lib/format";
import type { HwMonSnapshot, MachineStats } from "@shared/model/types";
import { appColor } from "@shared/ui";
import {
  EMPTY_DOCK_LOAD_HISTORY,
  SAMPLE_DOCK_LOAD_HISTORY,
  SAMPLE_DOCK_LOAD_METRICS,
  type DockLoadBar,
  type DockLoadHistory,
  type DockLoadMetric,
  type DockLoadMetricId,
  type DockLoadStatTile,
} from "../sensors-summary";
import { getCachedSensors, getCachedStats, ingestCachedSensors, setCachedStats } from "./cache";
import { FlyoutCard, FlyoutFooter, FlyoutFooterLink } from "./shell";

export const SENSORS_FLYOUT_WIDTH = 340;
export const SENSORS_FLYOUT_DEFAULT_HEIGHT = 520;

export type FlyoutTopApp = {
  name: string;
  value: string;
  sharePct: number;
  closable: boolean;
};

export type FlyoutTopSection = {
  title: string;
  items: FlyoutTopApp[];
};

const PROTECTED_APPS = new Set(["Lumen", "Рабочий стол"]);
const MAX_TOP_APPS = 6;

export function selectTopAppsForMetric(
  metricId: DockLoadMetricId | null,
  stats: MachineStats | null,
  combinedKind: "cpu" | "ram" = "cpu",
): FlyoutTopSection | null {
  if (metricId === "net") return null;
  const kind = metricId ?? combinedKind;

  if (kind === "ram") {
    const rows = (stats?.ramTop ?? []).filter((r) => r.memory > 0).slice(0, MAX_TOP_APPS);
    return {
      title: "Топ по ОЗУ",
      items: rows.map((row) => ({
        name: row.name,
        value: formatBytes(row.memory),
        sharePct:
          stats && stats.memTotal > 0 ? Math.min(100, (row.memory / stats.memTotal) * 100) : 0,
        closable: !PROTECTED_APPS.has(row.name),
      })),
    };
  }

  if (kind === "cpu") {
    const rows = (stats?.cpuTop ?? []).filter((r) => r.cpu >= 1).slice(0, MAX_TOP_APPS);
    return {
      title: "Топ по CPU",
      items: rows.map((row) => ({
        name: row.name,
        value: `${Math.round(row.cpu)}%`,
        sharePct: Math.min(100, row.cpu),
        closable: !PROTECTED_APPS.has(row.name),
      })),
    };
  }

  if (kind === "gpu") {
    const rows = (stats?.gpuTop ?? [])
      .filter((r) => r.gpu >= 1 || r.gpuMem > 0)
      .slice(0, MAX_TOP_APPS);
    return {
      title: "Топ по GPU",
      items: rows.map((row) => {
        const parts = [
          row.gpu >= 1 ? `${Math.round(row.gpu)}%` : "",
          row.gpuMem > 0 ? formatBytes(row.gpuMem) : "",
        ].filter(Boolean);
        const sharePct =
          row.gpu >= 1
            ? Math.min(100, row.gpu)
            : stats && stats.gpuMemTotal > 0
              ? Math.min(100, (row.gpuMem / stats.gpuMemTotal) * 100)
              : 0;
        return {
          name: row.name,
          value: parts.join(" · "),
          sharePct,
          closable: !PROTECTED_APPS.has(row.name),
        };
      }),
    };
  }

  const rows = (stats?.diskTop ?? []).filter((r) => (r.diskBps ?? 0) > 0).slice(0, MAX_TOP_APPS);
  const peak = Math.max(...rows.map((r) => r.diskBps ?? 0), 1);
  return {
    title: "Топ по диску",
    items: rows.map((row) => ({
      name: row.name,
      value: formatRate(row.diskBps ?? 0),
      sharePct: Math.min(100, ((row.diskBps ?? 0) / peak) * 100),
      closable: !PROTECTED_APPS.has(row.name),
    })),
  };
}

const METRIC_TITLES: Record<DockLoadMetricId, string> = {
  cpu: "Нагрузка CPU",
  ram: "Оперативная память",
  disk: "Накопители",
  net: "Сеть",
  gpu: "Видеокарта",
};

function toneClass(tone?: "normal" | "warn" | "hot"): string {
  if (tone === "hot") return "text-rose-400";
  if (tone === "warn") return "text-amber-300";
  return "";
}

export function SensorsFlyout({
  seq,
  metricId = null,
  width = null,
}: {
  seq: number;
  metricId?: DockLoadMetricId | null;
  width?: number | null;
}) {
  const cardRef = useRef<HTMLDivElement>(null);
  const cardWidth =
    typeof width === "number" && Number.isFinite(width) && width >= 320
      ? Math.round(width)
      : SENSORS_FLYOUT_WIDTH;

  const [state, setState] = useState<{
    connected: boolean;
    metrics: DockLoadMetric[];
    history: DockLoadHistory;
  }>(() => {
    if (!desktop()) {
      return {
        connected: true,
        metrics: SAMPLE_DOCK_LOAD_METRICS,
        history: SAMPLE_DOCK_LOAD_HISTORY,
      };
    }
    const cached = getCachedSensors();
    if (cached && cached.metrics.length > 0) {
      return {
        connected: cached.connected,
        metrics: cached.metrics,
        history: cached.history,
      };
    }
    return {
      connected: false,
      metrics: [],
      history: EMPTY_DOCK_LOAD_HISTORY,
    };
  });

  useEffect(() => {
    if (!desktop()) return;
    let stop = false;

    const syncFromCache = () => {
      const cached = getCachedSensors();
      if (!stop && cached) {
        setState({
          connected: cached.connected,
          metrics: cached.metrics,
          history: cached.history,
        });
      }
    };

    const pull = () => {
      void api
        .hwmonSnapshot()
        .then((snap) => {
          if (stop) return;
          const next = ingestCachedSensors(snap);
          setState({
            connected: next.connected,
            metrics: next.metrics,
            history: next.history,
          });
        })
        .catch(() => undefined);
    };

    const cached = getCachedSensors();
    if (!cached || Date.now() - cached.lastTickAt > 1500) {
      pull();
    } else {
      syncFromCache();
    }

    const unlisten = listen<HwMonSnapshot>("hwmon-tick", (event) => {
      if (!stop && event.payload) {
        const next = ingestCachedSensors(event.payload);
        setState({
          connected: next.connected,
          metrics: next.metrics,
          history: next.history,
        });
      }
    });

    const fallbackId = window.setInterval(() => {
      const cur = getCachedSensors();
      if (!stop && (!cur || Date.now() - cur.lastTickAt > 1800)) {
        pull();
      }
    }, 1500);

    return () => {
      stop = true;
      window.clearInterval(fallbackId);
      void unlisten.then((drop) => drop());
    };
  }, []);

  const [stats, setStats] = useState<MachineStats | null>(() =>
    desktop() ? getCachedStats() : sampleStats,
  );
  const [combinedTopKind, setCombinedTopKind] = useState<"cpu" | "ram">("cpu");
  const [busyApp, setBusyApp] = useState<string | null>(null);
  const [statusNote, setStatusNote] = useState<{ text: string; isError?: boolean } | null>(null);
  const statusTimerRef = useRef<number | null>(null);
  const refreshTimerRef = useRef<number | null>(null);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (statusTimerRef.current !== null) window.clearTimeout(statusTimerRef.current);
      if (refreshTimerRef.current !== null) window.clearTimeout(refreshTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (!desktop()) return;
    let stop = false;
    void api
      .statsSnapshot()
      .then((next) => {
        if (!stop && next) {
          setCachedStats(next);
          setStats(next);
        }
      })
      .catch(() => undefined);
    const unlisten = listen<MachineStats>("stats-tick", (event) => {
      if (!stop && event.payload) {
        setCachedStats(event.payload);
        setStats(event.payload);
      }
    });
    return () => {
      stop = true;
      void unlisten.then((drop) => drop());
    };
  }, []);

  const showStatusNote = (text: string, isError = false) => {
    if (statusTimerRef.current !== null) {
      window.clearTimeout(statusTimerRef.current);
    }
    setStatusNote({ text, isError });
    statusTimerRef.current = window.setTimeout(() => {
      statusTimerRef.current = null;
      if (mountedRef.current) setStatusNote(null);
    }, 2500);
  };

  const handleCloseApp = (name: string) => {
    if (busyApp !== null) return;
    setBusyApp(name);
    void api
      .killProgram(name)
      .then((res) => {
        if (!mountedRef.current) return;
        showStatusNote(res.message);
        if (res.killed > 0) {
          setStats((prev) => {
            if (!prev) return prev;
            const next: MachineStats = {
              ...prev,
              cpuTop: prev.cpuTop.filter((r) => r.name !== name),
              ramTop: prev.ramTop.filter((r) => r.name !== name),
              gpuTop: prev.gpuTop.filter((r) => r.name !== name),
              diskTop: prev.diskTop?.filter((r) => r.name !== name),
            };
            setCachedStats(next);
            return next;
          });
          if (desktop()) {
            if (refreshTimerRef.current !== null) window.clearTimeout(refreshTimerRef.current);
            refreshTimerRef.current = window.setTimeout(() => {
              refreshTimerRef.current = null;
              void api
                .statsSnapshot()
                .then((fresh) => {
                  if (mountedRef.current && fresh) {
                    setCachedStats(fresh);
                    setStats(fresh);
                  }
                })
                .catch(() => undefined);
            }, 350);
          }
        }
      })
      .catch((err: unknown) => {
        if (!mountedRef.current) return;
        showStatusNote(err instanceof Error ? err.message : String(err), true);
      })
      .finally(() => {
        if (mountedRef.current) setBusyApp(null);
      });
  };

  const metrics = state.metrics.length > 0 ? state.metrics : SAMPLE_DOCK_LOAD_METRICS;
  const visibleMetrics = metricId
    ? metrics.filter((metric) => metric.id === metricId)
    : metrics;
  const shownMetrics = visibleMetrics.length > 0 ? visibleMetrics : metrics.slice(0, 1);
  const current = shownMetrics[0];
  const singleMode = Boolean(metricId) && shownMetrics.length === 1;
  const title = metricId ? METRIC_TITLES[metricId] : "Нагрузка ПК";
  const topSection = selectTopAppsForMetric(metricId, stats, combinedTopKind);

  // Fixed height for single-metric flyouts so switching tabs in the toolbar never resizes or flickers the window.
  useLayoutEffect(() => {
    if (singleMode) {
      void api.dockFlyoutResize(cardWidth, SENSORS_FLYOUT_DEFAULT_HEIGHT);
      return;
    }
    const el = cardRef.current;
    if (!el) return;
    const syncSize = () => {
      const h = Math.min(640, Math.max(160, Math.ceil(el.scrollHeight) + 2));
      void api.dockFlyoutResize(cardWidth, h);
    };
    syncSize();
    const obs = typeof ResizeObserver !== "undefined" ? new ResizeObserver(syncSize) : null;
    obs?.observe(el);
    return () => obs?.disconnect();
  }, [seq, singleMode, cardWidth, shownMetrics.length]);

  return (
    <FlyoutCard
      style={
        singleMode
          ? { width: cardWidth, height: SENSORS_FLYOUT_DEFAULT_HEIGHT }
          : { width: cardWidth }
      }
    >
      <div ref={cardRef} className={`flex flex-col ${singleMode ? "h-full" : ""}`}>
        {/* Header */}
        <div className="flex shrink-0 items-start justify-between gap-2 px-3.5 pt-3 pb-2.5">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              {singleMode && current ? (
                <i
                  className="size-2 shrink-0 rounded-full"
                  style={{ background: current.accent }}
                  aria-hidden="true"
                />
              ) : null}
              <span className="truncate text-[13px] font-semibold leading-tight tracking-[-0.01em]">
                {title}
              </span>
            </div>
            {singleMode && current?.deviceName ? (
              <div
                className="mt-0.5 truncate text-[11px] leading-tight opacity-50"
                title={current.deviceName}
              >
                {current.deviceName}
              </div>
            ) : null}
          </div>

          <span
            className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2 py-0.5 text-[10px] font-medium tracking-[0.04em] ${
              state.connected
                ? "border-emerald-400/20 bg-emerald-400/10 text-emerald-300"
                : "border-white/10 bg-white/[0.04] opacity-60"
            }`}
          >
            <i
              className="size-1.5 rounded-full"
              style={{
                background: state.connected ? "#34d399" : "rgba(255,255,255,0.4)",
              }}
              aria-hidden="true"
            />
            {state.connected ? "LIVE" : "ОФЛАЙН"}
          </span>
        </div>

        {/* Body */}
        <div
          className={`flex flex-col gap-2.5 px-3.5 pb-3 ${
            singleMode ? "min-h-0 flex-1 overflow-y-auto" : ""
          }`}
        >
          {shownMetrics.map((metric) => (
            <MetricDetailSection
              key={metric.id}
              metric={metric}
              points={state.history[metric.id] ?? []}
              compact={!singleMode}
            />
          ))}
          {topSection ? (
            <TopAppsCard
              section={topSection}
              accent={current?.accent ?? "#60a5fa"}
              busyApp={busyApp}
              statusNote={statusNote}
              combinedKind={metricId === null ? combinedTopKind : null}
              onChangeCombinedKind={setCombinedTopKind}
              onCloseApp={handleCloseApp}
            />
          ) : null}
        </div>

        {/* Footer */}
        {desktop() ? (
          <FlyoutFooter className="shrink-0">
            <FlyoutFooterLink
              label="Открыть «Датчики»"
              onClick={() => {
                void api.dockFlyoutClose();
                void api.show("sensors");
              }}
            />
            <span className="text-[10.5px] opacity-40">Esc — закрыть</span>
          </FlyoutFooter>
        ) : null}
      </div>
    </FlyoutCard>
  );
}

function MetricDetailSection({
  metric,
  points,
  compact,
}: {
  metric: DockLoadMetric;
  points: number[];
  compact: boolean;
}) {
  const statTiles: DockLoadStatTile[] =
    metric.stats && metric.stats.length > 0
      ? metric.stats
      : metric.details.map((d) => ({ label: d.label, value: d.value }));

  return (
    <div className="flex flex-col gap-2">
      {/* Hero + Sparkline card */}
      <div className="relative overflow-hidden rounded-xl border border-white/[0.07] bg-white/[0.03] px-3 pt-2.5 pb-2">
        <div className="flex items-end justify-between gap-2">
          <div className="min-w-0">
            {compact ? (
              <div className="mb-1 flex items-center gap-1.5">
                <i
                  className="size-1.5 shrink-0 rounded-full"
                  style={{ background: metric.accent }}
                  aria-hidden="true"
                />
                <span className="text-[11px] font-medium opacity-80">{metric.label}</span>
                {metric.deviceName ? (
                  <span className="truncate text-[10px] opacity-45">{metric.deviceName}</span>
                ) : null}
              </div>
            ) : null}
            <div className="flex items-baseline gap-1 font-mono tabular-nums">
              <b className="text-[26px] font-semibold leading-none tracking-[-0.03em]">
                {metric.primary}
              </b>
              {metric.unit ? (
                <span className="text-[12px] font-medium opacity-60">{metric.unit}</span>
              ) : null}
            </div>
          </div>

          {metric.sessionRange ? (
            <div className="flex items-center gap-2 font-mono text-[10px] tabular-nums opacity-60">
              <span>
                <span className="opacity-65">мин </span>
                {metric.sessionRange.min}
              </span>
              {metric.sessionRange.avg ? (
                <span>
                  <span className="opacity-65">ср </span>
                  {metric.sessionRange.avg}
                </span>
              ) : null}
              <span>
                <span className="opacity-65">макс </span>
                {metric.sessionRange.max}
              </span>
            </div>
          ) : metric.subline ? (
            <span className="font-mono text-[11px] tabular-nums opacity-65">{metric.subline}</span>
          ) : null}
        </div>

        <div className="mt-2">
          <FlyoutSparkline
            points={points}
            accent={metric.accent}
            fixedMax={metric.graphMax}
            height={compact ? 34 : 48}
          />
        </div>
      </div>

      {/* Progress bars (RAM / Virtual / VRAM / Disk capacity) */}
      {!compact && metric.bars && metric.bars.length > 0 ? (
        <div className="flex flex-col gap-2 rounded-xl border border-white/[0.06] bg-white/[0.025] px-3 py-2">
          {metric.bars.map((bar) => (
            <MetricProgressBar key={bar.label} bar={bar} fallbackAccent={metric.accent} />
          ))}
        </div>
      ) : null}

      {/* Per-core CPU load strip */}
      {!compact && metric.cores && metric.cores.length >= 2 ? (
        <CoreActivityStrip cores={metric.cores} accent={metric.accent} />
      ) : null}

      {/* 2-column stat tiles */}
      {statTiles.length > 0 ? (
        <div className="grid grid-cols-2 gap-1.5">
          {statTiles.map((tile) => (
            <div
              key={tile.label}
              className="flex min-w-0 flex-col justify-between rounded-lg border border-white/[0.06] bg-white/[0.025] px-2.5 py-2"
            >
              <span className="truncate text-[10px] leading-tight opacity-55">{tile.label}</span>
              <span
                className={`mt-1 truncate font-mono text-[13px] font-medium leading-tight tabular-nums ${toneClass(tile.tone)}`}
              >
                {tile.value}
              </span>
              {tile.sub ? (
                <span className="mt-0.5 truncate font-mono text-[9.5px] leading-tight tabular-nums opacity-45">
                  {tile.sub}
                </span>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}

function MetricProgressBar({
  bar,
  fallbackAccent,
}: {
  bar: DockLoadBar;
  fallbackAccent: string;
}) {
  const pct = Math.max(0, Math.min(100, bar.percent));
  const fill = pct >= 90 ? "#fb7185" : pct >= 80 ? "#fbbf24" : (bar.accent ?? fallbackAccent);
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-baseline justify-between gap-2 text-[10.5px]">
        <span className="truncate opacity-65">{bar.label}</span>
        <span className="shrink-0 font-mono tabular-nums opacity-90">{bar.value}</span>
      </div>
      <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
        <div
          className="h-full rounded-full transition-[width] duration-300"
          style={{ width: `${pct.toFixed(1)}%`, background: fill }}
        />
      </div>
    </div>
  );
}

function CoreActivityStrip({ cores, accent }: { cores: number[]; accent: string }) {
  const shown = cores.slice(0, 32);
  const peak = Math.round(Math.max(...shown));
  return (
    <div className="rounded-xl border border-white/[0.06] bg-white/[0.025] px-3 py-2">
      <div className="mb-1.5 flex items-center justify-between text-[10px]">
        <span className="opacity-55">Нагрузка по ядрам ({cores.length})</span>
        <span className="font-mono tabular-nums opacity-75">пик {peak}%</span>
      </div>
      <div className="flex h-6 items-end gap-[2px]" aria-hidden="true">
        {shown.map((val, idx) => {
          const pct = Math.max(8, Math.min(100, val));
          const barColor = val >= 90 ? "#fb7185" : val >= 75 ? "#fbbf24" : accent;
          return (
            <div
              key={idx}
              className="flex h-full flex-1 items-end overflow-hidden rounded-[2px] bg-white/[0.05]"
            >
              <div
                className="w-full rounded-[2px] transition-[height] duration-300"
                style={{
                  height: `${pct.toFixed(0)}%`,
                  background: barColor,
                  opacity: 0.35 + (pct / 100) * 0.65,
                }}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
}

function FlyoutSparkline({
  points,
  accent,
  fixedMax,
  height = 48,
}: {
  points: number[];
  accent: string;
  fixedMax: number | null;
  height?: number;
}) {
  const gradId = useId();
  const w = 280;
  const h = height;

  const series = points.length >= 2 ? points : points.length === 1 ? [points[0], points[0]] : [0, 0];
  const peak = fixedMax ?? Math.max(...series, 1);
  const span = Math.max(peak, 0.001);

  const coords = series.map((val, idx) => {
    const x = (idx / Math.max(series.length - 1, 1)) * (w - 4) + 2;
    const norm = Math.max(0, Math.min(1, val / span));
    const y = h - 3 - norm * (h - 8);
    return { x, y };
  });

  const linePath = coords
    .map((pt, i) => `${i === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
    .join(" ");
  const last = coords[coords.length - 1];
  const first = coords[0];
  const areaPath = `${linePath} L${last.x.toFixed(1)},${h.toFixed(1)} L${first.x.toFixed(1)},${h.toFixed(1)} Z`;

  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      className="block w-full"
      style={{ height }}
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={accent} stopOpacity="0.28" />
          <stop offset="100%" stopColor={accent} stopOpacity="0.01" />
        </linearGradient>
      </defs>
      {/* Subtle horizontal gridlines */}
      <line
        x1="0"
        y1={(h * 0.25).toFixed(1)}
        x2={w}
        y2={(h * 0.25).toFixed(1)}
        stroke="rgba(255,255,255,0.06)"
        strokeDasharray="2 3"
        strokeWidth="1"
        vectorEffect="non-scaling-stroke"
      />
      <line
        x1="0"
        y1={(h * 0.55).toFixed(1)}
        x2={w}
        y2={(h * 0.55).toFixed(1)}
        stroke="rgba(255,255,255,0.06)"
        strokeDasharray="2 3"
        strokeWidth="1"
        vectorEffect="non-scaling-stroke"
      />
      <line
        x1="0"
        y1={(h * 0.85).toFixed(1)}
        x2={w}
        y2={(h * 0.85).toFixed(1)}
        stroke="rgba(255,255,255,0.05)"
        strokeWidth="1"
        vectorEffect="non-scaling-stroke"
      />
      <path d={areaPath} fill={`url(#${gradId})`} />
      <path
        d={linePath}
        fill="none"
        stroke={accent}
        strokeWidth="1.75"
        strokeLinecap="round"
        strokeLinejoin="round"
        vectorEffect="non-scaling-stroke"
      />
      {points.length > 0 ? (
        <circle cx={last.x} cy={last.y} r="2.75" fill={accent} />
      ) : null}
    </svg>
  );
}

function TopAppsCard({
  section,
  accent,
  busyApp,
  statusNote,
  combinedKind,
  onChangeCombinedKind,
  onCloseApp,
}: {
  section: FlyoutTopSection;
  accent: string;
  busyApp: string | null;
  statusNote: { text: string; isError?: boolean } | null;
  combinedKind: "cpu" | "ram" | null;
  onChangeCombinedKind: (kind: "cpu" | "ram") => void;
  onCloseApp: (name: string) => void;
}) {
  return (
    <div className="flex flex-col gap-1.5 rounded-xl border border-white/[0.06] bg-white/[0.025] px-3 py-2">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[10.5px] font-medium opacity-65">{section.title}</span>
        {statusNote ? (
          <span
            className={`truncate text-[10px] font-medium ${
              statusNote.isError ? "text-rose-400" : "text-emerald-300"
            }`}
          >
            {statusNote.text}
          </span>
        ) : combinedKind !== null ? (
          <div className="flex items-center gap-1">
            {(
              [
                ["cpu", "CPU"],
                ["ram", "ОЗУ"],
              ] as const
            ).map(([id, label]) => {
              const active = combinedKind === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => onChangeCombinedKind(id)}
                  className={`cursor-pointer rounded-md border px-1.5 py-0.5 text-[9.5px] font-medium transition-colors ${
                    active
                      ? "border-white/20 bg-white/10 opacity-95"
                      : "border-transparent bg-transparent opacity-50 hover:opacity-80"
                  }`}
                >
                  {label}
                </button>
              );
            })}
          </div>
        ) : null}
      </div>

      {section.items.length === 0 ? (
        <div className="py-1 text-[11px] opacity-45">Нет активных приложений</div>
      ) : (
        <ul className="m-0 flex list-none flex-col gap-1 p-0">
          {section.items.map((item) => {
            const pct = Math.max(0, Math.min(100, item.sharePct));
            const dotColor = appColor(item.name);
            return (
              <li key={item.name} className="min-w-0">
                <div className="relative flex items-center gap-2 overflow-hidden rounded-lg px-1.5 py-1 transition-colors hover:bg-white/[0.04]">
                  {pct > 0 ? (
                    <span
                      aria-hidden="true"
                      className="pointer-events-none absolute bottom-0 left-1.5 h-[1.5px] rounded-full opacity-55"
                      style={{
                        width: `calc((100% - 12px) * ${(pct / 100).toFixed(3)})`,
                        background: accent,
                      }}
                    />
                  ) : null}
                  <i
                    className="size-1.5 shrink-0 rounded-full"
                    style={{ background: dotColor }}
                    aria-hidden="true"
                  />
                  <span className="min-w-0 flex-1 truncate text-[11.5px] leading-tight">
                    {item.name}
                  </span>
                  <span className="shrink-0 font-mono text-[11px] leading-tight tabular-nums opacity-75">
                    {busyApp === item.name ? "…" : item.value}
                  </span>
                  {item.closable ? (
                    <button
                      type="button"
                      className="inline-flex size-5 shrink-0 cursor-pointer items-center justify-center rounded-md border-0 bg-transparent p-0 opacity-50 transition-colors hover:bg-rose-500/20 hover:text-rose-300 hover:opacity-100 disabled:cursor-default disabled:opacity-30"
                      title={`Закрыть ${item.name}`}
                      aria-label={`Закрыть ${item.name}`}
                      disabled={busyApp !== null}
                      onClick={() => onCloseApp(item.name)}
                    >
                      <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
                        <path
                          d="M2.2 2.2l5.6 5.6M7.8 2.2L2.2 7.8"
                          stroke="currentColor"
                          strokeWidth="1.4"
                          strokeLinecap="round"
                        />
                      </svg>
                    </button>
                  ) : (
                    <span className="inline-flex size-5 shrink-0" aria-hidden="true" />
                  )}
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
