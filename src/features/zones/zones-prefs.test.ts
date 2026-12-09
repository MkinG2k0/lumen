import { describe, expect, it } from "vitest";

import { clampZonesPrefs, DEFAULT_ZONES_PREFS } from "@shared/model/types";

describe("zones preferences", () => {
  it("defaults seamless to true and preserves explicit boolean", () => {
    expect(DEFAULT_ZONES_PREFS.seamless).toBe(true);
    expect(clampZonesPrefs(null)).toEqual(DEFAULT_ZONES_PREFS);
    expect(clampZonesPrefs({ seamless: false }).seamless).toBe(false);
    expect(clampZonesPrefs({ seamless: true }).seamless).toBe(true);
  });

  it("clamps negative and upper bounds for gap and outerGap", () => {
    expect(clampZonesPrefs({ gap: -2, outerGap: -1 }).gap).toBe(-2);
    expect(clampZonesPrefs({ gap: -2, outerGap: -1 }).outerGap).toBe(-1);
    expect(clampZonesPrefs({ gap: -99, outerGap: -99 })).toMatchObject({
      gap: -16,
      outerGap: -16,
    });
    expect(clampZonesPrefs({ gap: 99, outerGap: 99 })).toMatchObject({
      gap: 48,
      outerGap: 48,
    });
  });
});
