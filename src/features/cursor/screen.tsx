import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";

import { api, desktop } from "@shared/api";
import type { CursorStatus, GrokUsage } from "@shared/model/types";
import { CursorView } from "./view";

export function CursorScreen({ onSettings }: { onSettings: () => void }) {
  const [cursor, setCursor] = useState<CursorStatus | null>(null);
  const [usage, setUsage] = useState<GrokUsage | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [keySaved, setKeySaved] = useState(false);

  const refresh = useCallback((force: boolean) => {
    setBusy(true);
    void api
      .cursor(force)
      .then(setCursor)
      .catch((reason: unknown) => {
        setError(reason instanceof Error ? reason.message : "Сессия Cursor не прочиталась");
      })
      .finally(() => setBusy(false));
    void api
      .grokUsage(force)
      .then((next) => {
        setUsage(next);
        setError("");
      })
      .catch((reason: unknown) => {
        const message = reason instanceof Error ? reason.message : "Лимит не прочитался";
        if (message === "limit-pending" || message === "Фича выключена") return;
        setUsage(null);
        setError(message);
      });
  }, []);

  useEffect(() => {
    let alive = true;
    const stops: Array<() => void> = [];
    void api
      .keyStatus()
      .then((status) => {
        if (!alive) return;
        setKeySaved(status.saved);
        refresh(false);
      })
      .catch(() => {
        if (alive) refresh(false);
      });
    if (desktop()) {
      const keep = (unlisten: () => void) => {
        if (!alive) unlisten();
        else stops.push(unlisten);
      };
      void listen<CursorStatus>("cursor-updated", (event) => {
        setCursor(event.payload);
        setBusy(false);
      }).then(keep);
      void listen<GrokUsage>("grok-updated", (event) => {
        setUsage(event.payload);
        setError("");
        setBusy(false);
      }).then(keep);
      void listen<string>("grok-error", (event) => {
        setError(event.payload);
        setBusy(false);
      }).then(keep);
    }
    return () => {
      alive = false;
      stops.forEach((unlisten) => unlisten());
    };
  }, [refresh]);

  return (
    <CursorView
      usage={usage}
      cursor={cursor}
      busy={busy}
      keySaved={keySaved}
      error={error}
      onRefresh={() => refresh(true)}
      onSettings={onSettings}
    />
  );
}
