import { describe, expect, it } from "vitest";

import { chartRuns, downsample, seriesStats } from "./ups-series";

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
    expect(compact[0]?.value).toBe(2);
    expect(compact[1]?.value).toBe(7);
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
});
