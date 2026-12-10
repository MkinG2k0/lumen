import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { sampleHwMon } from "@shared/api/mocks";
import type { HwMonSnapshot, HwSensor } from "@shared/model/types";

const MAX_HISTORY_POINTS = 48;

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
    return {
      snapshot: initial,
      history: appendHistory({}, initial),
    };
  });

  useEffect(() => {
    let alive = true;
    void api
      .hwmonSnapshot()
      .then((snap) => {
        if (!alive) return;
        setStore((prev) => ({
          snapshot: snap,
          history: appendHistory(prev.history, snap),
        }));
      })
      .catch(() => undefined);

    if (!desktop()) {
      return () => {
        alive = false;
      };
    }

    const sub = listen<HwMonSnapshot>("hwmon-tick", (event) => {
      if (!alive || !event.payload) return;
      const snap = event.payload;
      setStore((prev) => ({
        snapshot: snap,
        history: appendHistory(prev.history, snap),
      }));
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
    setStore({
      snapshot: next,
      history: appendHistory({}, next),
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
