import { useEffect, useState } from "react";

import { PRAYER_METHODS, PRAYER_SCHOOLS } from "@entities/panel";
import { api, desktop } from "@shared/api";
import { DEFAULT_PRAYER_PREFS, type PrayerName, type PrayerPrefs } from "@shared/model/types";
import { notify } from "@shared/notifications";
import {
  clampOffset,
  clampPrayerPrefs,
  PRAYER_LABELS,
  PRAYER_ORDER,
  REMIND_BEFORE_OPTIONS,
  SUGGESTED_PRAYER_CITIES,
} from "./model";

const inputClass =
  "lumen-input w-full rounded-xl border border-line bg-surface px-3 py-2 text-[12.5px] text-ink outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_24%,var(--color-line))]";

const sectionClass =
  "flex flex-col gap-2 rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_48%),var(--color-surface)] p-3";

const pillBtnBase =
  "rounded-lg border px-2.5 py-1.5 text-[11.5px] font-medium transition-colors";

function ToggleRow({
  label,
  hint,
  on,
  onToggle,
}: {
  label: string;
  hint: string;
  on: boolean;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onToggle}
      aria-pressed={on}
      className="flex w-full items-center justify-between gap-3 rounded-xl border border-transparent px-2.5 py-2 text-left transition-colors hover:bg-[var(--color-hover)]"
    >
      <span className="min-w-0 flex-1">
        <span className="block text-[12.5px] font-medium text-ink">{label}</span>
        <span className="mt-0.5 block text-[11px] leading-snug text-faint">{hint}</span>
      </span>
      <span
        className={`relative inline-flex h-[18px] w-[32px] shrink-0 items-center rounded-full transition-colors ${
          on ? "bg-signal" : "bg-[rgba(255,255,255,0.14)]"
        }`}
        aria-hidden="true"
      >
        <span
          className={`inline-block size-[14px] rounded-full bg-white shadow transition-transform ${
            on ? "translate-x-[16px]" : "translate-x-[2px]"
          }`}
        />
      </span>
    </button>
  );
}

export function PrayerSettingsFields({
  prefs: controlledPrefs,
  resolvedTimezone,
  onChange,
}: {
  prefs?: PrayerPrefs;
  resolvedTimezone?: string;
  onChange?: (next: PrayerPrefs) => void;
}) {
  const [internalPrefs, setInternalPrefs] = useState<PrayerPrefs>(
    () => controlledPrefs ?? { ...DEFAULT_PRAYER_PREFS },
  );
  const [cityDraft, setCityDraft] = useState(internalPrefs.city);
  const [customCityMode, setCustomCityMode] = useState(
    () =>
      Boolean(internalPrefs.city) &&
      !SUGGESTED_PRAYER_CITIES.includes(
        internalPrefs.city as (typeof SUGGESTED_PRAYER_CITIES)[number],
      ),
  );
  const [latDraft, setLatDraft] = useState(internalPrefs.lat != null ? String(internalPrefs.lat) : "");
  const [lonDraft, setLonDraft] = useState(internalPrefs.lon != null ? String(internalPrefs.lon) : "");
  const [detecting, setDetecting] = useState(false);
  const [statusTimezone, setStatusTimezone] = useState("");
  const [error, setError] = useState("");
  const [showOffsets, setShowOffsets] = useState(false);

  const prefs = controlledPrefs ?? internalPrefs;
  const shownTimezone = resolvedTimezone || statusTimezone || prefs.timezone;

  useEffect(() => {
    if (controlledPrefs) {
      setCityDraft(controlledPrefs.city);
      setLatDraft(controlledPrefs.lat != null ? String(controlledPrefs.lat) : "");
      setLonDraft(controlledPrefs.lon != null ? String(controlledPrefs.lon) : "");
      if (
        controlledPrefs.city &&
        !SUGGESTED_PRAYER_CITIES.includes(
          controlledPrefs.city as (typeof SUGGESTED_PRAYER_CITIES)[number],
        )
      ) {
        setCustomCityMode(true);
      }
      return;
    }
    let stop = false;
    void Promise.all([api.prayerPrefs(), api.prayerStatus()])
      .then(([loaded, status]) => {
        if (stop) return;
        const clean = clampPrayerPrefs(loaded);
        setInternalPrefs(clean);
        setCityDraft(clean.city);
        setLatDraft(clean.lat != null ? String(clean.lat) : "");
        setLonDraft(clean.lon != null ? String(clean.lon) : "");
        setStatusTimezone(status.timezone || "");
        setCustomCityMode(
          Boolean(clean.city) &&
            !SUGGESTED_PRAYER_CITIES.includes(
              clean.city as (typeof SUGGESTED_PRAYER_CITIES)[number],
            ),
        );
      })
      .catch(() => undefined);
    return () => {
      stop = true;
    };
  }, [controlledPrefs]);

  const commit = (nextRaw: PrayerPrefs) => {
    const next = clampPrayerPrefs(nextRaw);
    setError("");
    if (onChange) {
      onChange(next);
      return;
    }
    setInternalPrefs(next);
    void api
      .setPrayerPrefs(next)
      .then((nextStatus) => {
        setStatusTimezone(nextStatus.timezone || "");
      })
      .catch((err: unknown) => {
        setError(err instanceof Error ? err.message : "Не удалось сохранить настройки");
      });
  };

  const applyCity = (city: string) => {
    const trimmed = city.trim();
    if (!trimmed) return;
    setCityDraft(trimmed);
    setStatusTimezone("");
    commit({ ...prefs, geoMode: "city", city: trimmed, timezone: "" });
  };

  const applyGeo = () => {
    if (prefs.geoMode === "coords") {
      const lat = Number(latDraft.replace(",", "."));
      const lon = Number(lonDraft.replace(",", "."));
      if (!Number.isFinite(lat) || !Number.isFinite(lon)) {
        setError("Введите корректные широту и долготу");
        return;
      }
      setStatusTimezone("");
      commit({ ...prefs, city: cityDraft.trim(), lat, lon, timezone: "" });
    } else {
      applyCity(cityDraft);
    }
  };

  const handleDetectGeo = () => {
    setDetecting(true);
    setError("");
    void api
      .prayerDetectGeo()
      .then((geo) => {
        const nextCity = geo.city || prefs.city;
        setCityDraft(nextCity);
        setLatDraft(geo.lat.toFixed(4));
        setLonDraft(geo.lon.toFixed(4));
        setStatusTimezone(geo.timezone || "");
        setCustomCityMode(
          Boolean(nextCity) &&
            !SUGGESTED_PRAYER_CITIES.includes(
              nextCity as (typeof SUGGESTED_PRAYER_CITIES)[number],
            ),
        );
        commit({
          ...prefs,
          geoMode: "city",
          city: nextCity,
          lat: Number(geo.lat.toFixed(4)),
          lon: Number(geo.lon.toFixed(4)),
          timezone: geo.timezone || prefs.timezone,
        });
      })
      .catch((err: unknown) => {
        setError(err instanceof Error ? err.message : "Не удалось определить геопозицию");
      })
      .finally(() => {
        setDetecting(false);
      });
  };

  const handleTestNotify = () => {
    if (desktop()) {
      void api.prayerTestNotify().catch((err: unknown) => {
        setError(err instanceof Error ? err.message : "Не удалось отправить уведомление");
      });
      return;
    }
    notify.info("Скоро Аср (14:37)", "Тестовое приоритетное уведомление о намазе", {
      source: "Намаз",
      priority: prefs.priorityNotify,
    });
  };

  const togglePrayer = (name: PrayerName) => {
    commit({
      ...prefs,
      enabledPrayers: {
        ...prefs.enabledPrayers,
        [name]: !prefs.enabledPrayers[name],
      },
    });
  };

  const changeOffset = (name: PrayerName, delta: number) => {
    commit({
      ...prefs,
      offsets: {
        ...prefs.offsets,
        [name]: clampOffset(prefs.offsets[name] + delta),
      },
    });
  };

  return (
    <div className="flex flex-col gap-3">
      {error ? <p className="m-0 px-1 text-[11.5px] text-warn-soft">{error}</p> : null}

      {/* Тулбар */}
      <div className={sectionClass}>
        <div className="px-1 text-[11px] font-medium tracking-[0.04em] text-faint uppercase">
          Тулбар
        </div>
        <ToggleRow
          label="Выводить следующий намаз в тулбар"
          hint="Компактный индикатор рядом с часами. Клик открывает расписание на день."
          on={prefs.showInToolbar}
          onToggle={() => commit({ ...prefs, showInToolbar: !prefs.showInToolbar })}
        />
        {prefs.showInToolbar ? (
          <ToggleRow
            label="Показывать обратный отсчёт"
            hint="Например: Аср 14:37 · 1ч 12м вместо просто Аср 14:37."
            on={prefs.toolbarShowCountdown}
            onToggle={() =>
              commit({ ...prefs, toolbarShowCountdown: !prefs.toolbarShowCountdown })
            }
          />
        ) : null}
      </div>

      {/* Геопозиция и метод расчёта */}
      <div className={sectionClass}>
        <div className="flex items-center justify-between gap-2 px-1">
          <span className="text-[11px] font-medium tracking-[0.04em] text-faint uppercase">
            Геопозиция
          </span>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => commit({ ...prefs, geoMode: "city" })}
              className={`${pillBtnBase} ${
                prefs.geoMode === "city"
                  ? "border-signal/50 bg-signal/15 text-ink"
                  : "border-line bg-transparent text-muted hover:text-ink"
              }`}
            >
              Город
            </button>
            <button
              type="button"
              onClick={() => commit({ ...prefs, geoMode: "coords" })}
              className={`${pillBtnBase} ${
                prefs.geoMode === "coords"
                  ? "border-signal/50 bg-signal/15 text-ink"
                  : "border-line bg-transparent text-muted hover:text-ink"
              }`}
            >
              Координаты
            </button>
          </div>
        </div>

        {prefs.geoMode === "city" ? (
          <div className="flex flex-col gap-2">
            <select
              className={inputClass}
              value={
                !customCityMode &&
                SUGGESTED_PRAYER_CITIES.includes(
                  prefs.city as (typeof SUGGESTED_PRAYER_CITIES)[number],
                )
                  ? prefs.city
                  : "__custom__"
              }
              onChange={(e) => {
                const val = e.target.value;
                if (val === "__custom__") {
                  setCustomCityMode(true);
                  return;
                }
                setCustomCityMode(false);
                applyCity(val);
              }}
            >
              {SUGGESTED_PRAYER_CITIES.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
              <option value="__custom__">Другой город…</option>
            </select>

            {customCityMode ? (
              <div className="flex items-center gap-2">
                <input
                  type="text"
                  className={inputClass}
                  placeholder="Введите название города"
                  value={cityDraft}
                  onChange={(e) => setCityDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") applyGeo();
                  }}
                />
                <button
                  type="button"
                  onClick={applyGeo}
                  className="lumen-btn shrink-0 rounded-xl border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-2 text-[12px] text-ink"
                >
                  ОК
                </button>
              </div>
            ) : null}
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-2">
            <input
              type="text"
              className={inputClass}
              placeholder="Широта (55.7558)"
              value={latDraft}
              onChange={(e) => setLatDraft(e.target.value)}
              onBlur={applyGeo}
            />
            <input
              type="text"
              className={inputClass}
              placeholder="Долгота (37.6173)"
              value={lonDraft}
              onChange={(e) => setLonDraft(e.target.value)}
              onBlur={applyGeo}
            />
          </div>
        )}

        <div className="flex items-center justify-between gap-2 pt-0.5">
          <button
            type="button"
            disabled={detecting}
            onClick={handleDetectGeo}
            className="rounded-lg border border-line bg-surface px-2.5 py-1.5 text-[11.5px] text-muted transition-colors hover:border-line-strong hover:text-ink disabled:opacity-50"
          >
            {detecting ? "Определяем…" : "Определить автоматически"}
          </button>
          {shownTimezone ? (
            <span className="truncate font-mono text-[10.5px] text-faint">{shownTimezone}</span>
          ) : null}
        </div>

        <div className="grid grid-cols-1 gap-2 pt-1 sm:grid-cols-2">
          <label className="flex flex-col gap-1">
            <span className="px-1 text-[11.5px] text-muted">Метод расчёта</span>
            <select
              className={inputClass}
              value={prefs.method}
              onChange={(e) => commit({ ...prefs, method: Number(e.target.value) || 14 })}
            >
              {PRAYER_METHODS.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.label}
                </option>
              ))}
            </select>
          </label>
          <label className="flex flex-col gap-1">
            <span className="px-1 text-[11.5px] text-muted">Мазхаб (Аср)</span>
            <select
              className={inputClass}
              value={prefs.school}
              onChange={(e) => commit({ ...prefs, school: Number(e.target.value) })}
            >
              {PRAYER_SCHOOLS.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.label}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>

      {/* Уведомления и приоритет */}
      <div className={sectionClass}>
        <div className="flex items-center justify-between gap-2 px-1">
          <span className="text-[11px] font-medium tracking-[0.04em] text-faint uppercase">
            Уведомления
          </span>
          <button
            type="button"
            onClick={handleTestNotify}
            className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-muted transition-colors hover:border-line-strong hover:text-ink"
          >
            Проверить
          </button>
        </div>

        <div className="flex flex-col gap-1.5 px-1">
          <span className="text-[12px] text-muted">Предупреждать до намаза</span>
          <div className="grid grid-cols-4 gap-1.5">
            {REMIND_BEFORE_OPTIONS.map((opt) => {
              const active = prefs.remindBeforeMin === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => commit({ ...prefs, remindBeforeMin: opt.value })}
                  aria-pressed={active}
                  className={`${pillBtnBase} ${
                    active
                      ? "border-signal/60 bg-signal/15 text-ink"
                      : "border-line bg-surface text-muted hover:text-ink"
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
        </div>

        <ToggleRow
          label="Уведомлять в момент наступления"
          hint="Показывать уведомление точно во время начала намаза."
          on={prefs.notifyOnTime}
          onToggle={() => commit({ ...prefs, notifyOnTime: !prefs.notifyOnTime })}
        />

        <ToggleRow
          label="Приоритетное уведомление"
          hint="Поверх остальных уведомлений, с меткой «Важно», увеличенным временем показа и звуком."
          on={prefs.priorityNotify}
          onToggle={() => commit({ ...prefs, priorityNotify: !prefs.priorityNotify })}
        />

        <div className="flex flex-col gap-1.5 px-1 pt-1">
          <span className="text-[12px] text-muted">Активные намазы для уведомлений</span>
          <div className="grid grid-cols-5 gap-1">
            {PRAYER_ORDER.map((name) => {
              const active = prefs.enabledPrayers[name];
              return (
                <button
                  key={name}
                  type="button"
                  onClick={() => togglePrayer(name)}
                  aria-pressed={active}
                  className={`rounded-lg border px-1.5 py-1.5 text-[11px] font-medium transition-colors ${
                    active
                      ? "border-signal/55 bg-signal/15 text-ink"
                      : "border-line bg-surface text-faint line-through opacity-70 hover:opacity-100"
                  }`}
                >
                  {PRAYER_LABELS[name]}
                </button>
              );
            })}
          </div>
        </div>
      </div>

      {/* Корректировка времени (поправки) */}
      <div className={sectionClass}>
        <button
          type="button"
          onClick={() => setShowOffsets((v) => !v)}
          className="flex w-full items-center justify-between px-1 text-left"
        >
          <span className="text-[11px] font-medium tracking-[0.04em] text-faint uppercase">
            Поправки времени (мин)
          </span>
          <span className="text-[11px] text-muted">{showOffsets ? "скрыть" : "настроить"}</span>
        </button>

        {showOffsets ? (
          <div className="flex flex-col gap-1.5 pt-1">
            {PRAYER_ORDER.map((name) => {
              const val = prefs.offsets[name];
              return (
                <div
                  key={name}
                  className="flex items-center justify-between rounded-lg bg-surface/60 px-2.5 py-1.5"
                >
                  <span className="text-[12px] text-ink">{PRAYER_LABELS[name]}</span>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => changeOffset(name, -1)}
                      className="inline-flex size-6 items-center justify-center rounded-md border border-line bg-surface text-[12px] text-muted hover:text-ink"
                    >
                      −
                    </button>
                    <span className="w-10 text-center font-mono text-[11.5px] text-ink">
                      {val > 0 ? `+${val}` : val}
                    </span>
                    <button
                      type="button"
                      onClick={() => changeOffset(name, 1)}
                      className="inline-flex size-6 items-center justify-center rounded-md border border-line bg-surface text-[12px] text-muted hover:text-ink"
                    >
                      +
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        ) : null}
      </div>
    </div>
  );
}
