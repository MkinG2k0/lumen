import { describe, expect, it } from "vitest";

import { MOCK_MEDIA, MOCK_SCENARIOS, formatDuration } from "./mocks";

describe("phone mocks", () => {
  it("formats video durations safely", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(-12)).toBe("0:00");
    expect(formatDuration(Number.NaN)).toBe("0:00");
    expect(formatDuration(9)).toBe("0:09");
    expect(formatDuration(47)).toBe("0:47");
    expect(formatDuration(86)).toBe("1:26");
  });

  it("provides recent photos, videos, screenshots, and valid scenarios", () => {
    expect(MOCK_SCENARIOS.map((item) => item.id)).toEqual([
      "online",
      "charging",
      "low",
      "offline",
    ]);

    for (const scenario of MOCK_SCENARIOS) {
      expect(scenario.batteryPercent).toBeGreaterThanOrEqual(0);
      expect(scenario.batteryPercent).toBeLessThanOrEqual(100);
    }

    const photos = MOCK_MEDIA.filter((item) => item.kind === "photo");
    const videos = MOCK_MEDIA.filter((item) => item.kind === "video");
    const screenshots = MOCK_MEDIA.filter((item) => item.kind === "screenshot");

    expect(photos.length).toBeGreaterThan(0);
    expect(videos.length).toBeGreaterThan(0);
    expect(screenshots.length).toBeGreaterThan(0);

    for (const video of videos) {
      expect(video.durationSec).toBeGreaterThan(0);
    }
  });
});
