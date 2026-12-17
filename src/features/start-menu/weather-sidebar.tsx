import { useEffect, useState, type CSSProperties } from "react";
import { listen } from "@tauri-apps/api/event";

import {
  formatDayLabel,
  formatRainChance,
  formatTemp,
  uvMeta,
  WeatherIcon,
  wmoMeta,
} from "@features/weather";
import { api, desktop } from "@shared/api";
import { sampleWeatherStatus } from "@shared/api/mocks";
import type { DockPrefs, StartMenuPrefs, WeatherStatus } from "@shared/model/types";
import { deriveStartMenuThemeVars } from "./themes";

type Props = {
  prefs: StartMenuPrefs;
  dockPrefs: DockPrefs;
  open: boolean;
  width?: number;
  height?: number;
  showUv?: boolean;
  showHourly?: boolean;
  showWeekly?: boolean;
  weather?: WeatherStatus | null;
};

export function StartMenuWeatherSidebar({
  prefs,
  dockPrefs,
  open,
  width,
  height,
  showUv = true,
  showHourly = true,
  showWeekly = true,
  weather: externalWeather = null,
}: Props) {
  const [liveWeather, setLiveWeather] = useState<WeatherStatus | null>(
    () => externalWeather ?? (desktop() ? null : sampleWeatherStatus),
  );

  useEffect(() => {
    if (externalWeather) {
      setLiveWeather(externalWeather);
      return;
    }
    if (!open) return;
    let stop = false;
    void api
      .weatherStatus()
      .then((next) => {
        if (!stop) setLiveWeather(next);
      })
      .catch(() => undefined);

    const sub = desktop()
      ? listen<WeatherStatus>("weather-status", (event) => {
          if (!stop) setLiveWeather(event.payload);
        })
      : null;

    return () => {
      stop = true;
      if (sub) void sub.then((drop) => drop());
    };
  }, [open, externalWeather]);

  const status = externalWeather ?? liveWeather;
  const themeVars = deriveStartMenuThemeVars(prefs, dockPrefs);
  const rootStyle = {
    ...themeVars,
    ...({
      "--sm-h": `${height ?? prefs.height}px`,
    } as Record<string, string>),
    ...(width ? { width: `${width}px`, minWidth: `${width}px` } : { width: "100%" }),
    ...(height ? { height: `${height}px` } : { height: "100%" }),
  } as CSSProperties;

  if (!status) {
    return (
      <aside
        className={`sm-phone-shell${prefs.blur ? " is-blur" : ""}`}
        style={rootStyle}
        aria-label="Погода"
      >
        <div className="sm-phone-body justify-between">
          <div className="flex items-center justify-between gap-2 text-[12px]">
            <span className="font-semibold">Погода</span>
            <span className="opacity-55">Загрузка…</span>
          </div>
        </div>
      </aside>
    );
  }

  const unit = status.unit === "f" ? "f" : "c";
  const currentMeta = wmoMeta(status.current.weatherCode, status.current.isDay);
  const uv = uvMeta(status.current.uvIndex);
  const today = status.daily[0] ?? null;
  const compact = (height ?? 260) < 220;
  const nextHours = status.hourly.slice(0, 5);
  const nextDays = status.daily.slice(0, compact ? 3 : 5);

  return (
    <aside
      className={`sm-phone-shell${prefs.blur ? " is-blur" : ""}`}
      style={rootStyle}
      aria-label="Погода"
    >
      <div className="sm-phone-body justify-between">
      {/* Header */}
      <button
        type="button"
        onClick={() => {
          if (desktop()) void api.show("weather");
        }}
        className="flex w-full items-start justify-between gap-2 text-left transition-opacity hover:opacity-90"
      >
        <div className="min-w-0">
          <div className="truncate text-[13px] font-semibold">
            {status.place || "Погода"}
          </div>
          <div className="mt-0.5 truncate text-[11px] opacity-70">
            {currentMeta.label}
          </div>
          {today ? (
            <div className="mt-1 font-mono text-[10.5px] tabular-nums opacity-65">
              {formatTemp(today.tempMin, unit)} / {formatTemp(today.tempMax, unit)} · ощущ.{" "}
              {formatTemp(status.current.feelsLike, unit)}
            </div>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <WeatherIcon kind={currentMeta.icon} className="h-8 w-8" />
          <span className="font-mono text-[28px] font-semibold leading-none tabular-nums">
            {formatTemp(status.current.temp, unit)}
          </span>
        </div>
      </button>

      {/* UV & Rain badges */}
      <div className="mt-2.5 grid grid-cols-2 gap-1.5">
        {showUv ? (
          <div className="rounded-xl border border-white/10 bg-white/5 px-2.5 py-1.5">
            <div className="text-[9px] uppercase tracking-[0.08em] opacity-60">УФ-индекс</div>
            <div className="mt-0.5 flex items-baseline gap-1">
              <span className="font-mono text-[13px] font-semibold tabular-nums">
                {uv.value.toFixed(1)}
              </span>
              <span className="truncate text-[10px]" style={{ color: uv.colorVar }}>
                {uv.label}
              </span>
            </div>
          </div>
        ) : null}
        <div
          className={`rounded-xl border border-white/10 bg-white/5 px-2.5 py-1.5 ${
            showUv ? "" : "col-span-2"
          }`}
        >
          <div className="text-[9px] uppercase tracking-[0.08em] opacity-60">Дождь</div>
          <div className="mt-0.5 flex items-baseline gap-1.5">
            <span
              className="font-mono text-[13px] font-semibold tabular-nums"
              style={{
                color: status.current.rainChance >= 35 ? "var(--color-signal-2, #64d2ff)" : undefined,
              }}
            >
              {formatRainChance(status.current.rainChance)}
            </span>
            {today ? (
              <span className="text-[10px] opacity-65">
                макс {formatRainChance(today.rainChanceMax)}
              </span>
            ) : null}
          </div>
        </div>
      </div>

      {/* Hourly strip */}
      {showHourly && nextHours.length > 0 ? (
        <div className="mt-2.5 grid grid-cols-5 gap-1 rounded-xl border border-white/10 bg-white/5 p-1.5 text-center">
          {nextHours.map((pt, idx) => {
            const m = wmoMeta(pt.weatherCode, pt.isDay);
            return (
              <div key={`${pt.time}-${idx}`} className="flex flex-col items-center gap-0.5">
                <span className="font-mono text-[9.5px] tabular-nums opacity-65">
                  {idx === 0 ? "сейч" : pt.hourLabel.slice(0, 2)}
                </span>
                <WeatherIcon kind={m.icon} className="h-3.5 w-3.5" />
                <span className="font-mono text-[11px] font-semibold tabular-nums">
                  {formatTemp(pt.temp, unit)}
                </span>
                <span
                  className="font-mono text-[9px] tabular-nums"
                  style={{
                    color: pt.rainChance >= 30 ? "var(--color-signal-2, #64d2ff)" : undefined,
                    opacity: pt.rainChance >= 30 ? 1 : 0.55,
                  }}
                >
                  {formatRainChance(pt.rainChance)}
                </span>
              </div>
            );
          })}
        </div>
      ) : null}

      {/* Compact weekly forecast */}
      {showWeekly && nextDays.length > 0 ? (
        <div className="mt-2.5 flex-1 space-y-1 overflow-y-auto pr-0.5">
          {nextDays.map((day, idx) => {
            const m = wmoMeta(day.weatherCode, true);
            return (
              <div
                key={`${day.date}-${idx}`}
                className="grid grid-cols-[58px_20px_38px_1fr] items-center gap-1.5 rounded-lg px-1.5 py-0.5 text-[11px] hover:bg-white/5"
              >
                <span className="truncate font-medium opacity-90">
                  {formatDayLabel(day.date, idx)}
                </span>
                <WeatherIcon kind={m.icon} className="h-3.5 w-3.5" />
                <span
                  className="font-mono text-[10px] tabular-nums"
                  style={{
                    color: day.rainChanceMax >= 35 ? "var(--color-signal-2, #64d2ff)" : undefined,
                    opacity: day.rainChanceMax >= 35 ? 1 : 0.55,
                  }}
                >
                  {formatRainChance(day.rainChanceMax)}
                </span>
                <span className="text-right font-mono text-[11px] tabular-nums">
                  <span className="opacity-65">{formatTemp(day.tempMin, unit)}</span>
                  <span className="mx-1 opacity-40">/</span>
                  <span className="font-semibold">{formatTemp(day.tempMax, unit)}</span>
                </span>
              </div>
            );
          })}
        </div>
      ) : null}
      </div>
    </aside>
  );
}
