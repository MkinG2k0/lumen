import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import {
  formatRainChance,
  formatTemp,
  uvMeta,
  WeatherIcon,
  wmoMeta,
} from "@features/weather";
import { api, desktop } from "@shared/api";
import { sampleWeatherStatus } from "@shared/api/mocks";
import type { WeatherStatus } from "@shared/model/types";
import { getCachedWeather, setCachedWeather } from "./cache";
import { FlyoutCard } from "./shell";

export const WEATHER_FLYOUT_WIDTH = 304;
export const WEATHER_FLYOUT_HEIGHT = 316;

export function WeatherFlyout({ seq }: { seq: number }) {
  const [status, setStatus] = useState<WeatherStatus | null>(() =>
    desktop() ? getCachedWeather() : sampleWeatherStatus,
  );

  useEffect(() => {
    let stop = false;
    void api.dockFlyoutResize(WEATHER_FLYOUT_WIDTH, WEATHER_FLYOUT_HEIGHT);
    void api
      .weatherStatus()
      .then((next) => {
        if (!stop) {
          setCachedWeather(next);
          setStatus(next);
        }
      })
      .catch(() => undefined);

    const sub = desktop()
      ? listen<WeatherStatus>("weather-status", (event) => {
          if (!stop) {
            setCachedWeather(event.payload);
            setStatus(event.payload);
          }
        })
      : null;

    return () => {
      stop = true;
      if (sub) void sub.then((drop) => drop());
    };
  }, [seq]);

  if (!status) {
    return (
      <FlyoutCard style={{ width: WEATHER_FLYOUT_WIDTH }}>
        <div className="flyout-head">
          <span className="flyout-title">Погода</span>
          <span className="flyout-ups-mode">Загрузка…</span>
        </div>
      </FlyoutCard>
    );
  }

  const unit = status.unit === "f" ? "f" : "c";
  const currentMeta = wmoMeta(status.current.weatherCode, status.current.isDay);
  const uv = uvMeta(status.current.uvIndex);
  const today = status.daily[0] ?? null;
  const nextHours = status.hourly.slice(0, 6);

  return (
    <FlyoutCard style={{ width: WEATHER_FLYOUT_WIDTH }}>
      <div className="flyout-head">
        <span className="flyout-title">{status.place || "Погода"}</span>
        <span className="flyout-ups-mode">{currentMeta.label}</span>
      </div>

      <div className="mt-2 flex items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <WeatherIcon kind={currentMeta.icon} className="h-9 w-9 shrink-0" />
          <div className="font-mono text-[32px] font-semibold leading-none tabular-nums">
            {formatTemp(status.current.temp, unit)}
          </div>
        </div>
        <div className="text-right text-[11px] opacity-80">
          <div>
            Ощущается{" "}
            <span className="font-mono tabular-nums">
              {formatTemp(status.current.feelsLike, unit)}
            </span>
          </div>
          {today ? (
            <div className="mt-0.5 font-mono tabular-nums opacity-75">
              {formatTemp(today.tempMin, unit)} / {formatTemp(today.tempMax, unit)}
            </div>
          ) : null}
        </div>
      </div>

      <div className="mt-3 grid grid-cols-2 gap-2">
        <div className="rounded-xl border border-white/10 bg-white/5 px-2.5 py-2">
          <div className="text-[9.5px] uppercase tracking-[0.08em] opacity-60">УФ-индекс</div>
          <div className="mt-0.5 flex items-baseline gap-1.5">
            <span className="font-mono text-[15px] font-semibold tabular-nums">
              {uv.value.toFixed(1)}
            </span>
            <span className="truncate text-[10.5px]" style={{ color: uv.colorVar }}>
              {uv.label}
            </span>
          </div>
        </div>
        <div className="rounded-xl border border-white/10 bg-white/5 px-2.5 py-2">
          <div className="text-[9.5px] uppercase tracking-[0.08em] opacity-60">Дождь</div>
          <div className="mt-0.5 flex items-baseline gap-1.5">
            <span
              className="font-mono text-[15px] font-semibold tabular-nums"
              style={{
                color: status.current.rainChance >= 35 ? "var(--color-signal-2, #64d2ff)" : undefined,
              }}
            >
              {formatRainChance(status.current.rainChance)}
            </span>
            {today ? (
              <span className="text-[10.5px] opacity-65">
                пик {formatRainChance(today.rainChanceMax)}
              </span>
            ) : null}
          </div>
        </div>
      </div>

      {nextHours.length > 0 ? (
        <div className="mt-3 grid grid-cols-6 gap-1 rounded-xl border border-white/10 bg-white/5 p-2 text-center">
          {nextHours.map((pt, idx) => {
            const m = wmoMeta(pt.weatherCode, pt.isDay);
            return (
              <div key={`${pt.time}-${idx}`} className="flex flex-col items-center gap-0.5">
                <span className="font-mono text-[9.5px] tabular-nums opacity-65">
                  {idx === 0 ? "сейч" : pt.hourLabel.slice(0, 2)}
                </span>
                <WeatherIcon kind={m.icon} className="h-4 w-4" />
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

      {desktop() ? (
        <button
          type="button"
          className="mt-3 w-full rounded-lg border border-white/10 bg-white/5 py-1.5 text-[11.5px] font-medium text-inherit transition-colors hover:bg-white/10"
          onClick={() => {
            void api.show("weather");
          }}
        >
          Открыть прогноз на неделю
        </button>
      ) : null}
    </FlyoutCard>
  );
}
