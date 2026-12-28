import { useId } from "react";

import type { HwSensor } from "@shared/model/types";

export function sensorAccent(sensor: Pick<HwSensor, "sensorType" | "value">): string {
  const val = sensor.value ?? 0;
  switch (sensor.sensorType) {
    case "Temperature":
      if (val >= 85) return "var(--color-warn)";
      if (val >= 70) return "var(--color-mid)";
      return "var(--color-signal-5)";
    case "Power":
      return "var(--color-signal-5)";
    case "Clock":
    case "Throughput":
    case "Data":
    case "SmallData":
      return "var(--color-signal-2)";
    case "Voltage":
      return "var(--color-signal-3)";
    case "Load":
    case "Control":
    case "Level":
      if (val >= 90) return "var(--color-warn)";
      return "var(--color-signal-4)";
    case "Fan":
    default:
      return "var(--color-signal)";
  }
}

export function sensorKindAccent(sensorType: string): string {
  return sensorAccent({ sensorType, value: null });
}

export function rangeRatio(
  value: number | null | undefined,
  min: number | null | undefined,
  max: number | null | undefined,
): number | null {
  if (value == null || min == null || max == null) return null;
  if (!Number.isFinite(value) || !Number.isFinite(min) || !Number.isFinite(max)) return null;
  const span = max - min;
  if (span <= 0.0001) return 0.5;
  return Math.max(0.05, Math.min(1, (value - min) / span));
}

export function DetailSparkline({ points, accent }: { points: number[]; accent: string }) {
  const gradId = useId();
  if (points.length < 2) {
    return (
      <div className="aw-subcard flex h-14 items-center justify-center rounded-xl border border-line/70 bg-raised text-[11px] text-faint">
        Накопление истории…
      </div>
    );
  }
  const min = Math.min(...points);
  const max = Math.max(...points);
  const span = Math.max(max - min, 0.001);
  const w = 280;
  const h = 56;
  const padY = 6;
  const coords = points.map((val, idx) => {
    const x = (idx / Math.max(points.length - 1, 1)) * w;
    const y = h - padY - ((val - min) / span) * (h - padY * 2);
    return { x, y };
  });
  const linePath = coords
    .map((pt, index) => `${index === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
    .join(" ");
  const areaPath = `${linePath} L${w.toFixed(1)},${(h - 2).toFixed(1)} L0,${(h - 2).toFixed(1)} Z`;
  const last = coords[coords.length - 1] ?? { x: w, y: h / 2 };

  return (
    <div className="aw-subcard relative overflow-hidden rounded-xl border border-line/70 bg-raised px-2 pt-2 pb-1.5">
      <div className="mb-1 flex items-center justify-between text-[9.5px] font-mono uppercase tracking-[0.06em] text-faint">
        <span>история · 15 мин</span>
        <span className="inline-flex items-center gap-1 text-muted">
          <i
            className="size-1.5 rounded-full"
            style={{ background: accent, boxShadow: `0 0 6px ${accent}` }}
            aria-hidden="true"
          />
          LIVE
        </span>
      </div>
      <div className="relative h-14 w-full">
        <svg viewBox={`0 0 ${w} ${h}`} className="block h-full w-full" preserveAspectRatio="none">
          <defs>
            <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor={accent} stopOpacity="0.18" />
              <stop offset="100%" stopColor={accent} stopOpacity="0" />
            </linearGradient>
          </defs>
          {[0.25, 0.5, 0.75].map((ratio) => (
            <line
              key={ratio}
              x1={w * ratio}
              y1={2}
              x2={w * ratio}
              y2={h - 2}
              stroke="var(--aw-grid)"
              strokeWidth="1"
              strokeDasharray="2 3"
              vectorEffect="non-scaling-stroke"
            />
          ))}
          <path d={areaPath} fill={`url(#${gradId})`} />
          <path
            d={linePath}
            fill="none"
            stroke={accent}
            strokeWidth="1.75"
            strokeLinejoin="round"
            strokeLinecap="round"
            vectorEffect="non-scaling-stroke"
          />
        </svg>
        <span
          className="pointer-events-none absolute size-2 -translate-x-1/2 -translate-y-1/2 rounded-full"
          style={{
            left: `${(last.x / w) * 100}%`,
            top: `${(last.y / h) * 100}%`,
            background: accent,
            boxShadow: `0 0 0 3px color-mix(in srgb, ${accent} 24%, transparent), 0 0 8px ${accent}`,
          }}
          aria-hidden="true"
        />
      </div>
    </div>
  );
}

export function TileSparkline({ points, accent }: { points: number[]; accent: string }) {
  const gradId = useId();
  const w = 140;
  const h = 42;
  if (points.length < 2) {
    return (
      <svg
        viewBox={`0 0 ${w} ${h}`}
        className="h-[42px] min-w-[68px] flex-1 opacity-35"
        preserveAspectRatio="none"
      >
        <line
          x1="2"
          x2={w - 2}
          y1={h / 2}
          y2={h / 2}
          stroke="var(--color-line)"
          strokeWidth="1.5"
          strokeDasharray="3 4"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
    );
  }
  const min = Math.min(...points);
  const max = Math.max(...points);
  const span = Math.max(max - min, 0.5);
  const coords = points.map((val, idx) => {
    const x = 2 + (idx / Math.max(points.length - 1, 1)) * (w - 6);
    const y = h - 5 - ((val - min) / span) * (h - 10);
    return { x, y };
  });
  const linePath = coords
    .map((pt, index) => `${index === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
    .join(" ");
  const last = coords[coords.length - 1] ?? { x: w - 4, y: h / 2 };
  const areaPath = `${linePath} L${last.x.toFixed(1)},${(h - 2).toFixed(1)} L2,${(h - 2).toFixed(1)} Z`;

  return (
    <div className="relative h-[42px] min-w-[68px] flex-1">
      <svg
        viewBox={`0 0 ${w} ${h}`}
        className="block h-full w-full"
        preserveAspectRatio="none"
      >
        <defs>
          <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={accent} stopOpacity="0.16" />
            <stop offset="100%" stopColor={accent} stopOpacity="0" />
          </linearGradient>
        </defs>
        <line
          x1={w * 0.5}
          y1={3}
          x2={w * 0.5}
          y2={h - 3}
          stroke="var(--aw-grid)"
          strokeWidth="1"
          strokeDasharray="2 3"
          vectorEffect="non-scaling-stroke"
        />
        <path d={areaPath} fill={`url(#${gradId})`} />
        <path
          d={linePath}
          fill="none"
          stroke={accent}
          strokeWidth="1.6"
          strokeLinejoin="round"
          strokeLinecap="round"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
      <span
        className="pointer-events-none absolute size-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full"
        style={{
          left: `${(last.x / w) * 100}%`,
          top: `${(last.y / h) * 100}%`,
          background: accent,
          boxShadow: `0 0 0 2.5px color-mix(in srgb, ${accent} 24%, transparent), 0 0 6px ${accent}`,
        }}
        aria-hidden="true"
      />
    </div>
  );
}
