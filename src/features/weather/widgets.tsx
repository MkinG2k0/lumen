import { useEffect, useState } from "react";

import { api } from "@shared/api";
import type {
  WeatherCitySuggestion,
  WeatherDailyPoint,
  WeatherHourlyPoint,
  WeatherUnit,
} from "@shared/model/types";
import { WeatherIcon } from "./icons";
import {
  computeTempBarSegment,
  computeWeekTempRange,
  formatDayLabel,
  formatRainChance,
  formatTemp,
  SUGGESTED_WEATHER_CITIES,
  uvMeta,
  wmoMeta,
} from "./model";

function parseClockMinutes(hhmm: string): number | null {
  const m = /^(\d{2}):(\d{2})$/.exec(hhmm.trim());
  if (!m) return null;
  const h = Number(m[1]);
  const min = Number(m[2]);
  if (h > 23 || min > 59) return null;
  return h * 60 + min;
}

/**
 * Apple Weather–style UV Index card with full-spectrum bar + glowing position dot.
 */
export function UvSpectrumCard({
  currentUv,
  todayMaxUv,
  peakHour,
}: {
  currentUv: number;
  todayMaxUv: number;
  peakHour: string | null;
}) {
  const meta = uvMeta(currentUv);
  const posPct = Math.max(3, Math.min(97, meta.ratio * 100));
  const peakPct = Math.max(3, Math.min(97, Math.min(1, Math.max(0, todayMaxUv) / 11) * 100));

  return (
    <div className="aw-widget flex flex-col justify-between rounded-[18px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
      <div className="flex items-center justify-between gap-1.5">
        <span className="text-[9.5px] font-semibold uppercase tracking-[0.08em] text-faint">
          УФ-индекс
        </span>
        <span
          className="rounded-full px-1.5 py-0.5 text-[9.5px] font-semibold"
          style={{
            color: meta.colorVar,
            background: "color-mix(in srgb, currentColor 14%, transparent)",
          }}
        >
          {meta.label}
        </span>
      </div>

      <div className="mt-2 flex items-baseline justify-between gap-2">
        <span className="font-mono text-[28px] font-semibold leading-none tracking-tight tabular-nums text-ink">
          {meta.value.toFixed(meta.value >= 10 ? 0 : 1)}
        </span>
        <span className="font-mono text-[10.5px] tabular-nums text-faint">
          пик <b className="font-semibold text-ink/90">{todayMaxUv.toFixed(1)}</b>
          {peakHour ? ` · ${peakHour}` : ""}
        </span>
      </div>

      {/* Apple Weather UV spectrum bar */}
      <div className="relative my-3 h-1.5 w-full rounded-full bg-[linear-gradient(90deg,#30d158_0%,#ffd60a_30%,#ff9f0a_58%,#ff453a_82%,#bf5af2_100%)]">
        {/* Subtle peak marker */}
        {todayMaxUv > currentUv + 0.3 ? (
          <span
            className="absolute top-1/2 h-2.5 w-0.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-white/55"
            style={{ left: `${peakPct}%` }}
            title={`Пик сегодня: ${todayMaxUv.toFixed(1)}`}
          />
        ) : null}
        {/* Current UV glowing dot */}
        <span
          className="absolute top-1/2 size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-surface bg-white"
          style={{
            left: `${posPct}%`,
            boxShadow: `0 0 8px ${meta.colorVar}`,
          }}
        />
      </div>

      <div className="truncate text-[10.5px] text-muted">
        {meta.value >= 8
          ? "Высокий риск — избегайте солнца"
          : meta.value >= 6
            ? "Рекомендуется SPF и очки"
            : meta.value >= 3
              ? "Умеренное солнце днём"
              : "Защита не требуется"}
      </div>
    </div>
  );
}

/**
 * Apple OLED–style Rain Probability card with slim vertical bars and dashed time gridlines.
 */
export function RainChartCard({
  currentChance,
  todayMaxChance,
  precipitationMm,
  hourly,
}: {
  currentChance: number;
  todayMaxChance: number;
  precipitationMm: number;
  hourly: readonly WeatherHourlyPoint[];
}) {
  const next12 = hourly.slice(0, 12);
  const peakPoint = next12.reduce<WeatherHourlyPoint | null>(
    (best, pt) => (!best || pt.rainChance > best.rainChance ? pt : best),
    null,
  );

  return (
    <div className="aw-widget flex flex-col justify-between rounded-[18px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
      <div className="flex items-center justify-between gap-1.5">
        <span className="text-[9.5px] font-semibold uppercase tracking-[0.08em] text-faint">
          Дождь
        </span>
        <span className="font-mono text-[10px] tabular-nums text-faint">
          {precipitationMm > 0 ? `${precipitationMm.toFixed(1)} мм` : "0 мм"}
        </span>
      </div>

      <div className="mt-2 flex items-baseline justify-between gap-1.5">
        <span
          className="font-mono text-[28px] font-semibold leading-none tracking-tight tabular-nums"
          style={{
            color: currentChance >= 35 ? "var(--color-signal-2)" : "var(--color-ink)",
          }}
        >
          {formatRainChance(currentChance)}
        </span>
        <span className="truncate font-mono text-[10.5px] tabular-nums text-faint">
          пик <b className="font-semibold text-ink/90">{formatRainChance(todayMaxChance)}</b>
          {peakPoint && peakPoint.rainChance > 0 ? ` · ${peakPoint.hourLabel.slice(0, 2)}ч` : ""}
        </span>
      </div>

      {/* Slim OLED bar chart with dashed vertical guides */}
      <div
        className="relative mt-2.5 flex h-12 items-end justify-between gap-1 pt-1"
        aria-label="Вероятность дождя на ближайшие 12 часов"
      >
        {/* Subtle horizontal baseline & 50% dashed guide */}
        <div
          className="pointer-events-none absolute inset-x-0 top-1/2 border-t border-dashed"
          style={{ borderColor: "var(--aw-grid)" }}
        />
        {next12.map((pt, idx) => {
          const hasRain = pt.rainChance > 0;
          const barPct = hasRain ? Math.max(12, Math.min(100, pt.rainChance)) : 6;
          return (
            <div
              key={`${pt.time}-${idx}`}
              className="relative z-10 flex h-full flex-1 flex-col items-center justify-end gap-1"
              title={`${pt.hourLabel}: ${pt.rainChance}%`}
            >
              <div className="flex h-full w-full items-end justify-center">
                <div
                  className="w-[5px] rounded-full transition-all"
                  style={{
                    height: `${barPct}%`,
                    background:
                      pt.rainChance >= 40
                        ? "var(--color-signal-2)"
                        : hasRain
                          ? "color-mix(in srgb, var(--color-signal-2) 60%, transparent)"
                          : "var(--aw-track)",
                    boxShadow:
                      pt.rainChance >= 50
                        ? "0 0 8px color-mix(in srgb, var(--color-signal-2) 55%, transparent)"
                        : undefined,
                  }}
                />
              </div>
              {idx % 3 === 0 ? (
                <span className="font-mono text-[8.5px] leading-none tabular-nums text-faint">
                  {pt.hourLabel.slice(0, 2)}
                </span>
              ) : (
                <span className="h-[8.5px]" />
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

/**
 * Apple Watch–style vertical rounded capsules for hourly forecast (no heavy borders or ugly scrollbar).
 */
export function HourlyCapsulesStrip({
  hourly,
  unit,
}: {
  hourly: readonly WeatherHourlyPoint[];
  unit: WeatherUnit;
}) {
  return (
    <div className="flex gap-1.5 overflow-x-auto pb-0.5 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
      {hourly.slice(0, 18).map((pt, idx) => {
        const meta = wmoMeta(pt.weatherCode, pt.isDay);
        const isNow = idx === 0;
        return (
          <div
            key={`${pt.time}-${idx}`}
            className="flex w-[54px] shrink-0 flex-col items-center justify-between rounded-[18px] px-1.5 py-2.5 text-center transition-colors"
            style={
              isNow
                ? {
                    background:
                      "linear-gradient(180deg, color-mix(in srgb, var(--color-signal-2) 28%, var(--color-raised)), color-mix(in srgb, var(--color-signal-2) 10%, var(--color-raised)))",
                    boxShadow:
                      "inset 0 0 0 1px color-mix(in srgb, var(--color-signal-2) 45%, transparent)",
                  }
                : {
                    background: "var(--color-raised)",
                    boxShadow: "inset 0 0 0 1px color-mix(in srgb, var(--color-line) 70%, transparent)",
                  }
            }
          >
            <span
              className={`font-mono text-[10px] font-medium tabular-nums ${
                isNow ? "text-ink" : "text-faint"
              }`}
            >
              {isNow ? "Сейчас" : pt.hourLabel.slice(0, 2)}
            </span>

            <WeatherIcon kind={meta.icon} className="my-1.5 h-[18px] w-[18px] text-ink" />

            <span className="font-mono text-[13px] font-semibold leading-none tabular-nums text-ink">
              {formatTemp(pt.temp, unit)}
            </span>

            <span
              className="mt-1 font-mono text-[9.5px] leading-none tabular-nums"
              style={{
                color: pt.rainChance >= 20 ? "var(--color-signal-2)" : "var(--color-faint)",
                opacity: pt.rainChance >= 20 ? 1 : 0.65,
              }}
            >
              {pt.rainChance > 0 ? `${pt.rainChance}%` : "·"}
            </span>
          </div>
        );
      })}
    </div>
  );
}

/**
 * Apple Weather 7-day forecast card with smooth thermal range bars and today's live dot.
 */
export function WeeklyForecastCard({
  daily,
  unit,
  currentTemp,
}: {
  daily: readonly WeatherDailyPoint[];
  unit: WeatherUnit;
  currentTemp: number;
}) {
  const { min: weekMin, max: weekMax } = computeWeekTempRange(daily);
  const span = Math.max(0.001, weekMax - weekMin);
  const nowDotPct = Math.max(
    4,
    Math.min(96, ((currentTemp - weekMin) / span) * 100),
  );

  return (
    <div className="aw-widget rounded-[18px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_36%),var(--color-surface)] p-3">
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="text-[9.5px] font-semibold uppercase tracking-[0.08em] text-faint">
          Прогноз на 7 дней
        </span>
        <span className="font-mono text-[9.5px] uppercase tracking-[0.06em] text-faint">
          Дождь · УФ · Мин / Макс
        </span>
      </div>

      <div className="divide-y divide-line/50">
        {daily.map((day, idx) => {
          const meta = wmoMeta(day.weatherCode, true);
          const uv = uvMeta(day.uvIndexMax);
          const seg = computeTempBarSegment(day.tempMin, day.tempMax, weekMin, weekMax);

          return (
            <div
              key={`${day.date}-${idx}`}
              className="grid grid-cols-[64px_24px_38px_36px_30px_1fr_30px] items-center gap-1.5 py-2 first:pt-0.5 last:pb-0.5"
            >
              <span
                className={`truncate text-[12px] ${
                  idx === 0 ? "font-semibold text-ink" : "font-medium text-ink/85"
                }`}
              >
                {formatDayLabel(day.date, idx)}
              </span>

              <div className="flex items-center justify-center" title={meta.label}>
                <WeatherIcon kind={meta.icon} className="h-[18px] w-[18px] text-ink" />
              </div>

              <span
                className="font-mono text-[10.5px] tabular-nums"
                style={{
                  color: day.rainChanceMax >= 25 ? "var(--color-signal-2)" : "var(--color-faint)",
                  opacity: day.rainChanceMax >= 25 ? 1 : 0.6,
                }}
                title={`Вероятность дождя: ${day.rainChanceMax}%`}
              >
                {day.rainChanceMax > 0 ? `${day.rainChanceMax}%` : "—"}
              </span>

              <span
                className="font-mono text-[10px] tabular-nums"
                style={{
                  color: day.uvIndexMax >= 3 ? uv.colorVar : "var(--color-faint)",
                  opacity: day.uvIndexMax >= 3 ? 1 : 0.6,
                }}
                title={`Макс. УФ: ${day.uvIndexMax.toFixed(1)} (${uv.label})`}
              >
                УФ{day.uvIndexMax.toFixed(0)}
              </span>

              <span className="text-right font-mono text-[11.5px] tabular-nums text-faint">
                {formatTemp(day.tempMin, unit)}
              </span>

              <div
                className="relative h-[5px] rounded-full"
                style={{ background: "var(--aw-track)" }}
              >
                <div
                  className="absolute inset-y-0 rounded-full"
                  style={{
                    left: `${seg.leftPct}%`,
                    width: `${seg.widthPct}%`,
                    background:
                      "linear-gradient(90deg, var(--color-signal-2), var(--color-signal-5))",
                  }}
                />
                {idx === 0 ? (
                  <span
                    className="absolute top-1/2 size-2 -translate-x-1/2 -translate-y-1/2 rounded-full border border-surface bg-white"
                    style={{ left: `${nowDotPct}%` }}
                  />
                ) : null}
              </div>

              <span className="font-mono text-[11.5px] font-semibold tabular-nums text-ink">
                {formatTemp(day.tempMax, unit)}
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
}

/**
 * Apple Watch–style Daylight / Sunrise-Sunset sine wave card (HTML dot, never stretched SVG circle).
 */
export function DaylightArcCard({
  sunrise,
  sunset,
  updatedAt,
}: {
  sunrise: string;
  sunset: string;
  updatedAt: string;
}) {
  const srMin = parseClockMinutes(sunrise) ?? 8 * 60;
  const ssMin = parseClockMinutes(sunset) ?? 16 * 60;
  const nowMin = parseClockMinutes(updatedAt) ?? 12 * 60;
  const dayLenMin = Math.max(0, ssMin - srMin);
  const hours = Math.floor(dayLenMin / 60);
  const mins = dayLenMin % 60;

  // Position along 0..24h sine wave
  const xPct = Math.max(3, Math.min(97, (nowMin / (24 * 60)) * 100));
  const phase = ((nowMin - srMin) / Math.max(1, ssMin - srMin)) * Math.PI;
  const isDay = nowMin >= srMin && nowMin <= ssMin;
  // Horizon is at y = 62% of the box height
  const yPct = isDay
    ? 62 - Math.sin(phase) * 44
    : 62 + Math.min(26, Math.abs(Math.sin(phase)) * 22);

  return (
    <div className="aw-widget flex flex-col justify-between rounded-[18px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
      <div className="flex items-center justify-between gap-1.5">
        <span className="text-[9.5px] font-semibold uppercase tracking-[0.08em] text-faint">
          Световой день
        </span>
        <span className="font-mono text-[10.5px] tabular-nums text-ink">
          {hours}ч {mins}м
        </span>
      </div>

      {/* Sine wave container */}
      <div className="relative my-2 h-[54px] w-full">
        <svg
          viewBox="0 0 200 60"
          preserveAspectRatio="none"
          className="h-full w-full overflow-visible"
          aria-hidden="true"
        >
          {/* Horizon line */}
          <line
            x1="0"
            y1="37"
            x2="200"
            y2="37"
            stroke="var(--aw-grid)"
            strokeWidth="1"
            strokeDasharray="3 3"
            vectorEffect="non-scaling-stroke"
          />
          {/* Daylight wave */}
          <path
            d="M 0 50 Q 25 50 50 37 T 100 12 T 150 37 T 200 50"
            fill="none"
            stroke="var(--color-signal-5)"
            strokeOpacity="0.65"
            strokeWidth="1.75"
            vectorEffect="non-scaling-stroke"
          />
        </svg>
        {/* Crisp HTML sun dot (never distorts) */}
        <span
          className="pointer-events-none absolute size-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full"
          style={{
            left: `${xPct}%`,
            top: `${yPct}%`,
            background: isDay ? "var(--color-signal-5)" : "var(--color-signal-4)",
            boxShadow: isDay
              ? "0 0 10px var(--color-signal-5)"
              : "0 0 8px var(--color-signal-4)",
          }}
        />
      </div>

      <div className="flex items-center justify-between font-mono text-[11px] tabular-nums">
        <span className="text-muted">
          ↑ <b className="font-semibold text-ink">{sunrise || "—"}</b>
        </span>
        <span className="text-muted">
          ↓ <b className="font-semibold text-ink">{sunset || "—"}</b>
        </span>
      </div>
    </div>
  );
}

export function CityPickerPopover({
  currentCity,
  onSelect,
  onDetectGeo,
  onClose,
}: {
  currentCity: string;
  onSelect: (city: WeatherCitySuggestion) => void;
  onDetectGeo: () => void;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<WeatherCitySuggestion[]>([]);
  const [searching, setSearching] = useState(false);

  useEffect(() => {
    const trimmed = query.trim();
    if (trimmed.length < 2) {
      setResults([]);
      setSearching(false);
      return;
    }
    let cancelled = false;
    setSearching(true);
    const timer = window.setTimeout(() => {
      void api
        .weatherSearchCity(trimmed)
        .then((list) => {
          if (!cancelled) setResults(list);
        })
        .catch(() => {
          if (!cancelled) setResults([]);
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 260);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [query]);

  return (
    <div className="aw-widget absolute left-0 top-full z-30 mt-2 w-[300px] rounded-[16px] border border-line bg-surface p-3 shadow-2xl">
      <div className="flex items-center gap-1.5">
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Поиск города..."
          autoFocus
          className="w-full rounded-xl border border-line bg-raised px-2.5 py-1.5 text-[12px] text-ink outline-none placeholder:text-faint focus:border-signal/60"
        />
        <button
          type="button"
          onClick={onDetectGeo}
          className="shrink-0 rounded-xl border border-line bg-raised px-2.5 py-1.5 text-[11px] font-medium text-ink transition-colors hover:bg-panel"
          title="Определить город по IP"
        >
          Авто
        </button>
      </div>

      {searching ? (
        <div className="mt-2.5 px-1 text-[11px] text-faint">Ищем город…</div>
      ) : results.length > 0 ? (
        <div className="mt-2 max-h-44 space-y-1 overflow-y-auto">
          {results.map((item) => (
            <button
              key={`${item.name}-${item.lat}-${item.lon}`}
              type="button"
              onClick={() => {
                onSelect(item);
                onClose();
              }}
              className="flex w-full items-center justify-between rounded-xl px-2.5 py-1.5 text-left text-[12px] text-ink transition-colors hover:bg-raised"
            >
              <span className="truncate font-medium">{item.name}</span>
              <span className="ml-2 shrink-0 text-[10.5px] text-faint">
                {[item.admin1, item.country].filter(Boolean).join(", ")}
              </span>
            </button>
          ))}
        </div>
      ) : (
        <div className="mt-2.5">
          <div className="mb-1.5 text-[9.5px] font-semibold uppercase tracking-[0.08em] text-faint">
            Быстрый выбор
          </div>
          <div className="flex flex-wrap gap-1">
            {SUGGESTED_WEATHER_CITIES.map((city) => {
              const active = city.name.toLowerCase() === currentCity.toLowerCase();
              return (
                <button
                  key={city.name}
                  type="button"
                  onClick={() => {
                    onSelect({
                      name: city.name,
                      admin1: "",
                      country: city.country,
                      lat: city.lat,
                      lon: city.lon,
                      timezone: city.timezone,
                    });
                    onClose();
                  }}
                  className={`rounded-lg border px-2 py-1 text-[11px] transition-colors ${
                    active
                      ? "border-signal/50 bg-raised text-ink"
                      : "border-line/70 bg-raised/60 text-muted hover:text-ink"
                  }`}
                >
                  {city.name}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
