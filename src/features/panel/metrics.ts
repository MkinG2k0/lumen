import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

import { api, desktop } from "@shared/api";
import type { CursorStatus, GrokUsage, MachineStats } from "@shared/model/types";
import { emptyStats, statsNearlySame } from "@shared/ui";

/** Снимки чужих фич. Пусто, если фича выключена или кэш ещё не заполнен. */
export function usePanelMetrics() {
  const [stats, setStats] = useState<MachineStats>(emptyStats);
  const [cursor, setCursor] = useState<CursorStatus | null>(null);
  const [grok, setGrok] = useState<GrokUsage | null>(null);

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
    void api
      .cursorSnapshot()
      .then((value) => {
        if (alive) setCursor(value);
      })
      .catch(() => {
        if (alive) setCursor(null);
      });
    void api
      .grokSnapshot()
      .then((value) => {
        if (alive) setGrok(value);
      })
      .catch(() => {
        if (alive) setGrok(null);
      });
    if (desktop()) {
      void listen<MachineStats>("stats-tick", (event) => {
        setStats((prev) => (statsNearlySame(prev, event.payload) ? prev : event.payload));
      }).then(keep);
      void listen<CursorStatus>("cursor-updated", (event) => setCursor(event.payload)).then(keep);
      void listen<GrokUsage>("grok-updated", (event) => setGrok(event.payload)).then(keep);
    }
    return () => {
      alive = false;
      stops.forEach((unlisten) => unlisten());
    };
  }, []);

  return { stats, cursor, grok };
}
