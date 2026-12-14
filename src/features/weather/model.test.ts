import { describe, expect, it } from "vitest";

import {
  clampWeatherPrefs,
  computeTempBarSegment,
  computeWeekTempRange,
  formatDayLabel,
  formatRainChance,
  formatTemp,
  uvMeta,
  wmoMeta,
} from "./model";

describe("weather model", () => {
  it("maps WMO weather codes to Russian labels and icon kinds", () => {
    expect(wmoMeta(0, true)).toEqual({ label: "Ясно", icon: "clear-day" });
    expect(wmoMeta(0, false)).toEqual({ label: "Ясно", icon: "clear-night" });
    expect(wmoMeta(2, true).icon).toBe("partly-cloudy-day");
    expect(wmoMeta(2, false).icon).toBe("partly-cloudy-night");
    expect(wmoMeta(3, true).icon).toBe("cloudy");
    expect(wmoMeta(45, true).icon).toBe("fog");
    expect(wmoMeta(51, true).icon).toBe("drizzle");
    expect(wmoMeta(61, true).icon).toBe("rain");
    expect(wmoMeta(71, true).icon).toBe("snow");
    expect(wmoMeta(95, true).icon).toBe("storm");
    expect(wmoMeta(999, true)).toEqual({ label: "Переменно", icon: "cloudy" });
  });

  it("classifies UV index levels and clamps out-of-range values", () => {
    expect(uvMeta(-2)).toMatchObject({ value: 0, label: "Низкий", colorVar: "var(--color-signal)" });
    expect(uvMeta(2.4)).toMatchObject({ label: "Низкий", colorVar: "var(--color-signal)" });
    expect(uvMeta(4.2)).toMatchObject({ label: "Умеренный", colorVar: "var(--color-mid)" });
    expect(uvMeta(6.5)).toMatchObject({ label: "Высокий", colorVar: "var(--color-signal-5)" });
    expect(uvMeta(9.1)).toMatchObject({ label: "Очень высокий", colorVar: "var(--color-warn)" });
    expect(uvMeta(15)).toMatchObject({ label: "Экстремальный", colorVar: "var(--color-warn)", ratio: 1 });
  });

  it("formats temperatures and rain probability", () => {
    expect(formatTemp(14.6)).toBe("15°");
    expect(formatTemp(-3.2, "c", true)).toBe("-3°C");
    expect(formatTemp(72.4, "f", true)).toBe("72°F");
    expect(formatRainChance(64.6)).toBe("65%");
    expect(formatRainChance(-5)).toBe("0%");
    expect(formatRainChance(120)).toBe("100%");
  });

  it("computes weekly temp range and bar segments safely including zero-span", () => {
    const range = computeWeekTempRange([
      { date: "2026-12-14", weatherCode: 0, tempMin: 5, tempMax: 15, rainChanceMax: 10, precipitationMm: 0, uvIndexMax: 3, sunrise: "08:00", sunset: "16:00" },
      { date: "2026-12-15", weatherCode: 0, tempMin: 10, tempMax: 25, rainChanceMax: 20, precipitationMm: 0, uvIndexMax: 4, sunrise: "08:00", sunset: "16:00" },
    ]);
    expect(range).toEqual({ min: 5, max: 25 });
    expect(computeTempBarSegment(10, 20, 5, 25)).toEqual({ leftPct: 25, widthPct: 50 });

    const flat = computeTempBarSegment(12, 12, 12, 12);
    expect(Number.isFinite(flat.leftPct)).toBe(true);
    expect(Number.isFinite(flat.widthPct)).toBe(true);
    expect(flat.widthPct).toBeGreaterThan(0);
  });

  it("formats day labels for today, tomorrow, and weekdays", () => {
    expect(formatDayLabel("2026-12-14", 0)).toBe("Сегодня");
    expect(formatDayLabel("2026-12-15", 1)).toBe("Завтра");
    expect(formatDayLabel("2026-12-16", 2)).toBe("Ср");
  });

  it("clamps WeatherPrefs safely", () => {
    const clean = clampWeatherPrefs({
      city: "  Казань ",
      lat: 999,
      lon: -999,
      unit: "k" as unknown as "c",
      showInToolbar: false,
    });
    expect(clean.city).toBe("Казань");
    expect(clean.lat).toBe(90);
    expect(clean.lon).toBe(-180);
    expect(clean.unit).toBe("c");
    expect(clean.showInToolbar).toBe(false);
  });
});
