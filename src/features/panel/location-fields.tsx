import {
  PRAYER_METHODS,
  PRAYER_SCHOOLS,
  WEATHER_LANGS,
  type PanelLayout,
} from "@entities/panel";

const SUGGESTED_CITIES = [
  "Москва",
  "Санкт-Петербург",
  "Казань",
  "Новосибирск",
  "Екатеринбург",
  "Алматы",
  "Ташкент",
  "Istanbul",
  "Dubai",
  "London",
  "Berlin",
  "Paris",
  "New York",
  "Tokyo",
] as const;

const fieldClass =
  "w-full rounded-xl border border-line bg-surface px-[13px] py-[11px] text-[14px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

export function LocationFields({
  layout,
  onLayout,
}: {
  layout: PanelLayout;
  onLayout: (layout: PanelLayout) => void;
}) {
  return (
    <div className="flex flex-col gap-3">
      <label className="flex flex-col gap-1">
        <span className="px-1 text-[13px] text-muted">Город для погоды и намаза</span>
        <input
          type="text"
          list="panel-cities"
          className={fieldClass}
          placeholder="Например: Москва или London"
          value={layout.city}
          onChange={(event) => onLayout({ ...layout, city: event.target.value })}
        />
        <datalist id="panel-cities">
          {SUGGESTED_CITIES.map((name) => (
            <option key={name} value={name} />
          ))}
        </datalist>
      </label>

      <label className="flex flex-col gap-1">
        <span className="px-1 text-[13px] text-muted">Язык погоды</span>
        <select
          className={fieldClass}
          value={layout.weatherLang}
          onChange={(event) => onLayout({ ...layout, weatherLang: event.target.value })}
        >
          {WEATHER_LANGS.map((item) => (
            <option key={item.id} value={item.id}>
              {item.label}
            </option>
          ))}
        </select>
      </label>

      <label className="flex flex-col gap-1">
        <span className="px-1 text-[13px] text-muted">Метод расчёта намаза</span>
        <select
          className={fieldClass}
          value={layout.prayerMethod}
          onChange={(event) =>
            onLayout({ ...layout, prayerMethod: Number(event.target.value) || 14 })
          }
        >
          {PRAYER_METHODS.map((item) => (
            <option key={item.id} value={item.id}>
              {item.label}
            </option>
          ))}
        </select>
      </label>

      <label className="flex flex-col gap-1">
        <span className="px-1 text-[13px] text-muted">Мазхаб (время Аср)</span>
        <select
          className={fieldClass}
          value={layout.prayerSchool}
          onChange={(event) => onLayout({ ...layout, prayerSchool: Number(event.target.value) })}
        >
          {PRAYER_SCHOOLS.map((item) => (
            <option key={item.id} value={item.id}>
              {item.label}
            </option>
          ))}
        </select>
      </label>
    </div>
  );
}
