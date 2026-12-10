import type { CSSProperties } from "react";

import type { NotificationPosition } from "@shared/model/types";
import { NoticeCard } from "./notice-card";
import type { NoticePayload } from "./types";

export const MAX_STACK_ITEMS = 5;
export const COLLAPSED_VISIBLE = 3;

const CARD_H = 68;
const CARD_COMPACT_H = 52;
const COLLAPSED_PEEK = 11;
const COLLAPSED_COMPACT_PEEK = 9;
const EXPANDED_GAP = 8;
const EXPANDED_COMPACT_GAP = 6;

export type StackCardGeometry = {
  translateY: number;
  scale: number;
  opacity: number;
  zIndex: number;
  interactive: boolean;
};

/**
 * Рассчитывает трансформацию карточки в стеке (индекс 0 — самое свежее уведомление).
 * В свёрнутом состоянии карточки складываются «колодой» с выступающими корешками;
 * при наведении (`expanded`) плавно раскрываются вертикальным списком.
 */
export function computeStackCardStyle(
  index: number,
  total: number,
  expanded: boolean,
  position: NotificationPosition,
  compact: boolean,
): StackCardGeometry {
  const isTop = position.startsWith("top");
  const dir = isTop ? 1 : -1;
  const cardH = compact ? CARD_COMPACT_H : CARD_H;
  const gap = compact ? EXPANDED_COMPACT_GAP : EXPANDED_GAP;
  const peek = compact ? COLLAPSED_COMPACT_PEEK : COLLAPSED_PEEK;
  const zIndex = Math.max(1, total - index);

  if (expanded) {
    return {
      translateY: index === 0 ? 0 : dir * index * (cardH + gap),
      scale: 1,
      opacity: 1,
      zIndex,
      interactive: true,
    };
  }

  const visualIndex = Math.min(index, COLLAPSED_VISIBLE - 1);
  return {
    translateY: visualIndex === 0 ? 0 : dir * visualIndex * peek,
    scale: Number(Math.max(0.84, 1 - visualIndex * 0.055).toFixed(3)),
    opacity: index < COLLAPSED_VISIBLE ? Number((1 - index * 0.14).toFixed(2)) : 0,
    zIndex,
    interactive: index === 0,
  };
}

export function computeStackHeight(count: number, expanded: boolean, compact: boolean): number {
  const cardH = compact ? CARD_COMPACT_H : CARD_H;
  if (count <= 1) return cardH;
  if (expanded) {
    const visible = Math.min(count, MAX_STACK_ITEMS);
    const gap = compact ? EXPANDED_COMPACT_GAP : EXPANDED_GAP;
    return visible * cardH + (visible - 1) * gap;
  }
  const visible = Math.min(count, COLLAPSED_VISIBLE);
  const peek = compact ? COLLAPSED_COMPACT_PEEK : COLLAPSED_PEEK;
  return cardH + (visible - 1) * peek;
}

export type NoticeStackProps = {
  items: NoticePayload[];
  position: NotificationPosition;
  compact: boolean;
  expanded: boolean;
  onDismiss: (id: number) => void;
  onHoverChange: (hovered: boolean) => void;
};

export function NoticeStack({
  items,
  position,
  compact,
  expanded,
  onDismiss,
  onHoverChange,
}: NoticeStackProps) {
  if (items.length === 0) return null;

  const isTop = position.startsWith("top");
  const cardH = compact ? CARD_COMPACT_H : CARD_H;
  const stackHeight = computeStackHeight(items.length, expanded && items.length > 1, compact);
  const isExpanded = expanded && items.length > 1;

  return (
    <div
      className="relative w-full"
      style={{
        height: `${stackHeight}px`,
        transition: "height 220ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
      onMouseEnter={() => onHoverChange(true)}
      onMouseLeave={() => onHoverChange(false)}
    >
      {items.map((item, index) => {
        const geo = computeStackCardStyle(index, items.length, isExpanded, position, compact);
        const style: CSSProperties = {
          position: "absolute",
          left: 0,
          right: 0,
          height: `${cardH}px`,
          ...(isTop ? { top: 0 } : { bottom: 0 }),
          transform: `translate3d(0, ${geo.translateY}px, 0) scale(${geo.scale})`,
          transformOrigin: isTop ? "top center" : "bottom center",
          opacity: geo.opacity,
          zIndex: geo.zIndex,
          pointerEvents: geo.interactive ? "auto" : "none",
          transition:
            "transform 240ms cubic-bezier(0.22, 1, 0.36, 1), opacity 200ms cubic-bezier(0.22, 1, 0.36, 1)",
          willChange: "transform, opacity",
        };

        return (
          <div key={item.id} style={style}>
            <NoticeCard
              noticeId={item.id}
              title={item.title}
              body={item.body}
              tone={item.tone}
              source={item.source}
              priority={Boolean(item.priority)}
              durationMs={item.durationMs}
              position={position}
              showProgress={item.showProgress}
              compact={compact}
              paused={isExpanded}
              onDismiss={() => onDismiss(item.id)}
            />
          </div>
        );
      })}
    </div>
  );
}
