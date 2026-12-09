import { useEffect, useRef, useState } from "react";

import type { NotificationPosition } from "@shared/model/types";
import { NoticeStack } from "./notice-stack";
import { notify } from "./notify";
import type { NoticePayload } from "./types";

const POSITION_CLASSES: Record<NotificationPosition, string> = {
  "top-left": "top-4 left-4",
  "top-center": "top-4 left-1/2 -translate-x-1/2",
  "top-right": "top-4 right-4",
  "bottom-left": "bottom-4 left-4",
  "bottom-center": "bottom-4 left-1/2 -translate-x-1/2",
  "bottom-right": "bottom-4 right-4",
};

/**
 * Fallback-хост уведомлений для браузерного превью (`!desktop()`).
 * В Tauri не используется — там уведомления живут в отдельном оверлей-окне `notice`.
 */
export function BrowserToastHost() {
  const [items, setItems] = useState<NoticePayload[]>([]);
  const [hovered, setHovered] = useState(false);
  const hoveredRef = useRef(false);
  const remainingRef = useRef<Map<number, number>>(new Map());

  useEffect(
    () =>
      notify.subscribeBrowserStack((next) => {
        const activeIds = new Set(next.map((item) => item.id));
        for (const id of remainingRef.current.keys()) {
          if (!activeIds.has(id)) remainingRef.current.delete(id);
        }
        for (const item of next) {
          if (!remainingRef.current.has(item.id)) {
            remainingRef.current.set(item.id, item.durationMs);
          }
        }
        if (next.length === 0) {
          hoveredRef.current = false;
          setHovered(false);
        }
        setItems(next);
      }),
    [],
  );

  useEffect(() => {
    if (items.length === 0) return;
    const id = window.setInterval(() => {
      if (hoveredRef.current) return;
      const expired: number[] = [];
      for (const [noticeId, ms] of remainingRef.current.entries()) {
        const nextMs = ms - 50;
        if (nextMs <= 0) {
          expired.push(noticeId);
        } else {
          remainingRef.current.set(noticeId, nextMs);
        }
      }
      for (const noticeId of expired) {
        remainingRef.current.delete(noticeId);
        notify.dismiss(noticeId);
      }
    }, 50);
    return () => window.clearInterval(id);
  }, [items.length]);

  if (items.length === 0) return null;

  const front = items[0];

  return (
    <div
      className={`fixed z-[120] ${POSITION_CLASSES[front.position]} ${
        front.compact ? "w-[292px]" : "w-[328px]"
      }`}
    >
      <NoticeStack
        items={items}
        position={front.position}
        compact={front.compact}
        expanded={hovered && items.length > 1}
        onDismiss={(id) => notify.dismiss(id)}
        onHoverChange={(nextHovered) => {
          hoveredRef.current = nextHovered;
          setHovered(nextHovered);
        }}
      />
    </div>
  );
}
