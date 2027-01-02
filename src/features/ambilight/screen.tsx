import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { sampleAmbilightLive } from "@shared/api/mocks";
import type {
  AmbilightConfig,
  AmbilightFrameEvent,
  AmbilightLiveSnapshot,
  AmbilightPortInfo,
} from "@shared/model/types";
import { notify } from "@shared/notifications";
import { AmbilightView } from "./view";

export function AmbilightScreen() {
  const [live, setLive] = useState<AmbilightLiveSnapshot>(sampleAmbilightLive);
  const [frame, setFrame] = useState<AmbilightFrameEvent | null>(null);
  const [ports, setPorts] = useState<AmbilightPortInfo[]>([]);
  const [importing, setImporting] = useState(false);
  const [stoppingConflict, setStoppingConflict] = useState(false);

  const saveTimerRef = useRef<number | null>(null);
  const pendingConfigRef = useRef<AmbilightConfig | null>(null);
  const configGenRef = useRef(0);

  const loadPorts = useCallback(() => {
    void api
      .ambilightListPorts()
      .then((list) => setPorts(list))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    let alive = true;
    void api
      .ambilightSnapshot()
      .then((snap) => {
        if (alive && configGenRef.current === 0) setLive(snap);
      })
      .catch(() => undefined);
    loadPorts();

    if (!desktop()) {
      return () => {
        alive = false;
      };
    }

    const ping = () => {
      if (document.visibilityState === "visible") {
        void api.ambilightPreviewHeartbeat().catch(() => undefined);
      }
    };
    ping();
    const hb = window.setInterval(ping, 1500);
    const onVis = () => ping();
    document.addEventListener("visibilitychange", onVis);

    const unsubFrame = listen<AmbilightFrameEvent>("ambilight-frame", (event) => {
      if (alive && event.payload) {
        setFrame(event.payload);
      }
    });
    const unsubState = listen<AmbilightLiveSnapshot>("ambilight-state", (event) => {
      if (!alive || !event.payload) return;
      if (saveTimerRef.current != null) {
        setLive((prev) => ({ ...event.payload, config: prev.config }));
      } else {
        setLive(event.payload);
      }
    });

    const flushPending = () => {
      if (saveTimerRef.current != null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
        if (pendingConfigRef.current) {
          void api.ambilightSaveConfig(pendingConfigRef.current).catch(() => undefined);
          pendingConfigRef.current = null;
        }
      }
    };
    window.addEventListener("beforeunload", flushPending);

    return () => {
      alive = false;
      window.clearInterval(hb);
      document.removeEventListener("visibilitychange", onVis);
      window.removeEventListener("beforeunload", flushPending);
      void unsubFrame.then((stop) => stop());
      void unsubState.then((stop) => stop());
      flushPending();
    };
  }, [loadPorts]);

  const commitConfig = useCallback((next: AmbilightConfig, immediate = false) => {
    const gen = ++configGenRef.current;
    pendingConfigRef.current = next;
    setLive((prev) => ({ ...prev, config: next }));

    const send = () => {
      const payload = pendingConfigRef.current ?? next;
      pendingConfigRef.current = null;
      void api
        .ambilightSaveConfig(payload)
        .then((snap) => {
          if (configGenRef.current === gen) {
            setLive(snap);
          }
        })
        .catch((err: unknown) => {
          notify.fromError(err, "Не удалось сохранить настройки амбилайта", {
            source: "Амбилайт",
          });
        });
    };

    if (saveTimerRef.current != null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    if (immediate) {
      send();
    } else {
      saveTimerRef.current = window.setTimeout(() => {
        saveTimerRef.current = null;
        send();
      }, 80);
    }
  }, []);

  const handleSetEnabled = useCallback((enabled: boolean) => {
    const gen = ++configGenRef.current;
    setLive((prev) => ({ ...prev, config: { ...prev.config, enabled } }));
    void api
      .ambilightSetEnabled(enabled)
      .then((snap) => {
        if (configGenRef.current === gen) setLive(snap);
      })
      .catch((err: unknown) => {
        notify.fromError(err, "Не удалось переключить амбилайт", {
          source: "Амбилайт",
        });
      });
  }, []);

  const handleImportRambibox = useCallback((json?: string) => {
    setImporting(true);
    const gen = ++configGenRef.current;
    void api
      .ambilightImportRambibox(json)
      .then((snap) => {
        if (configGenRef.current === gen) setLive(snap);
        notify.success(
          "Конфиг RambiBox импортирован",
          `${snap.ledCount} LED · порт ${snap.config.device.port || "не задан"}`,
          { source: "Амбилайт" },
        );
      })
      .catch((err: unknown) => {
        notify.fromError(err, "Не удалось импортировать конфиг RambiBox", {
          source: "Амбилайт",
        });
      })
      .finally(() => setImporting(false));
  }, []);

  const handleStopConflict = useCallback(() => {
    const appName = live.conflictProcess;
    setStoppingConflict(true);
    const gen = ++configGenRef.current;
    void api
      .ambilightStopConflict()
      .then((snap) => {
        if (configGenRef.current === gen) setLive(snap);
        notify.success(
          appName ? `${appName} закрыт` : "Порт освобождён",
          `Переподключаюсь к ${snap.config.device.port || "контроллеру"}…`,
          { source: "Амбилайт" },
        );
      })
      .catch((err: unknown) => {
        notify.fromError(err, "Не удалось закрыть конкурирующую программу", {
          source: "Амбилайт",
        });
      })
      .finally(() => setStoppingConflict(false));
  }, [live.conflictProcess]);

  return (
    <AmbilightView
      live={live}
      frame={frame}
      ports={ports}
      importing={importing}
      stoppingConflict={stoppingConflict}
      onSaveConfig={commitConfig}
      onSetEnabled={handleSetEnabled}
      onRefreshPorts={loadPorts}
      onImportRambibox={handleImportRambibox}
      onStopConflict={handleStopConflict}
    />
  );
}
