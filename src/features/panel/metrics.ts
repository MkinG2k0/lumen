import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

import { api, desktop } from "@shared/api";
import type { MachineStats } from "@shared/model/types";
import { emptyStats, statsNearlySame } from "@shared/ui";

/** Снимки чужих фич. Пусто, если фича выключена или кэш ещё не заполнен. */
export function usePanelMetrics() {
  const [stats, setStats] = useState<MachineStats>(emptyStats);

  useEffect(() => {
    let alive = true;
    const stops: Array<() => void> = [];
    const keep = (unlisten: () => void) => {
      if (!alive) unlisten();
      else stops.push(unlisten);
    };
    void api
      .statsSnapshot()
      .then((value) => {
        if (alive) setStats(value ?? emptyStats);
      })
      .catch(() => {
        if (alive) setStats(emptyStats);
      });
    if (desktop()) {
      void listen<MachineStats>("stats-tick", (event) => {
        setStats((prev) => (statsNearlySame(prev, event.payload) ? prev : event.payload));
      }).then(keep);
    }
    return () => {
      alive = false;
      stops.forEach((unlisten) => unlisten());
    };
  }, []);

  return { stats };
}
