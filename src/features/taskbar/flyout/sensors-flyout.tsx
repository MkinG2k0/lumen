import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import type { HwMonSnapshot } from "@shared/model/types";
import {
  EMPTY_DOCK_LOAD_HISTORY,
  SAMPLE_DOCK_LOAD_HISTORY,
  SAMPLE_DOCK_LOAD_METRICS,
  appendDockLoadHistory,
  extractDockLoadSummary,
  type DockLoadHistory,
  type DockLoadMetric,
  type DockLoadMetricId,
} from "../sensors-summary";
import { FlyoutCard } from "./shell";

export const SENSORS_FLYOUT_WIDTH = 308;
export const SENSORS_FLYOUT_DEFAULT_HEIGHT = 196;

const METRIC_TITLES: Record<DockLoadMetricId, string> = {
  cpu: "Нагрузка CPU",
  ram: "Оперативная память",
  disk: "Диск",
  net: "Сеть",
  gpu: "Видеокарта",
};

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
    typeof width === "number" && Number.isFinite(width) && width >= 160
      ? Math.round(width)
      : SENSORS_FLYOUT_WIDTH;
  const [state, setState] = useState<{
    connected: boolean;
    metrics: DockLoadMetric[];
    history: DockLoadHistory;
  }>(() => ({
    connected: !desktop(),
    metrics: desktop() ? [] : SAMPLE_DOCK_LOAD_METRICS,
    history: desktop() ? EMPTY_DOCK_LOAD_HISTORY : SAMPLE_DOCK_LOAD_HISTORY,
  }));

  useEffect(() => {
    let stop = false;
    let lastTickAt = 0;

    const ingest = (snap: HwMonSnapshot) => {
      lastTickAt = Date.now();
      const metrics = extractDockLoadSummary(snap);
      setState((prev) => ({
        connected: snap.connected,
        metrics,
        history: appendDockLoadHistory(prev.history, metrics),
      }));
    };

    const pull = () => {
      void api
        .hwmonSnapshot()
        .then((snap) => {
          if (!stop) ingest(snap);
        })
        .catch(() => undefined);
    };

    pull();
    const unlisten = desktop()
      ? listen<HwMonSnapshot>("hwmon-tick", (event) => {
          if (!stop && event.payload) ingest(event.payload);
        })
      : null;

    const fallbackId = desktop()
      ? window.setInterval(() => {
          if (!stop && Date.now() - lastTickAt > 1800) {
            pull();
          }
        }, 1500)
      : null;

    return () => {
      stop = true;
      if (fallbackId !== null) window.clearInterval(fallbackId);
      if (unlisten) void unlisten.then((drop) => drop());
    };
  }, []);

  const metrics = state.metrics.length > 0 ? state.metrics : SAMPLE_DOCK_LOAD_METRICS;
  const visibleMetrics = metricId
    ? metrics.filter((metric) => metric.id === metricId)
    : metrics;
  const shownMetrics = visibleMetrics.length > 0 ? visibleMetrics : metrics.slice(0, 1);
  const title = metricId ? METRIC_TITLES[metricId] : "Нагрузка ПК";

  useLayoutEffect(() => {
    const el = cardRef.current;
    if (!el) return;
    const syncSize = () => {
      const h = Math.min(640, Math.max(130, Math.ceil(el.scrollHeight) + 2));
      void api.dockFlyoutResize(cardWidth, h);
    };
    syncSize();
    const obs = typeof ResizeObserver !== "undefined" ? new ResizeObserver(syncSize) : null;
    obs?.observe(el);
    return () => obs?.disconnect();
  }, [seq, metricId, cardWidth, shownMetrics.length]);

  return (
    <FlyoutCard style={{ width: cardWidth }}>
      <div ref={cardRef} className="flex flex-col gap-2">
        <div className="flyout-head">
          <span className="flyout-title">{title}</span>
          <span className="flyout-ups-mode inline-flex items-center gap-1.5">
            <i
              className="size-1.5 rounded-full"
              style={{
                background: state.connected ? "#34d399" : "rgba(255,255,255,0.35)",
              }}
              aria-hidden="true"
            />
            {state.connected ? "LIVE" : "Датчики"}
          </span>
        </div>

        <div className="flex flex-col gap-1.5">
          {shownMetrics.map((metric) => (
            <div
              key={metric.id}
              className="relative overflow-hidden rounded-[10px] border border-white/[0.07] bg-white/[0.03] px-2.5 py-2"
            >
              <div className="relative z-[1] flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <i
                      className="size-1.5 shrink-0 rounded-full"
                      style={{ background: metric.accent }}
                      aria-hidden="true"
                    />
                    <span className="text-[11px] font-medium tracking-[0.02em] opacity-85">
                      {metric.label}
                    </span>
                    {metric.deviceName ? (
                      <span className="truncate text-[10px] opacity-45" title={metric.deviceName}>
                        {metric.deviceName}
                      </span>
                    ) : null}
                  </div>
                  <div className="mt-1 flex items-baseline gap-1 font-mono tabular-nums">
                    <b className="text-[18px] font-medium leading-none tracking-[-0.02em]">
                      {metric.primary}
                    </b>
                    {metric.unit ? (
                      <span className="text-[11px] opacity-65">{metric.unit}</span>
                    ) : null}
                  </div>
                </div>
                <FlyoutSparkline
                  points={state.history[metric.id] ?? []}
                  accent={metric.accent}
                  fixedMax={metric.graphMax}
                />
              </div>

              {metric.details.length > 0 ? (
                <div className="relative z-[1] mt-1.5 flex flex-wrap gap-x-3 gap-y-0.5 border-t border-white/[0.06] pt-1.5 text-[10.5px] tabular-nums">
                  {metric.details.map((row) => (
                    <span key={row.label} className="inline-flex items-baseline gap-1">
                      <span className="opacity-55">{row.label}:</span>
                      <span className="font-mono opacity-90">{row.value}</span>
                    </span>
                  ))}
                </div>
              ) : null}
            </div>
          ))}
        </div>

        {desktop() ? (
          <button
            type="button"
            className="mt-0.5 w-full rounded-lg border border-white/10 bg-white/5 py-1.5 text-[11.5px] font-medium text-inherit transition-colors hover:bg-white/10"
            onClick={() => {
              void api.dockFlyoutClose();
              void api.show("sensors");
            }}
          >
            Открыть «Датчики»
          </button>
        ) : null}
      </div>
    </FlyoutCard>
  );
}

function FlyoutSparkline({
  points,
  accent,
  fixedMax,
}: {
  points: number[];
  accent: string;
  fixedMax: number | null;
}) {
  const gradId = useId();
  const w = 112;
  const h = 32;
  if (points.length < 2) {
    return <div className="h-8 w-[112px] shrink-0" aria-hidden="true" />;
  }
  const peak = fixedMax ?? Math.max(...points, 1);
  const span = Math.max(peak, 0.001);
  const coords = points.map((val, idx) => {
    const x = (idx / Math.max(points.length - 1, 1)) * w;
    const norm = Math.max(0, Math.min(1, val / span));
    const y = h - 2 - norm * (h - 5);
    return { x, y };
  });
  const linePath = coords
    .map((pt, i) => `${i === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
    .join(" ");
  const areaPath = `${linePath} L${w.toFixed(1)},${h.toFixed(1)} L0,${h.toFixed(1)} Z`;

  return (
    <svg
      width={w}
      height={h}
      viewBox={`0 0 ${w} ${h}`}
      className="h-8 w-[112px] shrink-0"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={accent} stopOpacity="0.26" />
          <stop offset="100%" stopColor={accent} stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d={areaPath} fill={`url(#${gradId})`} />
      <path
        d={linePath}
        fill="none"
        stroke={accent}
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
        vectorEffect="non-scaling-stroke"
      />
    </svg>
  );
}
