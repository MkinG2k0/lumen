import {
  DEFAULT_WEATHER_PREFS,
  type WeatherDailyPoint,
  type WeatherPrefs,
  type WeatherUnit,
} from "@shared/model/types";

export type WeatherIconKind =
  | "clear-day"
  | "clear-night"
  | "partly-cloudy-day"
  | "partly-cloudy-night"
  | "cloudy"
  | "fog"
  | "drizzle"
  | "rain"
  | "snow"
  | "storm";

export type WmoMeta = {
  label: string;
  icon: WeatherIconKind;
};

export type UvMeta = {
  value: number;
  label: string;
  colorVar: string;
  ratio: number;
};

export const SUGGESTED_WEATHER_CITIES = [
  { name: "Москва", country: "Россия", lat: 55.7558, lon: 37.6173, timezone: "Europe/Moscow" },
  { name: "Санкт-Петербург", country: "Россия", lat: 59.9343, lon: 30.3351, timezone: "Europe/Moscow" },
  { name: "Казань", country: "Россия", lat: 55.7961, lon: 49.1064, timezone: "Europe/Moscow" },
  { name: "Екатеринбург", country: "Россия", lat: 56.8389, lon: 60.6057, timezone: "Asia/Yekaterinburg" },
  { name: "Новосибирск", country: "Россия", lat: 55.0084, lon: 82.9357, timezone: "Asia/Novosibirsk" },
  { name: "Сочи", country: "Россия", lat: 43.5855, lon: 39.7231, timezone: "Europe/Moscow" },
  { name: "Алматы", country: "Казахстан", lat: 43.2389, lon: 76.8897, timezone: "Asia/Almaty" },
  { name: "Стамбул", country: "Турция", lat: 41.0082, lon: 28.9784, timezone: "Europe/Istanbul" },
  { name: "Дубай", country: "ОАЭ", lat: 25.2048, lon: 55.2708, timezone: "Asia/Dubai" },
] as const;

export function wmoMeta(code: number, isDay = true): WmoMeta {
  switch (code) {
    case 0:
      return { label: "Ясно", icon: isDay ? "clear-day" : "clear-night" };
    case 1:
      return {
        label: "Преимущественно ясно",
        icon: isDay ? "partly-cloudy-day" : "partly-cloudy-night",
      };
    case 2:
      return {
        label: "Переменная облачность",
        icon: isDay ? "partly-cloudy-day" : "partly-cloudy-night",
      };
    case 3:
      return { label: "Пасмурно", icon: "cloudy" };
    case 45:
    case 48:
      return { label: "Туман", icon: "fog" };
    case 51:
    case 53:
    case 55:
    case 56:
    case 57:
      return { label: "Морось", icon: "drizzle" };
    case 61:
      return { label: "Небольшой дождь", icon: "rain" };
    case 63:
      return { label: "Дождь", icon: "rain" };
    case 65:
    case 66:
    case 67:
      return { label: "Сильный дождь", icon: "rain" };
    case 71:
    case 73:
    case 75:
    case 77:
    case 85:
    case 86:
      return { label: "Снег", icon: "snow" };
    case 80:
    case 81:
    case 82:
      return { label: "Ливень", icon: "rain" };
    case 95:
    case 96:
    case 99:
      return { label: "Гроза", icon: "storm" };
    default:
      return { label: "Переменно", icon: "cloudy" };
  }
}

export function uvMeta(uv: number): UvMeta {
  const safe = Number.isFinite(uv) ? Math.max(0, uv) : 0;
  const rounded = Math.round(safe * 10) / 10;
  const ratio = Math.max(0, Math.min(1, safe / 11));
  if (safe < 3) {
    return { value: rounded, label: "Низкий", colorVar: "var(--color-signal)", ratio };
  }
  if (safe < 6) {
    return { value: rounded, label: "Умеренный", colorVar: "var(--color-mid)", ratio };
  }
  if (safe < 8) {
    return { value: rounded, label: "Высокий", colorVar: "var(--color-signal-5)", ratio };
  }
  if (safe < 11) {
    return { value: rounded, label: "Очень высокий", colorVar: "var(--color-warn)", ratio };
  }
  return { value: rounded, label: "Экстремальный", colorVar: "var(--color-warn)", ratio: 1 };
}

export function formatTemp(temp: number, unit: WeatherUnit = "c", withUnit = false): string {
  const safe = Number.isFinite(temp) ? Math.round(temp) : 0;
  const normalized = Object.is(safe, -0) ? 0 : safe;
  return withUnit ? `${normalized}°${unit === "f" ? "F" : "C"}` : `${normalized}°`;
}

export function formatRainChance(pct: number): string {
  const safe = Number.isFinite(pct) ? Math.round(Math.max(0, Math.min(100, pct))) : 0;
  return `${safe}%`;
}

export function formatWindDir(deg: number): string {
  const dirs = ["С", "СВ", "В", "ЮВ", "Ю", "ЮЗ", "З", "СЗ"] as const;
  const norm = ((Number.isFinite(deg) ? deg : 0) % 360 + 360) % 360;
  return dirs[Math.round(norm / 45) % 8];
}

export function formatPressureMmHg(hpa: number): number {
  if (!Number.isFinite(hpa) || hpa <= 0) return 0;
  return Math.round(hpa * 0.750062);
}

const WEEKDAYS_RU = ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Сб"] as const;

export function formatDayLabel(dateIso: string, index: number): string {
  if (index === 0) return "Сегодня";
  if (index === 1) return "Завтра";
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(dateIso.trim());
  if (!match) return dateIso;
  const d = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  if (Number.isNaN(d.getTime())) return dateIso;
  return WEEKDAYS_RU[d.getDay()];
}

export function formatShortDate(dateIso: string): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(dateIso.trim());
  if (!match) return "";
  return `${match[3]}.${match[2]}`;
}

export function computeWeekTempRange(daily: readonly WeatherDailyPoint[]): {
  min: number;
  max: number;
} {
  if (daily.length === 0) return { min: 0, max: 1 };
  let min = Infinity;
  let max = -Infinity;
  for (const day of daily) {
    if (Number.isFinite(day.tempMin) && day.tempMin < min) min = day.tempMin;
    if (Number.isFinite(day.tempMax) && day.tempMax > max) max = day.tempMax;
  }
  if (!Number.isFinite(min) || !Number.isFinite(max)) return { min: 0, max: 1 };
  return { min, max };
}

export function computeTempBarSegment(
  dayMin: number,
  dayMax: number,
  weekMin: number,
  weekMax: number,
): { leftPct: number; widthPct: number } {
  const span = weekMax - weekMin;
  if (!Number.isFinite(span) || span <= 0.001) {
    return { leftPct: 10, widthPct: 80 };
  }
  const lo = Math.max(weekMin, Math.min(weekMax, dayMin));
  const hi = Math.max(lo, Math.min(weekMax, dayMax));
  const leftPct = Math.max(0, Math.min(100, ((lo - weekMin) / span) * 100));
  const rawWidth = ((hi - lo) / span) * 100;
  const widthPct = Math.max(8, Math.min(100 - leftPct, rawWidth));
  return {
    leftPct: Math.round(leftPct * 10) / 10,
    widthPct: Math.round(widthPct * 10) / 10,
  };
}

export function clampWeatherPrefs(raw?: Partial<WeatherPrefs> | null): WeatherPrefs {
  const base = DEFAULT_WEATHER_PREFS;
  if (!raw) return { ...base };
  const lat =
    typeof raw.lat === "number" && Number.isFinite(raw.lat)
      ? Math.max(-90, Math.min(90, raw.lat))
      : null;
  const lon =
    typeof raw.lon === "number" && Number.isFinite(raw.lon)
      ? Math.max(-180, Math.min(180, raw.lon))
      : null;
  return {
    city: typeof raw.city === "string" ? raw.city.trim().slice(0, 80) : base.city,
    country: typeof raw.country === "string" ? raw.country.trim().slice(0, 60) : base.country,
    lat,
    lon,
    timezone: typeof raw.timezone === "string" ? raw.timezone.trim().slice(0, 64) : base.timezone,
    unit: raw.unit === "f" ? "f" : "c",
    showInToolbar:
      typeof raw.showInToolbar === "boolean" ? raw.showInToolbar : base.showInToolbar,
  };
}
