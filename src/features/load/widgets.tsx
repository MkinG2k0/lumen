import { useId } from "react";

import { appColor } from "@shared/ui";

export function RingGauge({
  value,
  accent,
  size = 86,
  stroke = 7,
  caption,
}: {
  value: number;
  accent: string;
  size?: number;
  stroke?: number;
  caption?: string;
}) {
  const clamped = Math.max(0, Math.min(100, Math.round(value)));
  const radius = (size - stroke) / 2;
  const circumference = 2 * Math.PI * radius;
  // 270° open Apple Watch style arc (starts at 135°, sweeps 270°)
  const arcFraction = 0.75;
  const arcLength = circumference * arcFraction;
  const filledLength = (arcLength * Math.max(clamped, 2)) / 100;
  const cx = size / 2;
  const cy = size / 2;
  const gradId = useId();

  return (
    <div
      className="relative inline-flex shrink-0 items-center justify-center select-none"
      style={{ width: size, height: size }}
    >
      <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} className="overflow-visible">
        <defs>
          <linearGradient id={gradId} x1="0%" y1="100%" x2="100%" y2="0%">
            <stop offset="0%" stopColor={accent} stopOpacity="0.65" />
            <stop offset="100%" stopColor={accent} stopOpacity="1" />
          </linearGradient>
        </defs>
        <g transform={`rotate(135 ${cx} ${cy})`}>
          <circle
            cx={cx}
            cy={cy}
            r={radius}
            fill="none"
            stroke="var(--aw-track)"
            strokeWidth={stroke}
            strokeDasharray={`${arcLength} ${circumference}`}
            strokeLinecap="round"
          />
          <circle
            cx={cx}
            cy={cy}
            r={radius}
            fill="none"
            stroke={`url(#${gradId})`}
            strokeWidth={stroke}
            strokeDasharray={`${filledLength} ${circumference}`}
            strokeLinecap="round"
            style={{
              transition: "stroke-dasharray 260ms cubic-bezier(0.22, 1, 0.36, 1), stroke 220ms ease",
              filter: `drop-shadow(0 0 6px color-mix(in srgb, ${accent} 45%, transparent))`,
            }}
          />
        </g>
      </svg>
      <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center">
        <div className="flex items-baseline leading-none">
          <span className="font-mono text-[26px] font-semibold tracking-[-0.04em] text-ink tabular-nums">
            {clamped}
          </span>
          <span className="ml-0.5 font-mono text-[11px] font-medium text-muted">%</span>
        </div>
        {caption ? (
          <span className="mt-1 text-[9px] font-semibold uppercase tracking-[0.08em] text-faint">
            {caption}
          </span>
        ) : null}
      </div>
    </div>
  );
}

export function Sparkline({
  data,
  accent,
  maxHint = 100,
  minLabel,
  peakLabel,
  height = 72,
}: {
  data: readonly number[];
  accent: string;
  maxHint?: number;
  minLabel?: string;
  peakLabel?: string;
  height?: number;
}) {
  const gradId = useId();
  const width = 240;
  const padTop = 7;
  const padBottom = 5;
  const plotH = height - padTop - padBottom;

  const samples = data.length >= 2 ? data : data.length === 1 ? [data[0] ?? 0, data[0] ?? 0] : [0, 0];
  const peak = Math.max(maxHint, ...samples, 1);

  const points = samples.map((val, index) => {
    const x = samples.length === 1 ? width : (index / (samples.length - 1)) * width;
    const norm = Math.max(0, Math.min(1, val / peak));
    const y = padTop + plotH * (1 - norm);
    return { x, y };
  });

  const linePath = points
    .map((pt, index) => `${index === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
    .join(" ");

  const areaPath = `${linePath} L${width.toFixed(1)},${(padTop + plotH).toFixed(1)} L0,${(padTop + plotH).toFixed(1)} Z`;
  const last = points[points.length - 1] ?? { x: width, y: padTop + plotH };

  return (
    <div className="flex min-w-0 flex-1 flex-col justify-between">
      <div className="mb-1 flex items-center justify-between gap-2 text-[10px] font-medium tabular-nums">
        <div className="flex items-center gap-2 text-faint">
          {minLabel ? (
            <span>
              МИН <span className="font-mono text-muted">{minLabel}</span>
            </span>
          ) : null}
          {peakLabel ? (
            <span>
              ПИК <span className="font-mono text-ink">{peakLabel}</span>
            </span>
          ) : null}
        </div>
        <span className="inline-flex items-center gap-1 font-mono text-[9.5px] uppercase tracking-[0.06em] text-muted">
          <i
            className="size-1.5 rounded-full"
            style={{
              background: accent,
              boxShadow: `0 0 6px ${accent}`,
            }}
            aria-hidden="true"
          />
          LIVE
        </span>
      </div>

      <div className="relative w-full rounded-lg">
        <svg
          viewBox={`0 0 ${width} ${height}`}
          preserveAspectRatio="none"
          className="block w-full"
          style={{ height }}
          aria-hidden="true"
        >
          <defs>
            <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor={accent} stopOpacity="0.18" />
              <stop offset="100%" stopColor={accent} stopOpacity="0" />
            </linearGradient>
          </defs>

          {/* Subtle Apple Watch vertical grid ticks */}
          {[0.25, 0.5, 0.75].map((ratio) => (
            <line
              key={ratio}
              x1={width * ratio}
              y1={2}
              x2={width * ratio}
              y2={height - 2}
              stroke="var(--aw-grid)"
              strokeWidth="1"
              strokeDasharray="2 3"
              vectorEffect="non-scaling-stroke"
            />
          ))}
          <line
            x1={0}
            y1={padTop + plotH * 0.5}
            x2={width}
            y2={padTop + plotH * 0.5}
            stroke="var(--aw-grid)"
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
        </svg>
        <span
          className="pointer-events-none absolute size-2 -translate-x-1/2 -translate-y-1/2 rounded-full"
          style={{
            left: `${(last.x / width) * 100}%`,
            top: `${(last.y / height) * 100}%`,
            background: accent,
            boxShadow: `0 0 0 3px color-mix(in srgb, ${accent} 24%, transparent), 0 0 8px ${accent}`,
          }}
          aria-hidden="true"
        />
      </div>

      <div className="mt-1 flex items-center justify-between font-mono text-[9.5px] uppercase tracking-[0.05em] text-faint">
        <span>{formatAgoLabel(data.length)}</span>
        <span>{formatAgoLabel(Math.ceil(data.length / 2))}</span>
        <span className="text-muted">сейчас</span>
      </div>
    </div>
  );
}

function formatAgoLabel(sampleCount: number): string {
  const secs = Math.min(900, Math.round(Math.max(0, sampleCount - 1) * 1.5));
  if (secs <= 0) return "−15м";
  if (secs >= 870) return "−15м";
  if (secs >= 60) {
    const mins = secs / 60;
    return mins >= 10 || Math.abs(mins - Math.round(mins)) < 0.05
      ? `−${Math.round(mins)}м`
      : `−${mins.toFixed(1)}м`;
  }
  return `−${secs}с`;
}

export function MiniBars({
  data,
  accent,
  bars = 20,
  height = 30,
}: {
  data: readonly number[];
  accent: string;
  bars?: number;
  height?: number;
}) {
  const padded: number[] = [];
  if (data.length > bars) {
    for (let i = 0; i < bars; i += 1) {
      const start = Math.floor((i * data.length) / bars);
      const end = Math.max(start + 1, Math.floor(((i + 1) * data.length) / bars));
      let sum = 0;
      for (let j = start; j < end; j += 1) sum += data[j] ?? 0;
      padded.push(sum / (end - start));
    }
  } else {
    const missing = Math.max(0, bars - data.length);
    for (let i = 0; i < missing; i += 1) padded.push(0);
    for (const item of data) padded.push(item);
  }

  const peak = Math.max(...padded, 1);

  return (
    <div
      className="flex w-full items-end gap-[2.5px]"
      style={{ height }}
      aria-hidden="true"
    >
      {padded.map((value, index) => {
        const isLast = index === padded.length - 1;
        const pct = value <= 0 ? 10 : Math.max(14, Math.min(100, (value / peak) * 100));
        return (
          <span
            key={index}
            className="flex-1 rounded-full transition-[height,opacity] duration-200"
            style={{
              height: `${pct}%`,
              background: value <= 0 ? "var(--aw-track)" : accent,
              opacity: value <= 0 ? 0.55 : isLast ? 1 : 0.45 + (index / padded.length) * 0.45,
            }}
          />
        );
      })}
    </div>
  );
}

export function SpectrumPill({
  label,
  value,
  ratio,
  gradient,
  dotColor,
}: {
  label: string;
  value: string;
  /** 0..1 normalized position on the spectrum bar */
  ratio: number | null;
  gradient: string;
  dotColor: string;
}) {
  const clamped = ratio == null ? null : Math.max(0.06, Math.min(0.94, ratio));

  return (
    <div className="aw-subcard min-w-0 rounded-xl border border-line bg-raised px-2.5 py-2">
      <div className="flex items-center justify-between gap-1.5">
        <span className="truncate text-[10px] font-semibold uppercase tracking-[0.06em] text-faint">
          {label}
        </span>
        <i
          className="size-1.5 shrink-0 rounded-full"
          style={{ background: dotColor }}
          aria-hidden="true"
        />
      </div>
      <div className="mt-1 whitespace-nowrap font-mono text-[13px] font-semibold tracking-tight text-ink tabular-nums">
        {value}
      </div>
      <div className="relative mt-2 h-1.5 w-full rounded-full" style={{ background: "var(--aw-track)" }}>
        <div
          className="h-full rounded-full opacity-90"
          style={{
            width: clamped == null ? "0%" : `${Math.round(clamped * 100)}%`,
            background: gradient,
            transition: "width 240ms ease",
          }}
        />
        {clamped != null ? (
          <span
            className="absolute top-1/2 size-2 -translate-x-1/2 -translate-y-1/2 rounded-full border border-black/60"
            style={{
              left: `${Math.round(clamped * 100)}%`,
              background: "#ffffff",
              boxShadow: `0 0 6px ${dotColor}`,
              transition: "left 240ms ease",
            }}
          />
        ) : null}
      </div>
    </div>
  );
}

export function SegmentedBar({
  value,
  gradient,
  slices,
}: {
  value: number;
  gradient: string;
  slices?: { name: string; share: number }[];
}) {
  const fill = Math.max(0, Math.min(100, value));
  const colored = (slices ?? []).filter((slice) => slice.share > 0.2);
  const coloredSum = colored.reduce((sum, slice) => sum + slice.share, 0);
  const rest = Math.max(0, fill - coloredSum);
  const split = colored.length > 0;

  return (
    <div
      className="relative h-2.5 w-full overflow-hidden rounded-full"
      style={{ background: "var(--aw-track)" }}
    >
      {split ? (
        <div className="flex h-full w-full gap-[1.5px]">
          {colored.map((slice) => (
            <span
              key={slice.name}
              title={slice.name}
              className="block h-full first:rounded-l-full last:rounded-r-full transition-[width] duration-200"
              style={{ width: `${slice.share}%`, background: appColor(slice.name) }}
            />
          ))}
          {rest > 0.3 ? (
            <span
              className="block h-full rounded-r-full transition-[width] duration-200"
              style={{ width: `${rest}%`, background: gradient }}
            />
          ) : null}
        </div>
      ) : (
        <div
          className="h-full rounded-full transition-[width] duration-200"
          style={{ width: `${fill}%`, background: gradient }}
        />
      )}
      {/* Apple Watch quarter notches */}
      {[25, 50, 75].map((mark) => (
        <span
          key={mark}
          className="pointer-events-none absolute top-0 bottom-0 w-px bg-black/45"
          style={{ left: `${mark}%` }}
          aria-hidden="true"
        />
      ))}
    </div>
  );
}

export function StatusBadge({ label, accent }: { label: string; accent: string }) {
  return (
    <span
      className="inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 font-mono text-[9.5px] font-semibold uppercase tracking-[0.06em]"
      style={{
        color: accent,
        background: `color-mix(in srgb, ${accent} 14%, transparent)`,
        boxShadow: `inset 0 0 0 1px color-mix(in srgb, ${accent} 28%, transparent)`,
      }}
    >
      {label}
    </span>
  );
}
