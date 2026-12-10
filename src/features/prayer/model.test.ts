import { describe, expect, it } from "vitest";

import {
  clampPrayerPrefs,
  computePrayerProgress,
  formatRemaining,
  parseClockMinutes,
} from "./model";

describe("prayer model", () => {
  it("clamps prayer prefs and normalizes invalid fields", () => {
    const prefs = clampPrayerPrefs({
      geoMode: "invalid" as never,
      city: "   Казань   ",
      lat: 120,
      lon: -200,
      method: 99,
      school: 4 as never,
      remindBeforeMin: 7 as never,
      offsets: { fajr: -50, dhuhr: 40, asr: 5, maghrib: 0, isha: -10 },
    });
    expect(prefs.geoMode).toBe("city");
    expect(prefs.city).toBe("Казань");
    expect(prefs.lat).toBe(90);
    expect(prefs.lon).toBe(-180);
    expect(prefs.method).toBe(23);
    expect(prefs.school).toBe(1);
    expect(prefs.remindBeforeMin).toBe(10);
    expect(prefs.offsets).toEqual({
      fajr: -30,
      dhuhr: 30,
      asr: 5,
      maghrib: 0,
      isha: -10,
    });
  });

  it("formats remaining time concisely", () => {
    expect(formatRemaining(0)).toBe("сейчас");
    expect(formatRemaining(45)).toBe("1м");
    expect(formatRemaining(12 * 60)).toBe("12м");
    expect(formatRemaining(90 * 60)).toBe("1ч 30м");
    expect(formatRemaining(120 * 60)).toBe("2ч");
  });

  it("parses HH:MM clocks and computes interval progress", () => {
    expect(parseClockMinutes("05:26")).toBe(326);
    expect(parseClockMinutes("25:00")).toBeNull();
    const progress = computePrayerProgress(
      { fajr: "05:00", dhuhr: "12:00", asr: "15:00", maghrib: "18:00", isha: "20:00" },
      "asr",
      90 * 60,
    );
    expect(progress).toBe(50);
  });
});
