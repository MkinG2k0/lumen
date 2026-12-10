import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { useHwMon } from "@features/sensors";
import { api, desktop } from "@shared/api";
import { sampleFansLive } from "@shared/api/mocks";
import { notify } from "@shared/notifications";
import type { FansLiveSnapshot } from "@shared/model/types";
import { FansView } from "./view";

export function FansScreen() {
  const { snapshot: hwSnap, elevate } = useHwMon();
  const [live, setLive] = useState<FansLiveSnapshot>(sampleFansLive);

  useEffect(() => {
    let alive = true;
    void api
      .fansSnapshot()
      .then((next) => {
        if (alive) setLive(next);
      })
      .catch(() => undefined);

    if (!desktop()) {
      return () => {
        alive = false;
      };
    }

    const sub = listen<FansLiveSnapshot>("fans-tick", (event) => {
      if (alive && event.payload) {
        setLive(event.payload);
      }
    });

    return () => {
      alive = false;
      void sub.then((stop) => stop());
    };
  }, []);

  return (
    <FansView
      live={live}
      hwSnap={hwSnap}
      onSaveConfig={async (cfg) => {
        const next = await api.fansSaveConfig(cfg);
        setLive(next);
      }}
      onSetMaster={async (enabled) => {
        const next = await api.fansSetMaster(enabled);
        setLive(next);
      }}
      onSyncHardware={async () => {
        const next = await api.fansSyncHardware();
        setLive(next);
      }}
      onElevate={elevate}
      onReopenDriver={async () => {
        await api.hwmonReopen();
        notify.info("Драйвер датчиков перезапускается…", undefined, {
          source: "Вентиляторы",
        });
      }}
      onCalibrateStart={async (identifier) => {
        await api.fansCalibrateStart(identifier);
        notify.info("Калибровка запущена", "Прогон 0–100% займёт ~22 сек", {
          source: "Вентиляторы",
        });
      }}
      onCalibrateCancel={async () => {
        await api.fansCalibrateCancel();
      }}
      onImportDialog={async () => {
        const next = await api.fansImportDialog();
        if (next) {
          setLive(next);
          notify.info("Конфиг FanControl импортирован", undefined, {
            source: "Вентиляторы",
          });
        }
      }}
      onExportDialog={async () => {
        const saved = await api.fansExportDialog();
        if (saved) {
          notify.info("Конфиг сохранён", undefined, { source: "Вентиляторы" });
        }
      }}
    />
  );
}
