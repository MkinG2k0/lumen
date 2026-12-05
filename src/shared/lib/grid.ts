import {
  defaultSize,
  findSlot,
  fitsOnGrid,
  GRID_COLS,
  makeWidget,
  MAX_GRID_ROWS,
  MAX_WIDGETS,
  normalizeRect,
  type PanelWidget,
  type WidgetKind,
} from "@entities/panel";

export type GridHit = { col: number; row: number };

export function placeAt(
  widgets: PanelWidget[],
  source: { from: number } | { kind: WidgetKind },
  col: number,
  row: number,
): { widgets: PanelWidget[]; focus: number; note: string } | null {
  if ("kind" in source) {
    if (widgets.length >= MAX_WIDGETS) {
      return { widgets, focus: -1, note: `На странице не больше ${MAX_WIDGETS} виджетов` };
    }
    const size = defaultSize(source.kind);
    const rect = normalizeRect(col, row, size.w, size.h);
    let widget = makeWidget(source.kind, "", { col: rect.col, row: rect.row });
    widget = { ...widget, ...rect };
    if (!fitsOnGrid(widgets, widget)) {
      const slot = findSlot(widgets, size.w, size.h);
      if (!slot) return { widgets, focus: -1, note: "Нет места под этот размер" };
      widget = { ...widget, col: slot.col, row: slot.row };
    }
    const next = [...widgets, widget];
    return { widgets: next, focus: next.length - 1, note: "" };
  }

  const moving = widgets[source.from];
  if (!moving) return null;
  const rect = normalizeRect(col, row, moving.w, moving.h);
  const candidate = { ...moving, ...rect };
  if (!fitsOnGrid(widgets, candidate, source.from)) {
    return { widgets, focus: source.from, note: "Ячейка занята" };
  }
  const next = widgets.map((widget, index) => (index === source.from ? candidate : widget));
  return { widgets: next, focus: source.from, note: "" };
}

export function resizeWidget(
  widgets: PanelWidget[],
  index: number,
  w: number,
  h: number,
): { widgets: PanelWidget[]; note: string } | null {
  const current = widgets[index];
  if (!current) return null;
  const rect = normalizeRect(current.col, current.row, w, h);
  // Если вылезли за край — прижать col/row
  let col = rect.col;
  let row = rect.row;
  if (col + rect.w > GRID_COLS) col = GRID_COLS - rect.w;
  if (row + rect.h > MAX_GRID_ROWS) row = MAX_GRID_ROWS - rect.h;
  const candidate = { ...current, col, row, w: rect.w, h: rect.h };
  if (!fitsOnGrid(widgets, candidate, index)) {
    return { widgets, note: "Размер пересекается с другой плиткой" };
  }
  return {
    widgets: widgets.map((widget, i) => (i === index ? candidate : widget)),
    note: "",
  };
}

export function occupiedCells(widgets: PanelWidget[], ignoreIndex = -1): Set<string> {
  const set = new Set<string>();
  widgets.forEach((widget, index) => {
    if (index === ignoreIndex) return;
    for (let r = widget.row; r < widget.row + widget.h; r += 1) {
      for (let c = widget.col; c < widget.col + widget.w; c += 1) {
        set.add(`${c}:${r}`);
      }
    }
  });
  return set;
}
