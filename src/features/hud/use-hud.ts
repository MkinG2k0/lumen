import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { sampleHudMonitors, sampleHudProcesses, sampleHudTelemetry } from "@shared/api/mocks";
import type {
  HudConfig,
  HudMonitorInfo,
  HudProcessInfo,
  HudTelemetrySnapshot,
} from "@shared/model/types";
import { createDefaultHudConfig } from "./model";

const EMPTY_TELEMETRY: HudTelemetrySnapshot = {
  etwStatus: "stopped",
  etwError: null,
  elevated: false,
  targetPid: null,
  targetProcess: null,
  graphicsApi: "",
  fps: 0,
  avgFps: 0,
  minFps: 0,
  maxFps: 0,
  low1Fps: 0,
  low01Fps: 0,
  frametimeMs: 0,
  frametimeHistory: [],
  frameCount: 0,
  sessionSecs: 0,
};

export function useHud() {
  const [config, setConfig] = useState<HudConfig>(() => createDefaultHudConfig());
  const [telemetry, setTelemetry] = useState<HudTelemetrySnapshot>(() =>
    desktop() ? EMPTY_TELEMETRY : sampleHudTelemetry,
  );
  const [processes, setProcesses] = useState<HudProcessInfo[]>(() =>
    desktop() ? [] : sampleHudProcesses,
  );
  const [monitors, setMonitors] = useState<HudMonitorInfo[]>(() =>
    desktop() ? [] : sampleHudMonitors,
  );

  useEffect(() => {
    let alive = true;

    void api
      .hudConfig()
      .then((cfg) => {
        if (alive) setConfig(cfg);
      })
      .catch(() => undefined);

    void api
      .hudTelemetry()
      .then((snap) => {
        if (alive) setTelemetry(snap);
      })
      .catch(() => undefined);

    void api
      .hudListMonitors()
      .then((list) => {
        if (alive) setMonitors(list);
      })
      .catch(() => undefined);

    if (!desktop()) {
      return () => {
        alive = false;
      };
    }

    const unsubCfg = listen<HudConfig>("hud-config", (event) => {
      if (alive && event.payload) setConfig(event.payload);
    });
    const unsubTel = listen<HudTelemetrySnapshot>("hud-telemetry", (event) => {
      if (alive && event.payload) setTelemetry(event.payload);
    });

    return () => {
      alive = false;
      void unsubCfg.then((stop) => stop());
      void unsubTel.then((stop) => stop());
    };
  }, []);

  const saveSeqRef = useRef(0);

  const saveConfig = useCallback(async (next: HudConfig) => {
    const seq = ++saveSeqRef.current;
    setConfig(next);
    try {
      const saved = await api.hudSaveConfig(next);
      if (saveSeqRef.current === seq) {
        setConfig(saved);
      }
    } catch {
      /* ignore */
    }
  }, []);

  const setVisible = useCallback(async (visible: boolean) => {
    setConfig((prev) => ({ ...prev, visible, editMode: visible ? prev.editMode : false }));
    try {
      const saved = await api.hudSetVisible(visible);
      setConfig(saved);
    } catch {
      /* ignore */
    }
  }, []);

  const setEditMode = useCallback(async (editMode: boolean) => {
    setConfig((prev) => ({ ...prev, editMode, visible: editMode ? true : prev.visible }));
    try {
      const saved = await api.hudSetEditMode(editMode);
      setConfig(saved);
    } catch {
      /* ignore */
    }
  }, []);

  const resetStats = useCallback(async () => {
    try {
      const next = await api.hudResetStats();
      setTelemetry(next);
    } catch {
      /* ignore */
    }
  }, []);

  const refreshProcesses = useCallback(async () => {
    try {
      const list = await api.hudListProcesses();
      setProcesses(list);
    } catch {
      /* ignore */
    }
  }, []);

  const elevate = useCallback(async () => {
    await api.hudElevate();
  }, []);

  return {
    config,
    telemetry,
    processes,
    monitors,
    saveConfig,
    setVisible,
    setEditMode,
    resetStats,
    refreshProcesses,
    elevate,
  };
}
