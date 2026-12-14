import { useEffect, useRef, useState } from "react";

import type {
  WeatherCitySuggestion,
  WeatherPrefs,
  WeatherStatus,
  WeatherUnit,
} from "@shared/model/types";
import { WeatherIcon } from "./icons";
import {
  formatPressureMmHg,
  formatTemp,
  formatWindDir,
  wmoMeta,
} from "./model";
import {
  CityPickerPopover,
  DaylightArcCard,
  HourlyCapsulesStrip,
  RainChartCard,
  UvSpectrumCard,
  WeeklyForecastCard,
} from "./widgets";

type Props = {
  status: WeatherStatus;
  prefs: WeatherPrefs;
  loading: boolean;
  onRefresh: () => void;
  onChangePrefs: (next: WeatherPrefs) => void;
  onDetectGeo: () => void;
};

export function WeatherView({
  status,
  prefs,
  loading,
  onRefresh,
  onChangePrefs,
  onDetectGeo,
}: Props) {
  const [cityOpen, setCityOpen] = useState(false);
  const pickerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!cityOpen) return;
    const onDown = (event: MouseEvent) => {
      if (pickerRef.current && !pickerRef.current.contains(event.target as Node)) {
        setCityOpen(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [cityOpen]);

  const unit: WeatherUnit = status.unit === "f" ? "f" : "c";
  const currentMeta = wmoMeta(status.current.weatherCode, status.current.isDay);
  const today = status.daily[0] ?? null;

  const peakUvPoint = status.hourly.slice(0, 16).reduce<{ uv: number; hour: string } | null>(
    (best, pt) => (!best || pt.uvIndex > best.uv ? { uv: pt.uvIndex, hour: pt.hourLabel } : best),
    null,
  );
  const todayMaxUv = today
    ? Math.max(today.uvIndexMax, status.current.uvIndex)
    : status.current.uvIndex;
  const todayMaxRain = today
    ? Math.max(today.rainChanceMax, status.current.rainChance)
    : status.current.rainChance;

  const handleSelectCity = (city: WeatherCitySuggestion) => {
    onChangePrefs({
      ...prefs,
      city: city.name,
      country: city.country,
      lat: city.lat,
      lon: city.lon,
      timezone: city.timezone,
    });
  };

  const handleUnit = (nextUnit: WeatherUnit) => {
    if (prefs.unit === nextUnit) return;
    onChangePrefs({ ...prefs, unit: nextUnit });
  };

  const windMs = (status.current.windSpeedKmh / 3.6).toFixed(1);
  const pressureMm = formatPressureMmHg(status.current.pressureHpa);

  return (
    <div className="flex h-full flex-col gap-2.5 overflow-y-auto px-0.5 pt-0.5 pb-2 text-ink">
      {/* Unified Apple Hero Card: City + Current + Hourly Capsules */}
      <section className="aw-widget rounded-[20px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_38%),var(--color-surface)] p-3.5">
        {/* Compact Top Controls */}
        <div className="flex items-center justify-between gap-2">
          <div ref={pickerRef} className="relative flex min-w-0 items-center gap-2">
            <button
              type="button"
              onClick={() => setCityOpen((open) => !open)}
              className="flex min-w-0 items-center gap-1.5 rounded-full border border-line/80 bg-raised px-2.5 py-1 text-[12.5px] font-semibold text-ink transition-colors hover:bg-panel"
            >
              <span
                className="size-1.5 shrink-0 rounded-full"
                style={{
                  background: "var(--color-signal-2)",
                  boxShadow: "0 0 6px var(--color-signal-2)",
                }}
              />
              <span className="truncate max-w-[160px]">
                {status.place || prefs.city || "Выбрать город"}
              </span>
              <span className="text-[9px] text-faint">▾</span>
            </button>

            {status.updatedAt ? (
              <span className="hidden font-mono text-[10.5px] tabular-nums text-faint sm:inline">
                {status.updatedAt}
              </span>
            ) : null}

            {cityOpen ? (
              <CityPickerPopover
                currentCity={status.place || prefs.city}
                onSelect={handleSelectCity}
                onDetectGeo={() => {
                  onDetectGeo();
                  setCityOpen(false);
                }}
                onClose={() => setCityOpen(false)}
              />
            ) : null}
          </div>

          <div className="flex shrink-0 items-center gap-1.5">
            <div
              className="flex items-center rounded-full bg-panel p-0.5"
              role="group"
              aria-label="Единицы температуры"
            >
              {(["c", "f"] as const).map((u) => (
                <button
                  key={u}
                  type="button"
                  aria-pressed={prefs.unit === u}
                  onClick={() => handleUnit(u)}
                  className={`rounded-full px-2 py-0.5 font-mono text-[10.5px] font-medium transition-colors ${
                    prefs.unit === u ? "bg-raised text-ink" : "text-faint hover:text-ink"
                  }`}
                >
                  °{u.toUpperCase()}
                </button>
              ))}
            </div>

            <button
              type="button"
              onClick={onRefresh}
              disabled={loading}
              title="Обновить прогноз"
              aria-label="Обновить прогноз"
              className="flex size-7 items-center justify-center rounded-full border border-line/80 bg-raised text-muted transition-colors hover:text-ink disabled:opacity-50"
            >
              <svg
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.9"
                strokeLinecap="round"
                strokeLinejoin="round"
                className={`size-3.5 ${loading ? "animate-spin" : ""}`}
                aria-hidden="true"
              >
                <path d="M21 12a9 9 0 1 1-2.64-6.36" />
                <path d="M21 3v6h-6" />
              </svg>
            </button>
          </div>
        </div>

        {/* Hero Temp + Condition + High/Low */}
        <div className="mt-3 flex items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <WeatherIcon kind={currentMeta.icon} className="h-12 w-12 shrink-0 text-ink" />
            <div className="font-mono text-[50px] font-medium leading-none tracking-[-0.04em] tabular-nums text-ink">
              {formatTemp(status.current.temp, unit)}
            </div>
          </div>

          <div className="min-w-0 text-right">
            <div className="truncate text-[13.5px] font-medium text-ink">
              {currentMeta.label}
            </div>
            <div className="mt-0.5 font-mono text-[11.5px] tabular-nums text-muted">
              Ощущается <b className="font-semibold text-ink">{formatTemp(status.current.feelsLike, unit)}</b>
            </div>
            {today ? (
              <div className="mt-0.5 font-mono text-[11px] tabular-nums text-faint">
                ↓ {formatTemp(today.tempMin, unit)} · ↑ {formatTemp(today.tempMax, unit)}
              </div>
            ) : null}
          </div>
        </div>

        {/* Hourly Capsules right inside Hero */}
        {status.hourly.length > 0 ? (
          <div className="mt-3.5 border-t border-line/50 pt-3">
            <HourlyCapsulesStrip hourly={status.hourly} unit={unit} />
          </div>
        ) : null}
      </section>

      {status.error ? (
        <div className="rounded-2xl border border-warn/35 bg-warn/10 px-3 py-2 text-[11.5px] text-warn">
          {status.error}
        </div>
      ) : null}

      {/* 2-Column Apple Bento: UV Index + Rain Probability side-by-side */}
      <div className="grid grid-cols-2 gap-2.5">
        <UvSpectrumCard
          currentUv={status.current.uvIndex}
          todayMaxUv={todayMaxUv}
          peakHour={peakUvPoint && peakUvPoint.uv > 0 ? peakUvPoint.hour : null}
        />

        <RainChartCard
          currentChance={status.current.rainChance}
          todayMaxChance={todayMaxRain}
          precipitationMm={today?.precipitationMm ?? status.current.precipitationMm}
          hourly={status.hourly}
        />
      </div>

      {/* 7-Day Forecast */}
      {status.daily.length > 0 ? (
        <WeeklyForecastCard
          daily={status.daily}
          unit={unit}
          currentTemp={status.current.temp}
        />
      ) : null}

      {/* Bottom 2-Column Apple Bento: Daylight Arc + 2x2 Telemetry */}
      <div className="grid grid-cols-2 gap-2.5">
        <DaylightArcCard
          sunrise={today?.sunrise ?? ""}
          sunset={today?.sunset ?? ""}
          updatedAt={status.updatedAt}
        />

        <div className="aw-widget grid grid-cols-2 grid-rows-2 overflow-hidden rounded-[18px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)]">
          <div className="border-r border-b border-line/50 px-2.5 py-2">
            <div className="text-[9px] font-semibold uppercase tracking-[0.07em] text-faint">
              Ветер
            </div>
            <div className="mt-0.5 font-mono text-[13.5px] font-semibold tabular-nums text-ink">
              {windMs} <span className="text-[9.5px] font-normal text-faint">м/с</span>
            </div>
            <div className="text-[9.5px] text-faint">{formatWindDir(status.current.windDirDeg)}</div>
          </div>

          <div className="border-b border-line/50 px-2.5 py-2">
            <div className="text-[9px] font-semibold uppercase tracking-[0.07em] text-faint">
              Влажность
            </div>
            <div className="mt-0.5 font-mono text-[13.5px] font-semibold tabular-nums text-ink">
              {status.current.humidity}%
            </div>
            <div className="text-[9.5px] text-faint">
              {status.current.humidity >= 75
                ? "Влажно"
                : status.current.humidity <= 35
                  ? "Сухо"
                  : "Норма"}
            </div>
          </div>

          <div className="border-r border-line/50 px-2.5 py-2">
            <div className="text-[9px] font-semibold uppercase tracking-[0.07em] text-faint">
              Давление
            </div>
            <div className="mt-0.5 font-mono text-[13.5px] font-semibold tabular-nums text-ink">
              {pressureMm}
            </div>
            <div className="text-[9.5px] text-faint">мм рт. ст.</div>
          </div>

          <div className="px-2.5 py-2">
            <div className="text-[9px] font-semibold uppercase tracking-[0.07em] text-faint">
              Осадки
            </div>
            <div className="mt-0.5 font-mono text-[13.5px] font-semibold tabular-nums text-ink">
              {(today?.precipitationMm ?? status.current.precipitationMm).toFixed(1)}
            </div>
            <div className="text-[9.5px] text-faint">мм / день</div>
          </div>
        </div>
      </div>
    </div>
  );
}
