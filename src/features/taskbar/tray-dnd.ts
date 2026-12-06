import type { PointerEvent as ReactPointerEvent } from "react";

export const TRAY_DRAG_THRESHOLD = 5;

export type RectLike = {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
};

export function pointInRect(rect: RectLike, x: number, y: number): boolean {
  return x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom;
}

export function computeBarInsertIndex(
  rects: readonly RectLike[],
  x: number,
  y: number,
  side: boolean,
): number {
  for (let i = 0; i < rects.length; i += 1) {
    const r = rects[i]!;
    if (side) {
      if (y < r.top + r.height / 2) return i;
    } else if (x < r.left + r.width / 2) {
      return i;
    }
  }
  return rects.length;
}

export function computeGridInsertIndex(
  rects: readonly RectLike[],
  x: number,
  y: number,
): number {
  if (rects.length === 0) return 0;

  let bestIndex = 0;
  let bestDistY = Number.POSITIVE_INFINITY;
  let bestDistX = Number.POSITIVE_INFINITY;

  for (let i = 0; i < rects.length; i += 1) {
    const r = rects[i]!;
    const distY = y < r.top ? r.top - y : y > r.bottom ? y - r.bottom : 0;
    const cx = r.left + r.width / 2;
    const distX = Math.abs(x - cx);
    if (distY < bestDistY - 0.5 || (Math.abs(distY - bestDistY) <= 0.5 && distX < bestDistX)) {
      bestDistY = distY;
      bestDistX = distX;
      bestIndex = i;
    }
  }

  const best = rects[bestIndex]!;
  return x < best.left + best.width / 2 ? bestIndex : bestIndex + 1;
}

export function adjustMoveIndex(slotIndex: number, fromIndex: number): number {
  if (fromIndex < 0) return slotIndex;
  return fromIndex < slotIndex ? slotIndex - 1 : slotIndex;
}

export function beginTrayPointerDrag(
  event: ReactPointerEvent<HTMLElement>,
  onStart: () => void,
  onSuppressClick: () => void,
) {
  if (event.button !== 0) return;
  const el = event.currentTarget;
  const pointerId = event.pointerId;
  const originX = event.clientX;
  const originY = event.clientY;
  let started = false;

  try {
    el.setPointerCapture(pointerId);
  } catch {
    /* ignore */
  }

  const cleanup = () => {
    el.removeEventListener("pointermove", onMove);
    el.removeEventListener("pointerup", onStop);
    el.removeEventListener("pointercancel", onStop);
    try {
      if (el.hasPointerCapture(pointerId)) {
        el.releasePointerCapture(pointerId);
      }
    } catch {
      /* ignore */
    }
  };

  const onMove = (ev: PointerEvent) => {
    if (started) return;
    if (Math.hypot(ev.clientX - originX, ev.clientY - originY) < TRAY_DRAG_THRESHOLD) return;
    started = true;
    cleanup();
    onSuppressClick();
    onStart();
  };

  const onStop = () => {
    cleanup();
  };

  el.addEventListener("pointermove", onMove);
  el.addEventListener("pointerup", onStop);
  el.addEventListener("pointercancel", onStop);
}
