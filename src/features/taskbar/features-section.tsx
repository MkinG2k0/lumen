import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { useMainState } from "@entities/app";
import { clampPrayerPrefs } from "@features/prayer";
import { clampWeatherPrefs } from "@features/weather";
import { api, desktop } from "@shared/api";
import {
  DEFAULT_PRAYER_PREFS,
  DEFAULT_WEATHER_PREFS,
  type DockPrefs,
  type FeatureId,
  type PrayerPrefs,
  type PrayerStatus,
  type StartMenuPrefs,
  type WeatherPrefs,
  type WeatherStatus,
} from "@shared/model/types";
import { FeatureIcon } from "@shared/ui";
import { dockCardClass } from "./controls";

type FeatureRowItem = {
  id: FeatureId;
  label: string;
  place: "Тулбар" | "Пуск";
  hint: string;
  on: boolean;
  featureOn: boolean;
  onToggle: () => void;
};

export function DockFeaturesSection({
  dock,
  startMenu,
  onDockPatch,
  onStartMenuPatch,
}: {
  dock: DockPrefs;
  startMenu: StartMenuPrefs;
  onDockPatch: (patch: Partial<DockPrefs>) => void;
  onStartMenuPatch: (patch: Partial<StartMenuPrefs>) => void;
}) {
  const mainState = useMainState();
  const [prayerPrefs, setPrayerPrefs] = useState<PrayerPrefs>(() => ({ ...DEFAULT_PRAYER_PREFS }));
  const [weatherPrefs, setWeatherPrefs] = useState<WeatherPrefs>(() => ({ ...DEFAULT_WEATHER_PREFS }));
  const [error, setError] = useState("");

  useEffect(() => {
    let stop = false;
    void api
      .prayerPrefs()
      .then((loaded) => {
        if (!stop) setPrayerPrefs(clampPrayerPrefs(loaded));
      })
      .catch(() => undefined);
    void api
      .weatherPrefs()
      .then((loaded) => {
        if (!stop) setWeatherPrefs(clampWeatherPrefs(loaded));
      })
      .catch(() => undefined);

    if (!desktop()) {
      return () => {
        stop = true;
      };
    }

    const sub = listen<PrayerStatus>("prayer-status", (event) => {
      if (stop || !event.payload) return;
      setPrayerPrefs((cur) =>
        cur.showInToolbar === event.payload.showInToolbar
          ? cur
          : { ...cur, showInToolbar: event.payload.showInToolbar },
      );
    });
    const subWeather = listen<WeatherStatus>("weather-status", (event) => {
      if (stop || !event.payload) return;
      setWeatherPrefs((cur) =>
        cur.showInToolbar === event.payload.showInToolbar
          ? cur
          : { ...cur, showInToolbar: event.payload.showInToolbar },
      );
    });

    return () => {
      stop = true;
      void sub.then((drop) => drop());
      void subWeather.then((drop) => drop());
    };
  }, []);

  const togglePrayerToolbar = () => {
    setError("");
    const next = clampPrayerPrefs({
      ...prayerPrefs,
      showInToolbar: !prayerPrefs.showInToolbar,
    });
    setPrayerPrefs(next);
    void api.setPrayerPrefs(next).catch((err: unknown) => {
      setError(err instanceof Error ? err.message : "Не удалось сохранить настройку намаза");
    });
  };

  const toggleWeatherToolbar = () => {
    setError("");
    const next = clampWeatherPrefs({
      ...weatherPrefs,
      showInToolbar: !weatherPrefs.showInToolbar,
    });
    setWeatherPrefs(next);
    void api.setWeatherPrefs(next).catch((err: unknown) => {
      setError(err instanceof Error ? err.message : "Не удалось сохранить настройку погоды");
    });
  };

  const rows: FeatureRowItem[] = [
    {
      id: "sensors",
      label: "Датчики (Нагрузка ПК)",
      place: "Тулбар",
      hint: "CPU, память, диск, сеть и GPU слева от тулбара приложений.",
      on: dock.sensors,
      featureOn: Boolean(mainState.features.sensors),
      onToggle: () => onDockPatch({ sensors: !dock.sensors }),
    },
    {
      id: "prayer",
      label: "Время намаза",
      place: "Тулбар",
      hint: "Следующий намаз рядом с часами и расписание по клику.",
      on: prayerPrefs.showInToolbar,
      featureOn: Boolean(mainState.features.prayer),
      onToggle: togglePrayerToolbar,
    },
    {
      id: "weather",
      label: "Погода",
      place: "Тулбар",
      hint: "Температура в тулбаре с флайаутом и карточка погоды в меню «Пуск».",
      on: weatherPrefs.showInToolbar,
      featureOn: Boolean(mainState.features.weather),
      onToggle: toggleWeatherToolbar,
    },
    {
      id: "ups",
      label: "ИБП",
      place: "Тулбар",
      hint: "Заряд батареи и питание от сети рядом с часами.",
      on: dock.ups,
      featureOn: Boolean(mainState.features.ups),
      onToggle: () => onDockPatch({ ups: !dock.ups }),
    },
    {
      id: "phone",
      label: "Телефон",
      place: "Пуск",
      hint: "Карточка смартфона справа от меню «Пуск» с действиями и медиа.",
      on: startMenu.showPhone,
      featureOn: Boolean(mainState.features.phone),
      onToggle: () => onStartMenuPatch({ showPhone: !startMenu.showPhone }),
    },
    {
      id: "media",
      label: "Медиа",
      place: "Пуск",
      hint: "Мини-плеер слева от меню «Пуск» с перемоткой и громкостью.",
      on: startMenu.showMedia,
      featureOn: Boolean(mainState.features.media),
      onToggle: () => onStartMenuPatch({ showMedia: !startMenu.showMedia }),
    },
  ];

  return (
    <section className={dockCardClass}>
      <p className="px-2.5 pt-1.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
        отображать фичи
      </p>
      {error ? <p className="m-0 px-2.5 pb-1 text-[11px] text-warn-soft">{error}</p> : null}
      <div className="flex flex-col">
        {rows.map((item) => (
          <button
            key={item.id}
            type="button"
            aria-pressed={item.on}
            onClick={item.onToggle}
            className="flex w-full items-center justify-between gap-3 rounded-lg border-0 bg-transparent px-2.5 py-2 text-left transition-colors duration-150 hover:bg-[var(--color-hover)]"
          >
            <span className="flex min-w-0 flex-1 items-start gap-2.5">
              <span className="mt-0.5 inline-flex size-5 shrink-0 items-center justify-center text-muted">
                <FeatureIcon id={item.id} />
              </span>
              <span className="min-w-0 flex-1">
                <span className="flex flex-wrap items-center gap-1.5">
                  <span className="text-[12px] text-ink">{item.label}</span>
                  <span className="rounded-md border border-line bg-panel px-1.5 py-0.5 text-[9.5px] tracking-[0.02em] text-faint">
                    {item.place}
                  </span>
                </span>
                <span className="mt-0.5 block text-[11px] leading-snug text-faint">
                  {item.featureOn
                    ? item.hint
                    : `${item.hint} Расширение сейчас выключено в Настройках.`}
                </span>
              </span>
            </span>
            <span
              className={`inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[10px] tracking-[0.01em] ${
                item.on
                  ? "bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-signal"
                  : "bg-[var(--color-hover)] text-muted"
              }`}
            >
              {item.on ? "вкл" : "выкл"}
            </span>
          </button>
        ))}
      </div>
    </section>
  );
}
