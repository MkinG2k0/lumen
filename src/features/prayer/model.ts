import {
  DEFAULT_PRAYER_PREFS,
  type PrayerName,
  type PrayerPrefs,
  type PrayerRemindBeforeMin,
  type PrayerTimings,
} from "@shared/model/types";

export const PRAYER_ORDER: readonly PrayerName[] = [
  "fajr",
  "dhuhr",
  "asr",
  "maghrib",
  "isha",
];

export const PRAYER_LABELS: Record<PrayerName, string> = {
  fajr: "Фаджр",
  dhuhr: "Зухр",
  asr: "Аср",
  maghrib: "Магриб",
  isha: "Иша",
};

export const PRAYER_SHORT_LABELS: Record<PrayerName, string> = {
  fajr: "Фаджр",
  dhuhr: "Зухр",
  asr: "Аср",
  maghrib: "Магриб",
  isha: "Иша",
};

export const REMIND_BEFORE_OPTIONS: readonly { value: PrayerRemindBeforeMin; label: string }[] = [
  { value: 0, label: "Откл" },
  { value: 5, label: "5 мин" },
  { value: 10, label: "10 мин" },
  { value: 15, label: "15 мин" },
];

export const SUGGESTED_PRAYER_CITIES = [
  "Москва",
  "Санкт-Петербург",
  "Казань",
  "Уфа",
  "Грозный",
  "Махачкала",
  "Алматы",
  "Ташкент",
  "Бишкек",
  "Баку",
  "Istanbul",
  "Dubai",
  "London",
] as const;

export function parseClockMinutes(clock: string): number | null {
  const head = clock.trim().slice(0, 5);
  const match = /^(\d{2}):(\d{2})$/.exec(head);
  if (!match) return null;
  const h = Number(match[1]);
  const m = Number(match[2]);
  if (h < 0 || h > 23 || m < 0 || m > 59) return null;
  return h * 60 + m;
}

export function clampOffset(value: unknown): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return 0;
  return Math.max(-30, Math.min(30, Math.round(value)));
}

export function clampRemindMin(value: unknown): PrayerRemindBeforeMin {
  if (value === 0 || value === 5 || value === 10 || value === 15) return value;
  return 10;
}

export function clampPrayerPrefs(raw?: Partial<PrayerPrefs> | null): PrayerPrefs {
  const base = DEFAULT_PRAYER_PREFS;
  if (!raw) return { ...base, enabledPrayers: { ...base.enabledPrayers }, offsets: { ...base.offsets } };
  const geoMode = raw.geoMode === "coords" ? "coords" : "city";
  const lat =
    typeof raw.lat === "number" && Number.isFinite(raw.lat)
      ? Math.max(-90, Math.min(90, raw.lat))
      : null;
  const lon =
    typeof raw.lon === "number" && Number.isFinite(raw.lon)
      ? Math.max(-180, Math.min(180, raw.lon))
      : null;
  const method =
    typeof raw.method === "number" && Number.isFinite(raw.method)
      ? Math.max(0, Math.min(23, Math.round(raw.method)))
      : base.method;
  const school = raw.school === 0 || raw.school === 1 ? raw.school : base.school;

  return {
    geoMode,
    city: typeof raw.city === "string" ? raw.city.trim().slice(0, 80) : base.city,
    lat,
    lon,
    timezone: typeof raw.timezone === "string" ? raw.timezone.trim().slice(0, 64) : base.timezone,
    method,
    school,
    showInToolbar: typeof raw.showInToolbar === "boolean" ? raw.showInToolbar : base.showInToolbar,
    toolbarShowCountdown:
      typeof raw.toolbarShowCountdown === "boolean"
        ? raw.toolbarShowCountdown
        : base.toolbarShowCountdown,
    remindBeforeMin: clampRemindMin(raw.remindBeforeMin),
    notifyOnTime: typeof raw.notifyOnTime === "boolean" ? raw.notifyOnTime : base.notifyOnTime,
    priorityNotify:
      typeof raw.priorityNotify === "boolean" ? raw.priorityNotify : base.priorityNotify,
    sound: typeof raw.sound === "boolean" ? raw.sound : base.sound,
    enabledPrayers: {
      fajr: raw.enabledPrayers?.fajr ?? base.enabledPrayers.fajr,
      dhuhr: raw.enabledPrayers?.dhuhr ?? base.enabledPrayers.dhuhr,
      asr: raw.enabledPrayers?.asr ?? base.enabledPrayers.asr,
      maghrib: raw.enabledPrayers?.maghrib ?? base.enabledPrayers.maghrib,
      isha: raw.enabledPrayers?.isha ?? base.enabledPrayers.isha,
    },
    offsets: {
      fajr: clampOffset(raw.offsets?.fajr),
      dhuhr: clampOffset(raw.offsets?.dhuhr),
      asr: clampOffset(raw.offsets?.asr),
      maghrib: clampOffset(raw.offsets?.maghrib),
      isha: clampOffset(raw.offsets?.isha),
    },
  };
}

export function formatRemaining(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "сейчас";
  const totalMin = Math.ceil(seconds / 60);
  if (totalMin < 60) return `${totalMin}м`;
  const hours = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  return mins > 0 ? `${hours}ч ${mins}м` : `${hours}ч`;
}

export function computePrayerProgress(
  timings: PrayerTimings,
  nextPrayer: PrayerName | null,
  remainingSeconds: number,
): number {
  if (!nextPrayer) return 0;
  const idx = PRAYER_ORDER.indexOf(nextPrayer);
  const prevName = PRAYER_ORDER[(idx - 1 + PRAYER_ORDER.length) % PRAYER_ORDER.length];
  const nextMin = parseClockMinutes(timings[nextPrayer]);
  const prevMin = parseClockMinutes(timings[prevName]);
  if (nextMin === null || prevMin === null) return 0;
  let spanMin = nextMin - prevMin;
  if (spanMin <= 0) spanMin += 24 * 60;
  const spanSec = spanMin * 60;
  if (spanSec <= 0) return 0;
  const elapsed = Math.max(0, spanSec - Math.max(0, remainingSeconds));
  return Math.max(0, Math.min(100, Math.round((elapsed / spanSec) * 100)));
}
