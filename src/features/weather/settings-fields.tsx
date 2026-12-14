import { useEffect, useState } from "react";

import { api } from "@shared/api";
import { DEFAULT_WEATHER_PREFS, type WeatherPrefs } from "@shared/model/types";
import { clampWeatherPrefs } from "./model";

export function WeatherSettingsFields() {
  const [prefs, setPrefs] = useState<WeatherPrefs>({ ...DEFAULT_WEATHER_PREFS });
  const [cityDraft, setCityDraft] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let stop = false;
    void api
      .weatherPrefs()
      .then((loaded) => {
        if (stop) return;
        const clean = clampWeatherPrefs(loaded);
        setPrefs(clean);
        setCityDraft(clean.city);
      })
      .catch(() => undefined);
    return () => {
      stop = true;
    };
  }, []);

  const save = (next: WeatherPrefs) => {
    const clean = clampWeatherPrefs(next);
    setPrefs(clean);
    void api.setWeatherPrefs(clean).catch(() => undefined);
  };

  const applyCity = () => {
    const trimmed = cityDraft.trim();
    if (!trimmed) return;
    save({ ...prefs, city: trimmed, lat: null, lon: null });
  };

  const detectGeo = () => {
    setBusy(true);
    void api
      .weatherDetectGeo()
      .then((geo) => {
        setCityDraft(geo.name);
        save({
          ...prefs,
          city: geo.name,
          country: geo.country,
          lat: geo.lat,
          lon: geo.lon,
          timezone: geo.timezone,
        });
      })
      .catch(() => undefined)
      .finally(() => setBusy(false));
  };

  return (
    <div className="space-y-3">
      <div className="space-y-1.5">
        <div className="text-[12px] font-medium text-ink">Город</div>
        <div className="flex items-center gap-1.5">
          <input
            type="text"
            value={cityDraft}
            onChange={(e) => setCityDraft(e.target.value)}
            onBlur={applyCity}
            onKeyDown={(e) => {
              if (e.key === "Enter") applyCity();
            }}
            placeholder="Например: Москва"
            className="w-full rounded-xl border border-line bg-raised px-2.5 py-1.5 text-[12.5px] text-ink outline-none placeholder:text-faint focus:border-signal/60"
          />
          <button
            type="button"
            disabled={busy}
            onClick={detectGeo}
            className="shrink-0 rounded-xl border border-line bg-surface px-2.5 py-1.5 text-[12px] font-medium text-ink transition-colors hover:bg-raised disabled:opacity-50"
          >
            {busy ? "…" : "Авто"}
          </button>
        </div>
      </div>

      <div className="flex items-center justify-between gap-2">
        <span className="text-[12.5px] text-ink">Единицы температуры</span>
        <div className="flex items-center rounded-xl bg-panel p-0.5">
          {(["c", "f"] as const).map((u) => (
            <button
              key={u}
              type="button"
              aria-pressed={prefs.unit === u}
              onClick={() => save({ ...prefs, unit: u })}
              className={`rounded-[10px] px-2.5 py-1 font-mono text-[11px] font-medium ${
                prefs.unit === u ? "bg-raised text-ink" : "text-faint hover:text-ink"
              }`}
            >
              °{u.toUpperCase()}
            </button>
          ))}
        </div>
      </div>

      <label className="flex cursor-pointer items-center justify-between gap-2 text-[12.5px] text-ink">
        <span>Показывать в тулбаре</span>
        <input
          type="checkbox"
          checked={prefs.showInToolbar}
          onChange={(e) => save({ ...prefs, showInToolbar: e.target.checked })}
          className="h-4 w-4 accent-signal"
        />
      </label>
    </div>
  );
}
