import { describe, expect, it } from "vitest";

import { emptyStats } from "@shared/ui";
import { appendLoadHistory, HISTORY_LIMIT, pushSample, seriesStats } from "./history";

describe("load history ring buffer", () => {
  it("caps series length at limit and clamps invalid values", () => {
    let series: number[] = [];
    for (let i = 1; i <= HISTORY_LIMIT + 5; i += 1) {
      series = pushSample(series, i);
    }
    expect(series).toHaveLength(HISTORY_LIMIT);
    expect(series[0]).toBe(6);
    expect(series[series.length - 1]).toBe(HISTORY_LIMIT + 5);

    expect(pushSample([], Number.NaN)).toEqual([0]);
    expect(pushSample([], -12)).toEqual([0]);
  });

  it("appends telemetry snapshots once memory is known", () => {
    const empty = { cpu: [], gpu: [], ram: [], netRx: [], netTx: [] };
    expect(appendLoadHistory(empty, emptyStats)).toBe(empty);

    const next = appendLoadHistory(empty, {
      ...emptyStats,
      cpu: 18,
      memUsed: 16,
      memTotal: 32,
      gpuLoad: 42,
      netRxBps: 1200,
      netTxBps: 300,
    });
    expect(next.cpu).toEqual([18]);
    expect(next.ram).toEqual([50]);
    expect(next.gpu).toEqual([42]);
    expect(next.netRx).toEqual([1200]);
    expect(next.netTx).toEqual([300]);
  });

  it("computes min, max, and average", () => {
    expect(seriesStats([])).toEqual({ min: 0, max: 0, avg: 0 });
    expect(seriesStats([10, 40, 25])).toEqual({ min: 10, max: 40, avg: 25 });
  });
});
