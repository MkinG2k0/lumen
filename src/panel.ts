import type { DeviceBattery } from "./types";

export const WIDGETS = [
  { kind: "clock", label: "Время", hint: "крупные часы" },
  { kind: "date", label: "Дата", hint: "число и день" },
  { kind: "weather", label: "Погода", hint: "город, температура, ощущ., ветер, UV" },
  { kind: "prayer", label: "Намаз", hint: "следующий намаз и все пять" },
  { kind: "print", label: "Печать", hint: "прогресс Bambu Lab" },
  { kind: "devices", label: "Устройства", hint: "заряд мыши и наушников" },
  { kind: "cpu", label: "Процессор", hint: "загрузка" },
  { kind: "gpu", label: "Видеокарта", hint: "загрузка" },
  { kind: "ram", label: "Память", hint: "полоса" },
  { kind: "vram", label: "Видеопамять", hint: "полоса" },
  { kind: "disk", label: "Диски", hint: "сколько занято" },
  { kind: "cores", label: "Ядра", hint: "сетка" },
  { kind: "top", label: "Топ процесс", hint: "кто жрёт CPU" },
  { kind: "uptime", label: "Включён", hint: "сколько включён" },
  { kind: "host", label: "Компьютер", hint: "имя машины" },
  { kind: "cursor", label: "Лимит Cursor", hint: "период, Auto, API" },
  { kind: "grok", label: "Лимит Grok", hint: "недельный процент" },
  { kind: "text", label: "Надпись", hint: "свой текст" },
  { kind: "board", label: "Плата", hint: "температура и память" },
] as const;

export type WidgetKind = (typeof WIDGETS)[number]["kind"];

/** Сетка платы: 4 колонки, виджет занимает w×h ячеек. */
export const GRID_COLS = 4;
export const GRID_GAP = 8;
export const GRID_X = 12;
export const GRID_CONTENT_W = 776;
export const GRID_CELL_W = (GRID_CONTENT_W - (GRID_COLS - 1) * GRID_GAP) / GRID_COLS;
export const MAX_WIDGETS = 8;
export const MAX_GRID_ROWS = 6;

/** Как рисовать процент: полоса, донат или только число. */
export type CardShape = "bar" | "donut" | "value";

/** Шрифт карточки. inherit — как у платы. */
export type DigitFace = "consola" | "segoe" | "bahn";
export type CardFont = "inherit" | DigitFace;

/** Настройки карточки — что показывать внутри виджета. */
export type WidgetOpts = {
  showLabel: boolean;
  seconds: boolean;
  weekday: boolean;
  place: boolean;
  condition: boolean;
  humidity: boolean;
  feels: boolean;
  wind: boolean;
  uv: boolean;
  detail: boolean;
  temp: boolean;
  watts: boolean;
  bar: boolean;
  bytes: boolean;
  shape: CardShape;
  font: CardFont;
  /** Размер цифр в px. 0 — подобрать по ячейке. */
  fontSize: number;
  /** Красить P- и E-ядра разным цветом, если процессор гибридный. */
  pe: boolean;
};

/** Верхняя полоса экрана панели. */
export type PanelChrome = {
  header: boolean;
  title: boolean;
  dots: boolean;
  clock: boolean;
};

export type PanelWidget = {
  kind: WidgetKind;
  /** Колонка 0…3 */
  col: number;
  /** Ряд 0… */
  row: number;
  /** Ширина в ячейках 1…4 */
  w: number;
  /** Высота в ячейках 1…4 */
  h: number;
  label: string;
  opts: WidgetOpts;
};

export type PanelFont = DigitFace;

export type PanelTheme = {
  font: PanelFont;
  ink: string;
  bg: string;
  card: string;
  accent: string;
};

export type PanelPage = {
  title: string;
  widgets: PanelWidget[];
};

export type ProfileEntry = { id: string; name: string };

export type ProfileIndex = { active: string; items: ProfileEntry[] };

export type ProfileBundle = ProfileIndex & { layout: PanelLayout };

export type PanelLayout = {
  city: string;
  theme: PanelTheme;
  chrome: PanelChrome;
  pages: PanelPage[];
};

export type PanelLive = {
  temp: number | null;
  condition: string;
  place: string;
  humidity: number | null;
  feels: number | null;
  wind: number | null;
  uv: number | null;
  /** Заряд устройств для карточки «Устройства». */
  devices: DeviceBattery[];
  /** «HH:MM,HH:MM,HH:MM,HH:MM,HH:MM» — фаджр, зухр, аср, магриб, иша. */
  prayer: string;
  printPct: number | null;
  printLeft: number | null;
  printName: string;
  /** off, idle, run, pause, done, fail, prep. */
  printState: string;
  printNozzle?: number | null;
  printBed?: number | null;
  printError?: boolean;
  diskUsed: number;
  diskTotal: number;
  host: string;
  linked: boolean;
  port?: string | null;
  portPref?: string | null;
  frameJpeg?: string | null;
  frameW?: number | null;
  frameH?: number | null;
  frameAgeMs?: number | null;
  frameErr?: string | null;
  page?: number | null;
  streamUrl?: string | null;
  streamSeq?: number | null;
  wifiSsid?: string | null;
  /** Температура ESP с платы (если пришла в live) */
  boardTemp?: number | null;
  boardHeap?: number | null;
  boardPsram?: number | null;
};

export type PanelWifiConfig = {
  ssid: string;
  pass: string;
};

export type PanelStreamStatus = {
  url: string;
  lanIp: string;
  port: number;
  seq: number;
  ageMs?: number | null;
  bytes: number;
  wifi: PanelWifiConfig;
  page: number;
};

export type PanelPortInfo = {
  name: string;
  ch340: boolean;
  product?: string | null;
};

export type SizePreset = { id: string; label: string; w: number; h: number };

export const SIZE_PRESETS: SizePreset[] = [
  { id: "1x1", label: "1×1", w: 1, h: 1 },
  { id: "2x1", label: "2×1", w: 2, h: 1 },
  { id: "1x2", label: "1×2", w: 1, h: 2 },
  { id: "2x2", label: "2×2", w: 2, h: 2 },
  { id: "4x1", label: "4×1", w: 4, h: 1 },
  { id: "4x2", label: "4×2", w: 4, h: 2 },
  { id: "4x4", label: "4×4", w: 4, h: 4 },
];

export function widgetMeta(kind: WidgetKind) {
  return WIDGETS.find((item) => item.kind === kind) ?? WIDGETS[0];
}

/** Дефолтный размер по kind. */
export function defaultSize(kind: WidgetKind): { w: number; h: number } {
  if (kind === "cores") return { w: 4, h: 4 };
  if (kind === "clock") return { w: 4, h: 2 };
  if (kind === "weather" || kind === "prayer" || kind === "cursor" || kind === "grok" || kind === "devices") return { w: 4, h: 2 };
  if (kind === "print") return { w: 4, h: 1 };
  if (kind === "cpu" || kind === "gpu" || kind === "ram" || kind === "vram" || kind === "disk" || kind === "top") return { w: 2, h: 2 };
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

export const DIGIT_FACES = [
  { id: "consola", label: "Consolas", css: "Consolas, ui-monospace, monospace" },
  { id: "segoe", label: "Segoe", css: '"Segoe UI", sans-serif' },
  { id: "bahn", label: "Bahnschrift", css: "Bahnschrift, sans-serif" },
] as const satisfies ReadonlyArray<{ id: DigitFace; label: string; css: string }>;

export const PALETTES = [
  { id: "night", label: "Ночь", ink: "F4F4F5", bg: "09090B", card: "101012", accent: "D5DDD0" },
  { id: "paper", label: "Бумага", ink: "1C1917", bg: "F4F1EA", card: "FFFDF8", accent: "9A3412" },
  { id: "amber", label: "Янтарь", ink: "F6E7C1", bg: "140E08", card: "1C140C", accent: "E8A317" },
  { id: "sea", label: "Море", ink: "E7F2F6", bg: "071018", card: "0C1822", accent: "7EC8C3" },
  { id: "forest", label: "Лес", ink: "E7F0E4", bg: "0C100E", card: "141A16", accent: "8FBF7A" },
] as const;

export const CATEGORIES = [
  { id: "time", label: "Время", kinds: ["clock", "date", "uptime", "prayer"] },
  { id: "print", label: "Печать", kinds: ["print"] },
  { id: "place", label: "Место", kinds: ["weather"] },
  { id: "load", label: "Нагрузка", kinds: ["cpu", "gpu", "ram", "vram", "cores", "top"] },
  { id: "machine", label: "Машина", kinds: ["disk", "host", "board", "devices"] },
  { id: "limits", label: "Лимиты", kinds: ["cursor", "grok"] },
  { id: "own", label: "Своё", kinds: ["text"] },
] as const;

export function defaultTheme(): PanelTheme {
  const night = PALETTES[0];
  return { font: "consola", ink: night.ink, bg: night.bg, card: night.card, accent: night.accent };
}

export function defaultChrome(): PanelChrome {
  return { header: true, title: true, dots: true, clock: true };
}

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

export function makeWidget(kind: WidgetKind, label = "", at?: { col: number; row: number }): PanelWidget {
  const size = defaultSize(kind);
  const rect = normalizeRect(at?.col ?? 0, at?.row ?? 0, size.w, size.h);
  return { kind, ...rect, label, opts: defaultOpts(kind) };
}

export function normalizeOpts(kind: WidgetKind, opts: Partial<WidgetOpts> | undefined): WidgetOpts {
  const base = defaultOpts(kind);
  if (!opts) return base;
  return {
    showLabel: opts.showLabel ?? base.showLabel,
    seconds: opts.seconds ?? base.seconds,
    weekday: opts.weekday ?? base.weekday,
    place: opts.place ?? base.place,
    condition: opts.condition ?? base.condition,
    humidity: opts.humidity ?? base.humidity,
    feels: opts.feels ?? base.feels,
    wind: opts.wind ?? base.wind,
    uv: opts.uv ?? base.uv,
    detail: opts.detail ?? base.detail,
    temp: opts.temp ?? base.temp,
    watts: opts.watts ?? base.watts,
    bar: opts.bar ?? base.bar,
    bytes: opts.bytes ?? base.bytes,
    shape: opts.shape === "donut" || opts.shape === "value" ? opts.shape : opts.bar === false ? "value" : "bar",
    font: opts.font && isDigitFace(opts.font) ? opts.font : "inherit",
    fontSize: clampFontSize(opts.fontSize),
    pe: opts.pe ?? true,
  };
}

export function isDigitFace(value: string): value is DigitFace {
  return DIGIT_FACES.some((item) => item.id === value);
}

export function digitFaceCss(face: DigitFace) {
  return DIGIT_FACES.find((item) => item.id === face)?.css ?? DIGIT_FACES[0].css;
}

export function resolvedFont(theme: PanelFont, font: string | undefined): DigitFace {
  if (font && isDigitFace(font)) return font;
  return isDigitFace(theme) ? theme : "consola";
}

export function normalizeChrome(chrome: Partial<PanelChrome> | undefined): PanelChrome {
  const base = defaultChrome();
  if (!chrome) return base;
  return {
    header: chrome.header ?? base.header,
    title: chrome.title ?? base.title,
    dots: chrome.dots ?? base.dots,
    clock: chrome.clock ?? base.clock,
  };
}

/** Пересечение прямоугольников сетки. */
export function rectsOverlap(
  a: { col: number; row: number; w: number; h: number },
  b: { col: number; row: number; w: number; h: number },
) {
  return a.col < b.col + b.w && a.col + a.w > b.col && a.row < b.row + b.h && a.row + a.h > b.row;
}

export function fitsOnGrid(widgets: PanelWidget[], candidate: PanelWidget, ignoreIndex = -1) {
  if (candidate.col < 0 || candidate.row < 0) return false;
  if (candidate.w < 1 || candidate.h < 1) return false;
  if (candidate.col + candidate.w > GRID_COLS) return false;
  if (candidate.row + candidate.h > MAX_GRID_ROWS) return false;
  return widgets.every((widget, index) => index === ignoreIndex || !rectsOverlap(widget, candidate));
}

/** Первая свободная ячейка под размер. */
export function findSlot(widgets: PanelWidget[], w: number, h: number): { col: number; row: number } | null {
  const size = normalizeRect(0, 0, w, h);
  for (let row = 0; row <= MAX_GRID_ROWS - size.h; row += 1) {
    for (let col = 0; col <= GRID_COLS - size.w; col += 1) {
      const probe = { col, row, w: size.w, h: size.h, kind: "text" as WidgetKind, label: "", opts: defaultOpts() };
      if (fitsOnGrid(widgets, probe)) return { col, row };
    }
  }
  return null;
}

/**
 * Миграция старого half/full → col/row/w/h.
 * Сохраняет порядок пар half+half в одном ряду.
 */
export function migrateFromSpan(
  items: Array<{ kind: WidgetKind; span?: string; label?: string; opts?: Partial<WidgetOpts>; col?: number; row?: number; w?: number; h?: number }>,
): PanelWidget[] {
  const out: PanelWidget[] = [];
  let index = 0;
  let row = 0;
  while (index < items.length && out.length < MAX_WIDGETS && row < MAX_GRID_ROWS) {
    const item = items[index];
    if (item.col != null && item.row != null && item.w != null && item.h != null) {
      const rect = normalizeRect(item.col, item.row, item.w, item.h);
      out.push({
        kind: item.kind,
        ...rect,
        label: item.label ?? "",
        opts: normalizeOpts(item.kind, item.opts),
      });
      index += 1;
      continue;
    }
    const span = item.span === "half" ? "half" : "full";
    const next = items[index + 1];
    const pair = span === "half" && next && (next.span === "half" || (next.w == null && next.span !== "full"));
    if (span === "full" || !pair) {
      const size = span === "half" ? { w: 2, h: defaultSize(item.kind).h } : defaultSize(item.kind);
      const h = Math.min(size.h, MAX_GRID_ROWS - row);
      out.push({
        kind: item.kind,
        col: span === "half" ? 0 : 0,
        row,
        w: span === "half" ? 2 : Math.min(4, size.w),
        h: Math.max(1, h),
        label: item.label ?? "",
        opts: normalizeOpts(item.kind, item.opts),
      });
      row += Math.max(1, h);
      index += 1;
    } else {
      const ha = Math.min(defaultSize(item.kind).h, MAX_GRID_ROWS - row);
      const hb = Math.min(defaultSize(next.kind).h, MAX_GRID_ROWS - row);
      const h = Math.max(1, Math.max(ha, hb));
      out.push({
        kind: item.kind,
        col: 0,
        row,
        w: 2,
        h,
        label: item.label ?? "",
        opts: normalizeOpts(item.kind, item.opts),
      });
      out.push({
        kind: next.kind,
        col: 2,
        row,
        w: 2,
        h,
        label: next.label ?? "",
        opts: normalizeOpts(next.kind, next.opts),
      });
      row += h;
      index += 2;
    }
  }
  return resolveOverlaps(out);
}

function resolveOverlaps(widgets: PanelWidget[]): PanelWidget[] {
  const placed: PanelWidget[] = [];
  for (const widget of widgets) {
    if (fitsOnGrid(placed, widget)) {
      placed.push(widget);
      continue;
    }
    const slot = findSlot(placed, widget.w, widget.h);
    if (!slot) continue;
    placed.push({ ...widget, col: slot.col, row: slot.row });
  }
  return placed;
}

export function defaultLayout(): PanelLayout {
  return {
    city: "Москва",
    theme: defaultTheme(),
    chrome: defaultChrome(),
    pages: [
      {
        title: "Время",
        widgets: [
          makeWidget("clock", "", { col: 0, row: 0 }),
          { ...makeWidget("date"), col: 0, row: 2, w: 2, h: 1 },
          { ...makeWidget("uptime"), col: 2, row: 2, w: 2, h: 1 },
          { ...makeWidget("weather"), col: 0, row: 3, w: 4, h: 1 },
          { ...makeWidget("prayer"), col: 0, row: 4, w: 4, h: 2 },
        ],
      },
      {
        title: "Нагрузка",
        widgets: [
          { ...makeWidget("cpu"), col: 0, row: 0, w: 2, h: 2 },
          { ...makeWidget("gpu"), col: 2, row: 0, w: 2, h: 2 },
          { ...makeWidget("ram"), col: 0, row: 2, w: 2, h: 2 },
          { ...makeWidget("vram"), col: 2, row: 2, w: 2, h: 2 },
          { ...makeWidget("disk"), col: 0, row: 4, w: 2, h: 2 },
          { ...makeWidget("board"), col: 2, row: 4, w: 2, h: 2 },
        ],
      },
      {
        title: "Ядра",
        widgets: [{ ...makeWidget("cores"), col: 0, row: 0, w: 4, h: 4 }],
      },
      {
        title: "Лимиты",
        widgets: [
          { ...makeWidget("cursor"), col: 0, row: 0, w: 4, h: 2 },
          { ...makeWidget("grok"), col: 0, row: 2, w: 4, h: 2 },
        ],
      },
    ],
  };
}

export function isPanelFont(value: string): value is PanelFont {
  return isDigitFace(value);
}

export function hexOf(value: string, fallback: string) {
  const raw = value.trim().replace("#", "");
  if (/^[0-9a-fA-F]{6}$/.test(raw)) return raw.toUpperCase();
  return fallback;
}

export function cssHex(value: string) {
  return `#${hexOf(value, "000000")}`;
}

function channel(hex: string, index: number) {
  return Number.parseInt(hex.slice(index, index + 2), 16);
}

function mixHex(from: string, to: string, amount: number) {
  const mix = (index: number) => Math.round(channel(from, index) + (channel(to, index) - channel(from, index)) * amount);
  return [0, 2, 4].map((index) => mix(index).toString(16).padStart(2, "0")).join("").toUpperCase();
}

export function themeColors(theme: PanelTheme) {
  const ink = hexOf(theme.ink, "F4F4F5");
  const bg = hexOf(theme.bg, "09090B");
  const card = hexOf(theme.card, "101012");
  const accent = hexOf(theme.accent, "D5DDD0");
  return {
    ink: cssHex(ink),
    bg: cssHex(bg),
    card: cssHex(card),
    accent: cssHex(accent),
    muted: cssHex(mixHex(ink, bg, 0.38)),
    faint: cssHex(mixHex(ink, bg, 0.58)),
    line: cssHex(mixHex(bg, ink, 0.14)),
    raised: cssHex(mixHex(card, ink, 0.08)),
  };
}

export function themeVars(theme: PanelTheme): Record<string, string> {
  const colors = themeColors(theme);
  return {
    "--color-ink": colors.ink,
    "--color-void": colors.bg,
    "--color-panel": colors.card,
    "--color-muted": colors.muted,
    "--color-faint": colors.faint,
    "--color-line": colors.line,
    "--color-signal": colors.accent,
    "--color-raised": colors.raised,
  };
}

export function normalizeTheme(theme: Partial<PanelTheme> | undefined): PanelTheme {
  const base = defaultTheme();
  return {
    font: theme?.font && isPanelFont(theme.font) ? theme.font : base.font,
    ink: hexOf(theme?.ink ?? "", base.ink),
    bg: hexOf(theme?.bg ?? "", base.bg),
    card: hexOf(theme?.card ?? "", base.card),
    accent: hexOf(theme?.accent ?? "", base.accent),
  };
}

type RawWidget = {
  kind: string;
  span?: string;
  col?: number;
  row?: number;
  w?: number;
  h?: number;
  label?: string;
  opts?: Partial<WidgetOpts>;
};

type RawPage = {
  title?: string;
  columns?: number;
  widgets?: RawWidget[];
};

export function withTheme(layout: PanelLayout | { city?: string; theme?: Partial<PanelTheme>; chrome?: Partial<PanelChrome>; pages?: RawPage[] }): PanelLayout {
  const pages = (layout.pages ?? []).map((page) => {
    const rawWidgets = (page.widgets ?? []).filter((widget): widget is RawWidget & { kind: WidgetKind } => isWidgetKind(widget.kind));
    const hasGrid = rawWidgets.some((widget) => widget.col != null && widget.row != null && widget.w != null && widget.h != null);
    const widgets = hasGrid
      ? resolveOverlaps(
          rawWidgets.slice(0, MAX_WIDGETS).map((widget) => {
            const size = defaultSize(widget.kind);
            const rect = normalizeRect(widget.col ?? 0, widget.row ?? 0, widget.w ?? size.w, widget.h ?? size.h);
            return {
              kind: widget.kind,
              ...rect,
              label: widget.label ?? "",
              opts: normalizeOpts(widget.kind, widget.opts),
            };
          }),
        )
      : migrateFromSpan(rawWidgets);
    return {
      title: page.title ?? "Страница",
      widgets,
    };
  });
  return {
    city: layout.city ?? "Москва",
    theme: normalizeTheme(layout.theme),
    chrome: normalizeChrome(layout.chrome),
    pages: pages.length ? pages : defaultLayout().pages,
  };
}

export function isWidgetKind(value: string): value is WidgetKind {
  return WIDGETS.some((item) => item.kind === value);
}

export type GlassCell = {
  index: number;
  x: number;
  y: number;
  w: number;
  h: number;
  /** Ширина в ячейках сетки */
  gw: number;
  /** Высота в ячейках сетки */
  gh: number;
};

export type Density = "xs" | "sm" | "md" | "lg" | "xl";

export function densityOf(gw: number, gh: number): Density {
  if (gw <= 1 && gh <= 1) return "xs";
  if (gw === 4 && gh >= 2) return "xl";
  if (gw === 4 && gh === 1) return "lg";
  if (gw >= 2 && gh >= 2) return "md";
  return "sm";
}

/** Какие зоны карточки показывать — скрытие снизу вверх при нехватке места. */
export type CardZones = {
  label: boolean;
  meta: boolean;
  bar: boolean;
  caption: boolean;
  split: boolean;
};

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

export type GridMetrics = {
  maxRow: number;
  rowH: number[];
  rowY: number[];
};

/** Единая геометрия рядов для pack / overlay / hit-test. */
export function gridMetrics(header: boolean, maxRowInput: number): GridMetrics {
  const maxRow = Math.max(1, Math.min(MAX_GRID_ROWS, maxRowInput));
  const gap = GRID_GAP;
  const budget = glassBudget(header);
  let unit = Math.floor((budget - (maxRow - 1) * gap) / maxRow);
  if (unit < 56) unit = 56;
  let used = maxRow * unit + (maxRow - 1) * gap;
  let extra = budget - used;
  const rowH = Array.from({ length: maxRow }, () => unit);
  if (extra > 0) {
    let cursor = 0;
    while (extra > 0) {
      rowH[cursor % maxRow] += 1;
      cursor += 1;
      extra -= 1;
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
export function hitGridCell(localX: number, localY: number, header: boolean, maxRow = MAX_GRID_ROWS): { col: number; row: number } {
  const metrics = gridMetrics(header, maxRow);
  const col = clampGrid(Math.floor((localX - GRID_X) / (GRID_CELL_W + GRID_GAP)), 0, GRID_COLS - 1);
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
