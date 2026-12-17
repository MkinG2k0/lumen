import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { sampleWeatherStatus } from "@shared/api/mocks";
import { DEFAULT_WEATHER_PREFS, type WeatherPrefs, type WeatherStatus } from "@shared/model/types";
import { clampWeatherPrefs } from "./model";
import { WeatherView } from "./view";

export function WeatherScreen() {
  const [status, setStatus] = useState<WeatherStatus | null>(() =>
    desktop() ? null : sampleWeatherStatus,
  );
  const [prefs, setPrefs] = useState<WeatherPrefs>({ ...DEFAULT_WEATHER_PREFS });
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    let stop = false;
    setLoading(true);
    void Promise.all([api.weatherStatus(), api.weatherPrefs()])
      .then(([nextStatus, nextPrefs]) => {
        if (stop) return;
        setStatus(nextStatus);
        setPrefs(clampWeatherPrefs(nextPrefs));
      })
      .catch(() => undefined)
      .finally(() => {
        if (!stop) setLoading(false);
      });

    const unlistenStatus = desktop()
      ? listen<WeatherStatus>("weather-status", (event) => {
          if (!stop) {
            setStatus(event.payload);
            setLoading(false);
          }
        })
      : null;
    const unlistenPrefs = desktop()
      ? listen<WeatherPrefs>("weather-prefs", (event) => {
          if (!stop) setPrefs(clampWeatherPrefs(event.payload));
        })
      : null;

    return () => {
      stop = true;
      if (unlistenStatus) void unlistenStatus.then((drop) => drop());
      if (unlistenPrefs) void unlistenPrefs.then((drop) => drop());
    };
  }, []);

  const handleRefresh = () => {
    setLoading(true);
    void api
      .weatherRefresh()
      .then((next) => setStatus(next))
      .catch(() => undefined)
      .finally(() => setLoading(false));
  };

  const handleChangePrefs = (next: WeatherPrefs) => {
    const clean = clampWeatherPrefs(next);
    setPrefs(clean);
    setLoading(true);
    void api
      .setWeatherPrefs(clean)
      .then((saved) => {
        setPrefs(clampWeatherPrefs(saved));
        if (!desktop()) {
          setStatus((cur) =>
            cur
              ? {
                  ...cur,
                  place: clean.city || cur.place,
                  unit: clean.unit,
                  showInToolbar: clean.showInToolbar,
                }
              : cur,
          );
        }
      })
      .catch(() => undefined)
      .finally(() => {
        if (!desktop()) setLoading(false);
      });
  };

  const handleDetectGeo = () => {
    setLoading(true);
    void api
      .weatherDetectGeo()
      .then((geo) => {
        handleChangePrefs({
          ...prefs,
          city: geo.name,
          country: geo.country,
          lat: geo.lat,
          lon: geo.lon,
          timezone: geo.timezone,
        });
      })
      .catch(() => setLoading(false));
  };

  if (!status) {
    return (
      <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">
        Загружаю погоду…
      </p>
    );
  }

  return (
    <WeatherView
      status={status}
      prefs={prefs}
      loading={loading}
      onRefresh={handleRefresh}
      onChangePrefs={handleChangePrefs}
      onDetectGeo={handleDetectGeo}
    />
  );
}
