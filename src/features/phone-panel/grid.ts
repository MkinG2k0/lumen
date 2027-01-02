import type { PhonePanelWidget } from "@shared/model/types";

export type GridRect = {
  col: number;
  row: number;
  w: number;
  h: number;
};

export function rectsOverlap(a: GridRect, b: GridRect): boolean {
  return (
    a.col < b.col + b.w &&
    a.col + a.w > b.col &&
    a.row < b.row + b.h &&
    a.row + a.h > b.row
  );
}

export function clampRect(rect: GridRect, cols: number, rows: number, minW = 1, minH = 1): GridRect {
  const w = Math.max(minW, Math.min(cols, Math.round(rect.w)));
  const h = Math.max(minH, Math.min(rows, Math.round(rect.h)));
  const col = Math.max(0, Math.min(cols - w, Math.round(rect.col)));
  const row = Math.max(0, Math.min(rows - h, Math.round(rect.row)));
  return { col, row, w, h };
}

export function canPlaceWidget(
  widgets: readonly PhonePanelWidget[],
  rect: GridRect,
  cols: number,
  rows: number,
  ignoreId?: string,
): boolean {
  if (rect.col < 0 || rect.row < 0 || rect.w < 1 || rect.h < 1) return false;
  if (rect.col + rect.w > cols || rect.row + rect.h > rows) return false;
  for (const other of widgets) {
    if (ignoreId && other.id === ignoreId) continue;
    if (rectsOverlap(rect, other)) return false;
  }
  return true;
}

export function findFreeSlot(
  widgets: readonly PhonePanelWidget[],
  wantW: number,
  wantH: number,
  cols: number,
  rows: number,
): GridRect | null {
  const w = Math.max(1, Math.min(cols, wantW));
  const h = Math.max(1, Math.min(rows, wantH));

  for (let r = 0; r <= rows - h; r++) {
    for (let c = 0; c <= cols - w; c++) {
      const cand: GridRect = { col: c, row: r, w, h };
      if (canPlaceWidget(widgets, cand, cols, rows)) {
        return cand;
      }
    }
  }

  // Fallback: try shrinking down to 2×2 or 1×1 if grid is tight
  const fallbacks: Array<[number, number]> = [
    [Math.min(w, 3), Math.min(h, 2)],
    [Math.min(w, 2), Math.min(h, 2)],
    [2, 1],
    [1, 1],
  ];
  for (const [fw, fh] of fallbacks) {
    if (fw < 1 || fh < 1 || fw > cols || fh > rows) continue;
    for (let r = 0; r <= rows - fh; r++) {
      for (let c = 0; c <= cols - fw; c++) {
        const cand: GridRect = { col: c, row: r, w: fw, h: fh };
        if (canPlaceWidget(widgets, cand, cols, rows)) {
          return cand;
        }
      }
    }
  }
  return null;
}

export function moveWidgetOnGrid(
  widgets: readonly PhonePanelWidget[],
  id: string,
  targetCol: number,
  targetRow: number,
  cols: number,
  rows: number,
): PhonePanelWidget[] {
  const current = widgets.find((w) => w.id === id);
  if (!current) return [...widgets];
  const next = clampRect(
    { col: targetCol, row: targetRow, w: current.w, h: current.h },
    cols,
    rows,
  );
  if (!canPlaceWidget(widgets, next, cols, rows, id)) {
    return [...widgets];
  }
  return widgets.map((w) => (w.id === id ? { ...w, ...next } : w));
}

export function resizeWidgetOnGrid(
  widgets: readonly PhonePanelWidget[],
  id: string,
  nextW: number,
  nextH: number,
  cols: number,
  rows: number,
  minW = 1,
  minH = 1,
): PhonePanelWidget[] {
  const current = widgets.find((w) => w.id === id);
  if (!current) return [...widgets];
  const maxW = Math.max(minW, cols - current.col);
  const maxH = Math.max(minH, rows - current.row);
  const rect: GridRect = {
    col: current.col,
    row: current.row,
    w: Math.max(minW, Math.min(maxW, Math.round(nextW))),
    h: Math.max(minH, Math.min(maxH, Math.round(nextH))),
  };
  if (!canPlaceWidget(widgets, rect, cols, rows, id)) {
    return [...widgets];
  }
  return widgets.map((w) => (w.id === id ? { ...w, w: rect.w, h: rect.h } : w));
}

export function reflowWidgetsForGrid(
  widgets: readonly PhonePanelWidget[],
  cols: number,
  rows: number,
): PhonePanelWidget[] {
  const placed: PhonePanelWidget[] = [];
  for (const w of widgets) {
    const clamped = clampRect(w, cols, rows);
    if (canPlaceWidget(placed, clamped, cols, rows)) {
      placed.push({ ...w, ...clamped });
    } else {
      const slot = findFreeSlot(placed, clamped.w, clamped.h, cols, rows);
      if (slot) {
        placed.push({ ...w, ...slot });
      }
    }
  }
  return placed;
}
