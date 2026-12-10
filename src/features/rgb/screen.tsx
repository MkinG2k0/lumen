import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { sampleRgbLive } from "@shared/api/mocks";
import type { RgbConfig, RgbFrameEvent, RgbLiveSnapshot } from "@shared/model/types";
import { notify } from "@shared/notifications";
import { RgbView } from "./view";

export function RgbScreen() {
  const [live, setLive] = useState<RgbLiveSnapshot>(sampleRgbLive);
  const [frame, setFrame] = useState<RgbFrameEvent | null>(null);
  const [installingOpenRgb, setInstallingOpenRgb] = useState(false);
  const saveTimerRef = useRef<number | null>(null);
  const pendingConfigRef = useRef<RgbConfig | null>(null);
  const configGenRef = useRef(0);

  useEffect(() => {
    let alive = true;
    void api
      .rgbSnapshot()
      .then((snap) => {
        if (alive && configGenRef.current === 0) setLive(snap);
      })
      .catch(() => undefined);

    if (!desktop()) {
      return () => {
        alive = false;
      };
    }

    const ping = () => {
      if (document.visibilityState === "visible") {
        void api.rgbPreviewHeartbeat().catch(() => undefined);
      }
    };
    ping();
    const hb = window.setInterval(ping, 1500);
    const onVis = () => ping();
    document.addEventListener("visibilitychange", onVis);

    const unsubFrame = listen<RgbFrameEvent>("rgb-frame", (event) => {
      if (alive && event.payload) {
        setFrame(event.payload);
      }
    });
    const unsubState = listen<RgbLiveSnapshot>("rgb-state", (event) => {
      if (!alive || !event.payload) return;
      // Не затираем активное перетаскивание / ползунок устаревшим конфигом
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
          void api.rgbSaveConfig(pendingConfigRef.current).catch(() => undefined);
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
  }, []);

  const commitConfig = useCallback((next: RgbConfig, immediate = false) => {
    const gen = ++configGenRef.current;
    pendingConfigRef.current = next;
    setLive((prev) => ({ ...prev, config: next }));

    const send = () => {
      const payload = pendingConfigRef.current ?? next;
      pendingConfigRef.current = null;
      void api
        .rgbSaveConfig(payload)
        .then((snap) => {
          if (configGenRef.current === gen) {
            setLive(snap);
          }
        })
        .catch((err: unknown) => {
          notify.fromError(err, "Не удалось сохранить настройки подсветки", {
            source: "Подсветка",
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
      }, 100);
    }
  }, []);

  return (
    <RgbView
      live={live}
      frame={frame}
      installingOpenRgb={installingOpenRgb}
      onSaveConfig={commitConfig}
      onSetMaster={(enabled) => {
        if (saveTimerRef.current != null) {
          window.clearTimeout(saveTimerRef.current);
          saveTimerRef.current = null;
          pendingConfigRef.current = null;
        }
        const gen = ++configGenRef.current;
        if (!enabled) {
          setFrame(null);
        }
        setLive((prev) => ({ ...prev, config: { ...prev.config, masterEnabled: enabled } }));
        void api
          .rgbSetMaster(enabled)
          .then((snap) => {
            if (configGenRef.current === gen) {
              setLive(snap);
            }
          })
          .catch((err: unknown) => {
            notify.fromError(err, "Не удалось переключить подсветку", { source: "Подсветка" });
          });
      }}
      onRescan={() => {
        void api
          .rgbRescan()
          .then((snap) => {
            setLive((prev) => (saveTimerRef.current != null ? { ...snap, config: prev.config } : snap));
            notify.info("Сканирование RGB-контроллеров запущено", undefined, {
              source: "Подсветка",
            });
          })
          .catch((err: unknown) => {
            notify.fromError(err, "Ошибка сканирования", { source: "Подсветка" });
          });
      }}
      onLaunchOpenRgb={() => {
        void api
          .rgbLaunchOpenRgb()
          .then((snap) => {
            setLive((prev) => (saveTimerRef.current != null ? { ...snap, config: prev.config } : snap));
            notify.info("OpenRGB SDK Server запускается…", undefined, { source: "Подсветка" });
          })
          .catch((err: unknown) => {
            notify.fromError(err, "Не удалось запустить OpenRGB", { source: "Подсветка" });
          });
      }}
      onInstallOpenRgb={() => {
        if (installingOpenRgb) return;
        setInstallingOpenRgb(true);
        notify.info("Скачивание портативного OpenRGB…", "Распаковка в extensions/OpenRGB", {
          source: "Подсветка",
        });
        void api
          .rgbInstallOpenRgb()
          .then((snap) => {
            setLive((prev) => (saveTimerRef.current != null ? { ...snap, config: prev.config } : snap));
            notify.info("OpenRGB установлен и запущен", undefined, { source: "Подсветка" });
          })
          .catch((err: unknown) => {
            notify.fromError(err, "Не удалось установить OpenRGB", { source: "Подсветка" });
          })
          .finally(() => {
            setInstallingOpenRgb(false);
          });
      }}
    />
  );
}
