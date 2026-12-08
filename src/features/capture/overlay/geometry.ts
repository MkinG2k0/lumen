import type { DetectTarget } from "@shared/model/types";
import type { HandleId, Point, Rect } from "./types";

const MIN_SELECTION_SIDE = 12;

export function containsPoint(rect: Rect, x: number, y: number): boolean {
  return x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height;
}

export function normalizeRect(origin: Point, x: number, y: number): Rect {
  return {
    x: Math.round(Math.min(origin.x, x)),
    y: Math.round(Math.min(origin.y, y)),
    width: Math.round(Math.abs(x - origin.x)),
    height: Math.round(Math.abs(y - origin.y)),
  };
}

export function clampRect(rect: Rect, maxW: number, maxH: number): Rect {
  const x = Math.max(0, Math.min(rect.x, Math.max(0, maxW - 1)));
  const y = Math.max(0, Math.min(rect.y, Math.max(0, maxH - 1)));
  const width = Math.max(1, Math.min(rect.width, Math.max(1, maxW - x)));
  const height = Math.max(1, Math.min(rect.height, Math.max(1, maxH - y)));
  return { x, y, width, height };
}

export function constrainSquareRect(origin: Point, x: number, y: number): Rect {
  const dx = x - origin.x;
  const dy = y - origin.y;
  const side = Math.max(Math.abs(dx), Math.abs(dy));
  const endX = origin.x + (dx >= 0 ? side : -side);
  const endY = origin.y + (dy >= 0 ? side : -side);
  return normalizeRect(origin, endX, endY);
}

export function snapArrowEnd(from: Point, x: number, y: number): Point {
  const dx = x - from.x;
  const dy = y - from.y;
  const len = Math.hypot(dx, dy);
  if (len < 1) return { x, y };
  const step = Math.PI / 12; // 15 degrees
  const snapped = Math.round(Math.atan2(dy, dx) / step) * step;
  return {
    x: Math.round(from.x + Math.cos(snapped) * len),
    y: Math.round(from.y + Math.sin(snapped) * len),
  };
}

export function targetStackAt(
  targets: DetectTarget[],
  x: number,
  y: number,
  screenW: number,
  screenH: number,
): DetectTarget[] {
  const fullScreen: DetectTarget = {
    x: 0,
    y: 0,
    width: Math.max(1, screenW),
    height: Math.max(1, screenH),
    kind: "screen",
    zIndex: 9999,
  };

  let frontZ: number | null = null;
  for (const item of targets) {
    if (item.kind !== "window") continue;
    if (!containsPoint(item, x, y)) continue;
    if (frontZ === null || item.zIndex < frontZ) {
      frontZ = item.zIndex;
    }
  }

  if (frontZ === null) {
    return [fullScreen];
  }

  const sameWindow = targets
    .filter((item) => item.zIndex === frontZ && containsPoint(item, x, y))
    .sort((a, b) => {
      const areaDiff = a.width * a.height - b.width * b.height;
      if (areaDiff !== 0) return areaDiff;
      if (a.kind === b.kind) return 0;
      return a.kind === "block" ? -1 : 1;
    });

  if (sameWindow.length === 0) {
    return [fullScreen];
  }

  const last = sameWindow[sameWindow.length - 1];
  const coversScreen =
    last.x === 0 &&
    last.y === 0 &&
    last.width >= fullScreen.width &&
    last.height >= fullScreen.height;
  return coversScreen ? sameWindow : [...sameWindow, fullScreen];
}

export function findTargetAt(
  targets: DetectTarget[],
  x: number,
  y: number,
  screenW: number,
  screenH: number,
  depthOffset = 0,
): DetectTarget {
  const stack = targetStackAt(targets, x, y, screenW, screenH);
  const clamped = Math.max(0, Math.min(depthOffset, stack.length - 1));
  return stack[clamped];
}

export function handlePoints(rect: Rect): Array<{ id: Exclude<HandleId, "move">; x: number; y: number }> {
  const cx = rect.x + rect.width / 2;
  const cy = rect.y + rect.height / 2;
  const right = rect.x + rect.width;
  const bottom = rect.y + rect.height;
  return [
    { id: "nw", x: rect.x, y: rect.y },
    { id: "n", x: cx, y: rect.y },
    { id: "ne", x: right, y: rect.y },
    { id: "e", x: right, y: cy },
    { id: "se", x: right, y: bottom },
    { id: "s", x: cx, y: bottom },
    { id: "sw", x: rect.x, y: bottom },
    { id: "w", x: rect.x, y: cy },
  ];
}

export function hitTestHandle(rect: Rect, px: number, py: number, radius = 9): HandleId | null {
  for (const pt of handlePoints(rect)) {
    if (Math.abs(px - pt.x) <= radius && Math.abs(py - pt.y) <= radius) {
      return pt.id;
    }
  }
  if (containsPoint(rect, px, py)) {
    return "move";
  }
  return null;
}

export function applyHandleResize(
  origin: Rect,
  handle: HandleId,
  dx: number,
  dy: number,
  boundsW: number,
  boundsH: number,
): Rect {
  if (handle === "move") {
    const maxX = Math.max(0, boundsW - origin.width);
    const maxY = Math.max(0, boundsH - origin.height);
    return {
      x: Math.round(Math.max(0, Math.min(maxX, origin.x + dx))),
      y: Math.round(Math.max(0, Math.min(maxY, origin.y + dy))),
      width: origin.width,
      height: origin.height,
    };
  }

  let left = origin.x;
  let top = origin.y;
  let right = origin.x + origin.width;
  let bottom = origin.y + origin.height;

  if (handle.includes("w")) {
    left = Math.max(0, Math.min(right - MIN_SELECTION_SIDE, origin.x + dx));
  }
  if (handle.includes("e")) {
    right = Math.min(boundsW, Math.max(left + MIN_SELECTION_SIDE, origin.x + origin.width + dx));
  }
  if (handle.includes("n")) {
    top = Math.max(0, Math.min(bottom - MIN_SELECTION_SIDE, origin.y + dy));
  }
  if (handle.includes("s")) {
    bottom = Math.min(boundsH, Math.max(top + MIN_SELECTION_SIDE, origin.y + origin.height + dy));
  }

  return {
    x: Math.round(left),
    y: Math.round(top),
    width: Math.max(MIN_SELECTION_SIDE, Math.round(right - left)),
    height: Math.max(MIN_SELECTION_SIDE, Math.round(bottom - top)),
  };
}

export function exportBounds(selection: Rect | null, screenW: number, screenH: number): Rect {
  if (!selection) {
    return { x: 0, y: 0, width: Math.max(1, screenW), height: Math.max(1, screenH) };
  }
  return clampRect(selection, screenW, screenH);
}
