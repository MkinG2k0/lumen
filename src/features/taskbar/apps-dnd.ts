import type { DockApp } from "@shared/model/types";

export const APP_REORDER_SPRING = {
  type: "spring",
  stiffness: 520,
  damping: 34,
  mass: 0.7,
} as const;

export function appOrderKey(app: Pick<DockApp, "hwnd" | "orderKey">): string {
  return app.orderKey || app.hwnd;
}

export function reorderAppsByKeys<T extends Pick<DockApp, "hwnd" | "orderKey">>(
  apps: readonly T[],
  orderedKeys: readonly string[],
): T[] {
  const byKey = new Map<string, T>();
  for (const app of apps) {
    byKey.set(appOrderKey(app), app);
  }
  const next: T[] = [];
  const used = new Set<string>();
  for (const key of orderedKeys) {
    const item = byKey.get(key);
    if (item && !used.has(key)) {
      used.add(key);
      next.push(item);
    }
  }
  for (const app of apps) {
    const key = appOrderKey(app);
    if (!used.has(key)) {
      used.add(key);
      next.push(app);
    }
  }
  return next;
}

export const APP_DRAG_SUPPRESS_DISTANCE = 8;

export function shouldSuppressAppClickAfterDrag(
  startIndex: number,
  finalIndex: number,
  offsetX: number,
  offsetY: number,
): boolean {
  if (startIndex >= 0 && finalIndex >= 0 && finalIndex !== startIndex) {
    return true;
  }
  return Math.hypot(offsetX, offsetY) >= APP_DRAG_SUPPRESS_DISTANCE;
}

export function reorderArray<T>(
  items: readonly T[],
  fromIndex: number,
  toIndex: number,
): T[] {
  if (
    fromIndex < 0 ||
    fromIndex >= items.length ||
    items.length <= 1 ||
    fromIndex === toIndex
  ) {
    return items.slice();
  }
  const next = items.slice();
  const [moved] = next.splice(fromIndex, 1);
  if (moved === undefined) return items.slice();
  const target = Math.max(0, Math.min(next.length, toIndex));
  next.splice(target, 0, moved);
  return next;
}
