import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { isString } from "@shared/lib/guards";
import { applyTheme, restoreThemeOnStartup } from "@shared/lib/theme";
import { isNotificationPosition, isUiTheme, type NotificationPosition } from "@shared/model/types";
import { NoticeStack } from "./notice-stack";
import type { NoticePayload, NoticeStackPayload, NoticeTone } from "./types";

const PREVIEW_NOTICE: NoticePayload = {
  id: 1,
  title: "Скриншот сохранён",
  body: "lumen_2026-12-09_22-03-40.png · скопировано",
  tone: "success",
  source: "Скриншот",
  durationMs: 3200,
  position: "bottom-right",
  showProgress: true,
  compact: false,
  sound: false,
};

function isTone(value: unknown): value is NoticeTone {
  return value === "info" || value === "success" || value === "warning" || value === "error";
}

function normalizePayload(raw: Partial<NoticePayload>): NoticePayload {
  return {
    id: typeof raw.id === "number" ? raw.id : Date.now(),
    title: isString(raw.title) ? raw.title : "",
    body: isString(raw.body) ? raw.body : "",
    tone: isTone(raw.tone) ? raw.tone : "info",
    source: isString(raw.source) ? raw.source : null,
    durationMs: typeof raw.durationMs === "number" ? raw.durationMs : 3200,
    position:
      isString(raw.position) && isNotificationPosition(raw.position)
        ? raw.position
        : "bottom-right",
    showProgress: raw.showProgress !== false,
    compact: raw.compact === true,
    sound: raw.sound === true,
  };
}

function playNoticeChime(tone: NoticeTone) {
  try {
    const AudioCtx =
      window.AudioContext ??
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return;
    const ctx = new AudioCtx();
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    const freq = tone === "error" ? 360 : tone === "warning" ? 480 : tone === "success" ? 660 : 540;
    osc.frequency.setValueAtTime(freq, ctx.currentTime);
    if (tone === "success") {
      osc.frequency.exponentialRampToValueAtTime(880, ctx.currentTime + 0.08);
    }
    gain.gain.setValueAtTime(0.0001, ctx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.045, ctx.currentTime + 0.015);
    gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + 0.16);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start();
    osc.stop(ctx.currentTime + 0.17);
    window.setTimeout(() => void ctx.close().catch(() => undefined), 250);
  } catch {
    /* Web Audio может быть заблокирован */
  }
}

export function NoticeWindow() {
  const [items, setItems] = useState<NoticePayload[]>(() => (desktop() ? [] : [PREVIEW_NOTICE]));
  const [position, setPosition] = useState<NotificationPosition>("bottom-right");
  const [compact, setCompact] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const lastSoundIdRef = useRef<number | null>(null);

  useEffect(() => {
    const onStorage = () => restoreThemeOnStartup();
    window.addEventListener("storage", onStorage);
    if (!desktop()) {
      return () => window.removeEventListener("storage", onStorage);
    }

    const unlistenStack = listen<Partial<NoticeStackPayload>>("notice-stack", (event) => {
      const p = event.payload;
      if (!p) return;
      const nextItems = Array.isArray(p.items) ? p.items.map(normalizePayload) : [];
      const nextPos: NotificationPosition =
        isString(p.position) && isNotificationPosition(p.position)
          ? p.position
          : (nextItems[0]?.position ?? "bottom-right");
      setItems(nextItems);
      setPosition(nextPos);
      setCompact(p.compact === true);
      setExpanded(p.expanded === true && nextItems.length > 1);

      if (typeof p.soundId === "number" && p.soundId !== lastSoundIdRef.current) {
        lastSoundIdRef.current = p.soundId;
        const target = nextItems.find((item) => item.id === p.soundId) ?? nextItems[0];
        if (target?.sound) {
          playNoticeChime(target.tone);
        }
      }
    });

    const unlistenTheme = listen<string>("theme-changed", (event) => {
      if (isString(event.payload) && isUiTheme(event.payload)) {
        applyTheme(event.payload);
      } else {
        restoreThemeOnStartup();
      }
    });

    return () => {
      window.removeEventListener("storage", onStorage);
      void unlistenStack.then((stop) => stop());
      void unlistenTheme.then((stop) => stop());
    };
  }, []);

  const handleDismiss = useCallback((id: number) => {
    void api.notifyDismiss(id).catch(() => undefined);
  }, []);

  const handleHover = useCallback((hovered: boolean) => {
    setExpanded((prev) => (hovered ? true : false && prev));
    if (desktop()) {
      void api.notifyHover(hovered).catch(() => undefined);
    }
  }, []);

  const isTop = position.startsWith("top");

  return (
    <div className={`flex h-full w-full flex-col p-2 ${isTop ? "justify-start" : "justify-end"}`}>
      <NoticeStack
        items={items}
        position={position}
        compact={compact}
        expanded={expanded}
        onDismiss={handleDismiss}
        onHoverChange={handleHover}
      />
    </div>
  );
}
