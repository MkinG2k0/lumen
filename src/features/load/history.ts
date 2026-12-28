import { useEffect, useState } from "react";

import { percent } from "@shared/lib/format";
import type { MachineStats } from "@shared/model/types";

/** 15 минут при шаге stats-tick 1.5с (900 / 1.5 = 600). */
export const HISTORY_LIMIT = 600;

export type LoadHistory = {
  cpu: number[];
  gpu: number[];
  ram: number[];
  netRx: number[];
  netTx: number[];
};

const EMPTY_HISTORY: LoadHistory = {
  cpu: [],
  gpu: [],
  ram: [],
  netRx: [],
  netTx: [],
};

let storedHistory: LoadHistory = EMPTY_HISTORY;

export function pushSample(series: readonly number[], value: number, limit = HISTORY_LIMIT): number[] {
  const safe = Number.isFinite(value) ? Math.max(0, value) : 0;
  if (series.length >= limit) {
    return [...series.slice(series.length - limit + 1), safe];
  }
  return [...series, safe];
}

export function appendLoadHistory(prev: LoadHistory, stats: MachineStats): LoadHistory {
  if (stats.memTotal <= 0) return prev;
  const memPct = percent(stats.memUsed, stats.memTotal);
  return {
    cpu: pushSample(prev.cpu, stats.cpu),
    gpu: stats.gpuLoad == null ? prev.gpu : pushSample(prev.gpu, stats.gpuLoad),
    ram: pushSample(prev.ram, memPct),
    netRx: pushSample(prev.netRx, stats.netRxBps ?? 0),
    netTx: pushSample(prev.netTx, stats.netTxBps ?? 0),
  };
}

export function seriesStats(series: readonly number[]): { min: number; max: number; avg: number } {
  if (series.length === 0) return { min: 0, max: 0, avg: 0 };
  let min = series[0] ?? 0;
  let max = series[0] ?? 0;
  let sum = 0;
  for (const value of series) {
    if (value < min) min = value;
    if (value > max) max = value;
    sum += value;
  }
  return { min, max, avg: sum / series.length };
}

export function resetStoredLoadHistory() {
  storedHistory = EMPTY_HISTORY;
}

export function useLoadHistory(stats: MachineStats): LoadHistory {
  const [history, setHistory] = useState<LoadHistory>(() => storedHistory);

  useEffect(() => {
    if (stats.memTotal <= 0) return;
    storedHistory = appendLoadHistory(storedHistory, stats);
    setHistory(storedHistory);
  }, [stats]);

  return history;
}
