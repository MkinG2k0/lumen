import type {
  CardZones,
  Density,
  GlassCell,
  GridMetrics,
  PanelWidget,
  WidgetKind,
  WidgetOpts,
} from "./types";

/** Сетка платы: 4 колонки, виджет занимает w×h ячеек. */
export const GRID_COLS = 4;
export const GRID_GAP = 8;
export const GRID_X = 12;
export const GRID_CONTENT_W = 776;
export const GRID_CELL_W = (GRID_CONTENT_W - (GRID_COLS - 1) * GRID_GAP) / GRID_COLS;
export const MAX_WIDGETS = 8;
export const MAX_GRID_ROWS = 6;

export function defaultOpts(kind: WidgetKind = "text"): WidgetOpts {
  return {
    showLabel: kind !== "text",
    seconds: true,
    weekday: true,
    place: true,
    condition: true,
    humidity: true,
    feels: true,
    wind: true,
    uv: true,
    detail: true,
    temp: true,
    watts: true,
    bar: true,
    bytes: true,
    shape: "bar",
    font: "inherit",
    fontSize: 0,
    pe: true,
  };
}

/** Дефолтный размер по kind. */
export function defaultSize(kind: WidgetKind): { w: number; h: number } {
  if (kind === "cores") return { w: 4, h: 4 };
  if (kind === "clock") return { w: 4, h: 2 };
  if (
    kind === "weather" ||
    kind === "prayer" ||
    kind === "cursor" ||
    kind === "grok" ||
    kind === "devices"
  ) {
    return { w: 4, h: 2 };
  }
  if (kind === "print") return { w: 4, h: 1 };
  if (
    kind === "cpu" ||
    kind === "gpu" ||
    kind === "ram" ||
    kind === "vram" ||
    kind === "disk" ||
    kind === "top"
  ) {
    return { w: 2, h: 2 };
  }
  return { w: 2, h: 1 };
}

export function clampGrid(value: number, min: number, max: number) {
  return Math.max(min, Math.min(max, Math.round(value)));
}

/** 0 = авто; иначе 12…96 px. */
export function clampFontSize(value: number | undefined | null) {
  if (value == null || !Number.isFinite(value) || value <= 0) return 0;
  return Math.max(12, Math.min(96, Math.round(value)));
}

export function normalizeRect(col: number, row: number, w: number, h: number) {
  const gw = clampGrid(w, 1, GRID_COLS);
  const gh = clampGrid(h, 1, MAX_GRID_ROWS);
  const gc = clampGrid(col, 0, GRID_COLS - gw);
  const gr = clampGrid(row, 0, MAX_GRID_ROWS - gh);
  return { col: gc, row: gr, w: gw, h: gh };
}

export function makeWidget(
  kind: WidgetKind,
  label = "",
  at?: { col: number; row: number },
): PanelWidget {
  const size = defaultSize(kind);
  const rect = normalizeRect(at?.col ?? 0, at?.row ?? 0, size.w, size.h);
  return { kind, ...rect, label, opts: defaultOpts(kind) };
}

/** Пересечение прямоугольников сетки. */
export function rectsOverlap(
  a: { col: number; row: number; w: number; h: number },
  b: { col: number; row: number; w: number; h: number },
) {
  return (
    a.col < b.col + b.w &&
    a.col + a.w > b.col &&
    a.row < b.row + b.h &&
    a.row + a.h > b.row
  );
}

export function fitsOnGrid(widgets: PanelWidget[], candidate: PanelWidget, ignoreIndex = -1) {
  if (candidate.col < 0 || candidate.row < 0) return false;
  if (candidate.w < 1 || candidate.h < 1) return false;
  if (candidate.col + candidate.w > GRID_COLS) return false;
  if (candidate.row + candidate.h > MAX_GRID_ROWS) return false;
  return widgets.every(
    (widget, index) => index === ignoreIndex || !rectsOverlap(widget, candidate),
  );
}

/** Первая свободная ячейка под размер. */
export function findSlot(
  widgets: PanelWidget[],
  w: number,
  h: number,
): { col: number; row: number } | null {
  const size = normalizeRect(0, 0, w, h);
  for (let row = 0; row <= MAX_GRID_ROWS - size.h; row += 1) {
    for (let col = 0; col <= GRID_COLS - size.w; col += 1) {
      const probe: PanelWidget = {
        col,
        row,
        w: size.w,
        h: size.h,
        kind: "text",
        label: "",
        opts: defaultOpts(),
      };
      if (fitsOnGrid(widgets, probe)) return { col, row };
    }
  }
  return null;
}

export function densityOf(gw: number, gh: number): Density {
  if (gw <= 1 && gh <= 1) return "xs";
  if (gw === 4 && gh >= 2) return "xl";
  if (gw === 4 && gh === 1) return "lg";
  if (gw >= 2 && gh >= 2) return "md";
  return "sm";
}

export function cardZones(cell: GlassCell, opts: WidgetOpts, showLabel: boolean): CardZones {
  const density = densityOf(cell.gw, cell.gh);
  let label = showLabel && density !== "xs";
  let meta = density === "md" || density === "xl" || density === "lg";
  let bar = opts.shape === "bar" && (density === "md" || density === "xl");
  let caption = density !== "xs";
  let split = density === "lg" || density === "xl";

  // Пиксельный бюджет: bar → caption → meta → label
  if (cell.h < 100) bar = false;
  if (cell.h < 88) caption = false;
  if (cell.h < 80) meta = false;
  if (cell.h < 72) {
    label = false;
    split = false;
  }
  if (cell.h < 64) {
    bar = false;
    caption = false;
    meta = false;
    label = false;
  }
  return { label, meta, bar, caption, split };
}

export function glassTop(header: boolean) {
  return header ? 46 : 12;
}

export function glassBudget(header: boolean) {
  return header ? 422 : 456;
}

/** Единая геометрия рядов для pack / overlay / hit-test. */
export function gridMetrics(header: boolean, maxRowInput: number): GridMetrics {
  const maxRow = Math.max(1, Math.min(MAX_GRID_ROWS, maxRowInput));
  const gap = GRID_GAP;
  const budget = glassBudget(header);
  let unit = Math.floor((budget - (maxRow - 1) * gap) / maxRow);
  if (unit < 56) unit = 56;
  const used = maxRow * unit + (maxRow - 1) * gap;
  const extra = budget - used;
  const rowH = Array.from({ length: maxRow }, () => unit);
  if (extra > 0) {
    let cursor = 0;
    let rem = extra;
    while (rem > 0) {
      rowH[cursor % maxRow] += 1;
      cursor += 1;
      rem -= 1;
    }
  } else if (extra < 0) {
    let over = -extra;
    while (over > 0) {
      let best = 0;
      for (let i = 1; i < maxRow; i += 1) {
        if (rowH[i] > rowH[best]) best = i;
      }
      if (rowH[best] <= 56) break;
      rowH[best] -= 1;
      over -= 1;
    }
  }
  const rowY: number[] = [];
  let y = glassTop(header);
  for (let r = 0; r < maxRow; r += 1) {
    rowY[r] = y;
    y += rowH[r] + gap;
  }
  return { maxRow, rowH, rowY };
}

export function pageMaxRow(widgets: PanelWidget[]) {
  let maxRow = 1;
  for (const widget of widgets) {
    maxRow = Math.max(maxRow, widget.row + widget.h);
  }
  return Math.max(1, Math.min(MAX_GRID_ROWS, maxRow));
}

export function rectPixels(
  col: number,
  row: number,
  w: number,
  h: number,
  metrics: GridMetrics,
): { x: number; y: number; w: number; h: number } {
  const gap = GRID_GAP;
  const x = GRID_X + col * (GRID_CELL_W + gap);
  const top = metrics.rowY[row] ?? glassTop(true);
  let height = 0;
  for (let r = row; r < row + h && r < metrics.maxRow; r += 1) {
    height += metrics.rowH[r];
    if (r > row) height += gap;
  }
  const width = w * GRID_CELL_W + (w - 1) * gap;
  return { x, y: top, w: width, h: height };
}

export function packGlass(widgets: PanelWidget[], header = true): GlassCell[] {
  if (widgets.length === 0) return [];
  const metrics = gridMetrics(header, pageMaxRow(widgets));
  const cells: GlassCell[] = [];
  widgets.forEach((widget, index) => {
    if (widget.row >= metrics.maxRow) return;
    const box = rectPixels(widget.col, widget.row, widget.w, widget.h, metrics);
    cells.push({
      index,
      ...box,
      gw: widget.w,
      gh: widget.h,
    });
  });
  return cells;
}

/** Пиксель → ячейка сетки внутри стекла (локальные coords 0…800). */
export function hitGridCell(
  localX: number,
  localY: number,
  header: boolean,
  maxRow = MAX_GRID_ROWS,
): { col: number; row: number } {
  const metrics = gridMetrics(header, maxRow);
  const col = clampGrid(
    Math.floor((localX - GRID_X) / (GRID_CELL_W + GRID_GAP)),
    0,
    GRID_COLS - 1,
  );
  let row = metrics.maxRow - 1;
  for (let r = 0; r < metrics.maxRow; r += 1) {
    const bottom = metrics.rowY[r] + metrics.rowH[r];
    if (localY < bottom + GRID_GAP / 2) {
      row = r;
      break;
    }
  }
  return { col, row: clampGrid(row, 0, metrics.maxRow - 1) };
}
