import { useId } from "react";

import type { PrayerName, PrayerTimings } from "@shared/model/types";
import { parseClockMinutes, PRAYER_ORDER, PRAYER_SHORT_LABELS } from "./model";

export function prayerAccent(name: PrayerName): string {
  switch (name) {
    case "fajr":
      return "var(--color-signal-4)";
    case "dhuhr":
      return "var(--color-signal-5)";
    case "asr":
      return "var(--color-signal-2)";
    case "maghrib":
      return "var(--color-signal-3)";
    case "isha":
      return "var(--color-signal-4)";
  }
}

export function PrayerRing({
  progress,
  remainingText,
  accent,
  size = 86,
  stroke = 7,
}: {
  progress: number;
  remainingText: string;
  accent: string;
  size?: number;
  stroke?: number;
}) {
  const clamped = Math.max(0, Math.min(100, Math.round(progress)));
  const radius = (size - stroke) / 2;
  const circumference = 2 * Math.PI * radius;
  const arcFraction = 0.75;
  const arcLength = circumference * arcFraction;
  const filledLength = (arcLength * Math.max(clamped, 3)) / 100;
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
              transition: "stroke-dasharray 300ms cubic-bezier(0.22, 1, 0.36, 1)",
              filter: `drop-shadow(0 0 6px color-mix(in srgb, ${accent} 45%, transparent))`,
            }}
          />
        </g>
      </svg>
      <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center px-2 text-center">
        <span className="font-mono text-[15px] font-semibold tracking-[-0.03em] text-ink tabular-nums">
          {remainingText}
        </span>
        <span className="mt-0.5 text-[8.5px] font-semibold uppercase tracking-[0.08em] text-faint">
          осталось
        </span>
      </div>
    </div>
  );
}

/**
 * Astronomical solar day curve (00:00 -> 24:00) inspired by WatchOS Solar / Daylight widgets.
 * Peaks near Dhuhr/solar noon, crosses horizon near Sunrise and Maghrib.
 */
export function SolarDayArc({
  timings,
  sunrise,
  nextPrayer,
  remainingSeconds,
}: {
  timings: PrayerTimings;
  sunrise: string;
  nextPrayer: PrayerName | null;
  remainingSeconds: number;
}) {
  const dayGradId = useId();
  const nightGradId = useId();
  const w = 260;
  const h = 68;
  const horizonY = 41;
  const amp = 27;

  const sunriseMin = parseClockMinutes(sunrise) ?? 360;
  const sunsetMin = parseClockMinutes(timings.maghrib) ?? 1140;
  const noonMin = (sunriseMin + sunsetMin) / 2;
  const dayHalfSpan = Math.max(120, (sunsetMin - sunriseMin) / 2);

  const solarY = (minute: number) => {
    // Cosine wave aligned so sunrise and sunset sit right on horizonY, peaking at noonMin
    const phase = ((minute - noonMin) / dayHalfSpan) * (Math.PI / 2);
    const val = Math.cos(Math.max(-Math.PI, Math.min(Math.PI, phase)));
    return horizonY - val * amp * (val >= 0 ? 1 : 0.62);
  };

  const samples = 48;
  const curvePts: { x: number; y: number }[] = [];
  for (let i = 0; i <= samples; i += 1) {
    const min = (i / samples) * 1440;
    const x = (min / 1440) * w;
    const y = solarY(min);
    curvePts.push({ x, y });
  }

  const linePath = curvePts
    .map((pt, idx) => `${idx === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
    .join(" ");
  const dayAreaPath = `${linePath} L${w},${horizonY} L0,${horizonY} Z`;

  // Derive current minute from nextPrayer - remainingSeconds if available, else local clock
  let nowMin: number;
  const nextMin = nextPrayer ? parseClockMinutes(timings[nextPrayer]) : null;
  if (nextMin != null && Number.isFinite(remainingSeconds) && remainingSeconds >= 0) {
    nowMin = (((nextMin - remainingSeconds / 60) % 1440) + 1440) % 1440;
  } else {
    const now = new Date();
    nowMin = now.getHours() * 60 + now.getMinutes();
  }

  const nowX = (nowMin / 1440) * w;
  const nowY = solarY(nowMin);
  const isDaylight = nowMin >= sunriseMin && nowMin <= sunsetMin;
  const nowAccent = isDaylight ? "var(--color-signal-5)" : "var(--color-signal-4)";

  const markers = PRAYER_ORDER.map((name) => {
    const min = parseClockMinutes(timings[name]);
    if (min == null) return null;
    return {
      name,
      min,
      x: (min / 1440) * w,
      y: solarY(min),
      isNext: nextPrayer === name,
      accent: prayerAccent(name),
    };
  }).filter((item): item is NonNullable<typeof item> => item !== null);

  return (
    <div className="aw-subcard rounded-xl border border-line/70 bg-raised px-2.5 pt-2 pb-1.5">
      <div className="mb-1 flex items-center justify-between gap-2 text-[9.5px] font-mono uppercase tracking-[0.06em]">
        <span className="text-faint">солнечный цикл</span>
        <span className="text-muted">
          {sunrise ? `Восход ${sunrise}` : "День"} · Закат {timings.maghrib || "—"}
        </span>
      </div>

      <div className="relative h-[68px] w-full">
        <svg viewBox={`0 0 ${w} ${h}`} className="block h-full w-full" preserveAspectRatio="none">
          <defs>
            <linearGradient id={dayGradId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="var(--color-signal-5)" stopOpacity="0.18" />
              <stop offset="100%" stopColor="var(--color-signal-5)" stopOpacity="0" />
            </linearGradient>
            <linearGradient id={nightGradId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="var(--color-signal-4)" stopOpacity="0.16" />
              <stop offset="100%" stopColor="var(--color-signal-4)" stopOpacity="0" />
            </linearGradient>
          </defs>

          {/* Quarter day vertical ticks */}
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

          {/* Horizon line */}
          <line
            x1={0}
            y1={horizonY}
            x2={w}
            y2={horizonY}
            stroke="var(--color-line)"
            strokeWidth="1"
            vectorEffect="non-scaling-stroke"
          />

          <path d={dayAreaPath} fill={`url(#${dayGradId})`} />
          <path
            d={linePath}
            fill="none"
            stroke="var(--color-signal-5)"
            strokeOpacity="0.72"
            strokeWidth="1.5"
            strokeLinecap="round"
            vectorEffect="non-scaling-stroke"
          />
        </svg>

        {/* Prayer markers rendered in HTML so dots are always circular */}
        {markers.map((marker) => (
          <span
            key={marker.name}
            title={`${PRAYER_SHORT_LABELS[marker.name]} · ${timings[marker.name]}`}
            className="pointer-events-none absolute -translate-x-1/2 -translate-y-1/2 rounded-full"
            style={{
              left: `${(marker.x / w) * 100}%`,
              top: `${(marker.y / h) * 100}%`,
              width: marker.isNext ? 7 : 5,
              height: marker.isNext ? 7 : 5,
              background: marker.isNext ? "var(--color-signal)" : marker.accent,
              opacity: marker.isNext ? 1 : 0.72,
              boxShadow: marker.isNext ? "0 0 8px var(--color-signal)" : "none",
            }}
            aria-hidden="true"
          />
        ))}

        {/* Current sun/moon position */}
        <span
          className="pointer-events-none absolute size-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full border border-black/50"
          style={{
            left: `${(nowX / w) * 100}%`,
            top: `${(nowY / h) * 100}%`,
            background: "#ffffff",
            boxShadow: `0 0 0 3px color-mix(in srgb, ${nowAccent} 30%, transparent), 0 0 10px ${nowAccent}`,
          }}
          aria-hidden="true"
        />
      </div>

      <div className="mt-0.5 flex items-center justify-between font-mono text-[9px] text-faint">
        <span>00:00</span>
        <span>06:00</span>
        <span>12:00</span>
        <span>18:00</span>
        <span>24:00</span>
      </div>
    </div>
  );
}
