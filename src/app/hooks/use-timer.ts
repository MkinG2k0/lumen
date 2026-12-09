import { useEffect, useRef, useState } from "react";

import { api } from "@shared/api";
import { beep } from "@shared/lib/beep";
import { notify } from "@shared/notifications";
import type { TimerState } from "@shared/model/types";

export function useTimer(enabled: boolean) {
  const [timer, setTimer] = useState<TimerState>({
    running: false,
    endsAt: null,
    remaining: 25 * 60,
    total: 25 * 60,
    label: "Фокус",
  });
  const alarmed = useRef(false);

  useEffect(() => {
    if (!timer.running || timer.endsAt == null) {
      alarmed.current = false;
      return;
    }
    const endsAt = timer.endsAt;
    const label = timer.label;
    const id = window.setInterval(() => {
      const left = Math.max(0, Math.round((endsAt - Date.now()) / 1000));
      if (left <= 0) {
        setTimer((current) => ({ ...current, remaining: 0, running: false, endsAt: null }));
        if (!alarmed.current) {
          alarmed.current = true;
          beep();
          notify.info(`${label} закончился`, "Время вышло", {
            source: "Таймер",
            durationMs: 5000,
          });
          if (enabled) void api.show("tools");
        }
        return;
      }
      setTimer((current) =>
        current.remaining === left ? current : { ...current, remaining: left },
      );
    }, 1000);
    return () => window.clearInterval(id);
  }, [enabled, timer.endsAt, timer.label, timer.running]);

  useEffect(() => {
    if (enabled) return;
    setTimer((current) => (current.running ? { ...current, running: false, endsAt: null } : current));
  }, [enabled]);

  return { timer, setTimer };
}
