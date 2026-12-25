import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";

import { api, desktop } from "@shared/api";
import { resolveHotkey, type Hotkeys } from "@shared/lib/hotkeys";
import { AudioScreen } from "./screen";

export function AudioPopupWindow() {
  const [active, setActive] = useState(true);
  const [hotkeys, setHotkeys] = useState<Hotkeys>({});
  const activeRef = useRef(active);
  activeRef.current = active;
  const rafIdsRef = useRef<number[]>([]);

  const cancelPendingReady = useCallback(() => {
    for (const id of rafIdsRef.current) {
      window.cancelAnimationFrame(id);
    }
    rafIdsRef.current = [];
  }, []);

  const loadHotkeys = useCallback(() => {
    void api
      .windowPrefs()
      .then((prefs) => {
        if (prefs.hotkeys && typeof prefs.hotkeys === "object") {
          setHotkeys(prefs.hotkeys as Hotkeys);
        }
      })
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    loadHotkeys();
    if (!desktop()) {
      return;
    }
    let alive = true;
    const stops: Array<() => void> = [];
    const keep = (unlisten: () => void) => {
      if (!alive) unlisten();
      else stops.push(unlisten);
    };
    void listen("audio-open", () => {
      if (!alive) return;
      cancelPendingReady();
      setActive(true);
      loadHotkeys();
    }).then(keep);
    void listen("audio-hide", () => {
      if (!alive) return;
      cancelPendingReady();
      setActive(false);
    }).then(keep);
    return () => {
      alive = false;
      cancelPendingReady();
      stops.forEach((unlisten) => unlisten());
    };
  }, [cancelPendingReady, loadHotkeys]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (document.querySelector(":popover-open")) return;
      void api.hide();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const handleReady = useCallback(() => {
    if (!desktop() || !activeRef.current) return;
    cancelPendingReady();
    const id1 = window.requestAnimationFrame(() => {
      const id2 = window.requestAnimationFrame(() => {
        rafIdsRef.current = [];
        if (activeRef.current) {
          void api.popupReady("audio").catch(() => undefined);
        }
      });
      rafIdsRef.current = [id2];
    });
    rafIdsRef.current = [id1];
  }, [cancelPendingReady]);

  if (!active) {
    return null;
  }

  return (
    <AudioScreen
      popup
      hotkey={resolveHotkey(hotkeys, "audio.open")}
      micHotkey={resolveHotkey(hotkeys, "audio.mic_mute")}
      onReady={handleReady}
      onHide={() => void api.hide()}
    />
  );
}
