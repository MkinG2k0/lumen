import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { samplePrayerStatus } from "@shared/api/mocks";
import { DEFAULT_PRAYER_PREFS, type PrayerPrefs, type PrayerStatus } from "@shared/model/types";
import { notify } from "@shared/notifications";
import { clampPrayerPrefs } from "./model";
import { PrayerView } from "./view";

export function PrayerScreen() {
  const [status, setStatus] = useState<PrayerStatus>(samplePrayerStatus);
  const [prefs, setPrefs] = useState<PrayerPrefs>({ ...DEFAULT_PRAYER_PREFS });
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    let stop = false;
    setLoading(true);
    void Promise.all([api.prayerStatus(), api.prayerPrefs()])
      .then(([nextStatus, nextPrefs]) => {
        if (stop) return;
        setStatus(nextStatus);
        setPrefs(clampPrayerPrefs(nextPrefs));
      })
      .catch(() => undefined)
      .finally(() => {
        if (!stop) setLoading(false);
      });

    const unlistenStatus = desktop()
      ? listen<PrayerStatus>("prayer-status", (event) => {
          if (!stop) setStatus(event.payload);
        })
      : null;
    const unlistenPrefs = desktop()
      ? listen<PrayerPrefs>("prayer-prefs", (event) => {
          if (!stop) setPrefs(clampPrayerPrefs(event.payload));
        })
      : null;

    const tick = window.setInterval(() => {
      setStatus((cur) =>
        cur.remainingSeconds > 0
          ? { ...cur, remainingSeconds: cur.remainingSeconds - 1 }
          : cur,
      );
    }, 1000);

    return () => {
      stop = true;
      window.clearInterval(tick);
      if (unlistenStatus) void unlistenStatus.then((drop) => drop());
      if (unlistenPrefs) void unlistenPrefs.then((drop) => drop());
    };
  }, []);

  const handleRefresh = () => {
    setLoading(true);
    void api
      .prayerRefresh()
      .then((next) => setStatus(next))
      .catch(() => undefined)
      .finally(() => setLoading(false));
  };

  const handleChangePrefs = (next: PrayerPrefs) => {
    const clean = clampPrayerPrefs(next);
    setPrefs(clean);
    void api
      .setPrayerPrefs(clean)
      .then((nextStatus) => setStatus(nextStatus))
      .catch(() => undefined);
  };

  const handleTestNotify = () => {
    if (desktop()) {
      void api.prayerTestNotify().catch(() => undefined);
      return;
    }
    notify.info("Скоро Аср (14:37)", "Тестовое приоритетное уведомление о намазе", {
      source: "Намаз",
      priority: prefs.priorityNotify,
    });
  };

  return (
    <PrayerView
      status={status}
      prefs={prefs}
      loading={loading}
      onRefresh={handleRefresh}
      onChangePrefs={handleChangePrefs}
      onTestNotify={handleTestNotify}
    />
  );
}
