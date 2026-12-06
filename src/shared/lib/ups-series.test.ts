import { describe, expect, it } from "vitest";

import { chartHover, chartRuns, downsample, formatHoverTime, seriesStats, timelineTicks } from "./ups-series";

describe("ups series", () => {
  it("splits a gap into separate runs", () => {
    const runs = chartRuns(
      [
        { at: 0, value: 220 },
        { at: 5_000, value: 221 },
        { at: 40_000, value: 219 },
      ],
      20_000,
    );
    expect(runs).toHaveLength(2);
    expect(runs[0]).toHaveLength(2);
    expect(runs[1]?.[0]?.value).toBe(219);
  });

  it("averages buckets when the series is long", () => {
    const points = Array.from({ length: 10 }, (_, index) => ({ at: index, value: index }));
    const compact = downsample(points, 2);
    expect(compact).toHaveLength(2);
    expect(compact[0]).toEqual({ at: 2, value: 2 });
    expect(compact[1]).toEqual({ at: 7, value: 7 });
    expect("aux" in compact[0]!).toBe(false);
  });

  it("averages aux values when present in buckets", () => {
    const points = [
      { at: 0, value: 10, aux: 100 },
      { at: 1, value: 20, aux: 200 },
      { at: 2, value: 30, aux: 300 },
      { at: 3, value: 40 },
    ];
    const compact = downsample(points, 2);
    expect(compact).toEqual([
      { at: 0.5, value: 15, aux: 150 },
      { at: 2.5, value: 35, aux: 300 },
    ]);
  });

  it("returns min, max and average", () => {
    expect(
      seriesStats([
        { at: 1, value: 10 },
        { at: 2, value: 20 },
        { at: 3, value: 30 },
      ]),
    ).toEqual({ min: 10, max: 30, avg: 20 });
  });

  it("builds timeline ticks for single point, short spans, multi-minute spans, compact mode, and multi-day spans", () => {
    const base = new Date(2026, 11, 6, 17, 42, 10).getTime();

    const single = timelineTicks(base, base, 5);
    expect(single).toEqual([{ at: base, ratio: 0, label: "17:42:10" }]);

    const under20s = timelineTicks(base, base + 12_000, 5);
    expect(under20s.map((t) => t.label)).toEqual(["17:42:10", "17:42:22"]);
    expect(under20s.map((t) => t.ratio)).toEqual([0, 1]);

    const under4m = timelineTicks(base, base + 120_000, 5);
    expect(under4m).toHaveLength(5);
    expect(under4m[0]?.label).toBe("17:42:10");
    expect(under4m[4]?.label).toBe("17:44:10");

    const multiMinute = timelineTicks(base, base + 20 * 60_000, 5);
    expect(multiMinute.map((t) => t.label)).toEqual(["17:42", "17:47", "17:52", "17:57", "18:02"]);

    const compactShort = timelineTicks(base, base + 40_000, 2);
    expect(compactShort.map((t) => t.label)).toEqual(["17:42:10", "17:42:50"]);

    const compactLong = timelineTicks(base, base + 27 * 60_000, 2);
    expect(compactLong.map((t) => t.label)).toEqual(["17:42", "18:09"]);

    const nextDay = new Date(2026, 11, 7, 1, 15, 0).getTime();
    const multiDay = timelineTicks(base, nextDay, 5);
    expect(multiDay[0]?.label).toMatch(/^06\.12 /);
    expect(multiDay.some((t) => t.label.startsWith("07.12 "))).toBe(true);
    expect(formatHoverTime(nextDay, base, nextDay)).toBe("07.12, 01:15:00");
    expect(formatHoverTime(base + 5_000, base, base + 60_000)).toBe("17:42:15");
  });

  it("resolves hover targets across runs, gaps, boundary snap, and clamped ratios", () => {
    expect(chartHover([], [], 0.5, 320)).toBeNull();

    const single = [{ at: 1000, value: 19 }];
    expect(chartHover([single], single, 0.2, 320)).toEqual({
      kind: "point",
      point: single[0],
      xRatio: 0.5,
    });

    const run1 = [
      { at: 0, value: 10 },
      { at: 10_000, value: 12 },
    ];
    const run2 = [
      { at: 90_000, value: 30 },
      { at: 100_000, value: 25 },
    ];
    const runs = [run1, run2];
    const flat = [...run1, ...run2];

    // Inside run1
    expect(chartHover(runs, flat, 0.08, 400)).toEqual({
      kind: "point",
      point: run1[1],
      xRatio: 0.1,
    });

    // Middle of gap -> gap
    expect(chartHover(runs, flat, 0.5, 400)).toEqual({
      kind: "gap",
      at: 50_000,
      xRatio: 0.5,
    });

    // Near run1 boundary inside gap within snapPx (distance = 0.02 * 400 = 8px <= 10px)
    expect(chartHover(runs, flat, 0.12, 400, 10)).toEqual({
      kind: "point",
      point: run1[1],
      xRatio: 0.1,
    });

    // Clamp out-of-range ratios
    expect(chartHover(runs, flat, -0.5, 400)).toEqual({
      kind: "point",
      point: run1[0],
      xRatio: 0,
    });
    expect(chartHover(runs, flat, 1.5, 400)).toEqual({
      kind: "point",
      point: run2[1],
      xRatio: 1,
    });
  });
});
