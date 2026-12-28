import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { sampleHwMon } from "@shared/api/mocks";
import type { HwMonSnapshot, HwSensor } from "@shared/model/types";

/** 15 минут при шаге hwmon-tick 1с. */
export const MAX_HISTORY_POINTS = 15 * 60;

const EMPTY_SNAPSHOT: HwMonSnapshot = {
  ts: 0,
  connected: false,
  elevated: false,
  helperFound: true,
  motherboardDetected: false,
  error: null,
  hardware: [],
};

type HwMonStore = {
  snapshot: HwMonSnapshot;
  history: Record<string, number[]>;
};

let cachedHistory: Record<string, number[]> = {};
let cachedLastTs = 0;

function appendHistory(
  prev: Record<string, number[]>,
  next: HwMonSnapshot,
): Record<string, number[]> {
  const out: Record<string, number[]> = { ...prev };
  for (const hw of next.hardware) {
    for (const s of hw.sensors) {
      if (s.value == null || !Number.isFinite(s.value)) continue;
      const existing = out[s.id];
      const updated = existing ? [...existing, s.value] : [s.value];
      if (updated.length > MAX_HISTORY_POINTS) {
        updated.splice(0, updated.length - MAX_HISTORY_POINTS);
      }
      out[s.id] = updated;
    }
  }
  return out;
}

export function useHwMon() {
  const [store, setStore] = useState<HwMonStore>(() => {
    const initial = desktop() ? EMPTY_SNAPSHOT : sampleHwMon;
    if (Object.keys(cachedHistory).length === 0 && initial.hardware.length > 0) {
      cachedHistory = appendHistory({}, initial);
      cachedLastTs = initial.ts;
    }
    return {
      snapshot: initial,
      history: cachedHistory,
    };
  });

  useEffect(() => {
    let alive = true;
    const ingest = (snap: HwMonSnapshot) => {
      if (snap.ts === 0 || snap.ts !== cachedLastTs || Object.keys(cachedHistory).length === 0) {
        cachedHistory = appendHistory(cachedHistory, snap);
        if (snap.ts > 0) cachedLastTs = snap.ts;
      }
      setStore({
        snapshot: snap,
        history: cachedHistory,
      });
    };

    void api
      .hwmonSnapshot()
      .then((snap) => {
        if (!alive) return;
        ingest(snap);
      })
      .catch(() => undefined);

    if (!desktop()) {
      return () => {
        alive = false;
      };
    }

    const sub = listen<HwMonSnapshot>("hwmon-tick", (event) => {
      if (!alive || !event.payload) return;
      ingest(event.payload);
    });

    return () => {
      alive = false;
      void sub.then((stop) => stop());
    };
  }, []);

  const snapshot = store.snapshot;

  const allSensors = useMemo<HwSensor[]>(
    () => snapshot.hardware.flatMap((hw) => hw.sensors),
    [snapshot.hardware],
  );

  const tempSensors = useMemo(
    () => allSensors.filter((s) => s.sensorType === "Temperature"),
    [allSensors],
  );

  const fanSensors = useMemo(
    () => allSensors.filter((s) => s.sensorType === "Fan"),
    [allSensors],
  );

  const controlSensors = useMemo(
    () => allSensors.filter((s) => s.sensorType === "Control" || s.hasControl),
    [allSensors],
  );

  const resetStats = async () => {
    const next = await api.hwmonResetStats();
    cachedHistory = appendHistory({}, next);
    cachedLastTs = next.ts;
    setStore({
      snapshot: next,
      history: cachedHistory,
    });
  };

  const elevate = async () => {
    await api.hwmonElevate();
  };

  const pollNow = async () => {
    await api.hwmonPollNow();
  };

  const getHistory = useCallback(
    (sensorId: string): number[] => store.history[sensorId] ?? [],
    [store.history],
  );

  return {
    snapshot,
    allSensors,
    tempSensors,
    fanSensors,
    controlSensors,
    getHistory,
    resetStats,
    elevate,
    pollNow,
  };
}
