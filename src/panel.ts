export const WIDGETS = [
  { kind: "clock", label: "Время", hint: "крупные часы" },
  { kind: "date", label: "Дата", hint: "число и день" },
  { kind: "weather", label: "Погода", hint: "город, температура" },
  { kind: "cpu", label: "Процессор", hint: "загрузка" },
  { kind: "gpu", label: "Видеокарта", hint: "загрузка" },
  { kind: "ram", label: "Память", hint: "полоса" },
  { kind: "vram", label: "Видеопамять", hint: "полоса" },
  { kind: "disk", label: "Диски", hint: "сколько занято" },
  { kind: "cores", label: "Ядра", hint: "сетка" },
  { kind: "uptime", label: "Аптайм", hint: "сколько включён" },
  { kind: "host", label: "Компьютер", hint: "имя машины" },
  { kind: "cursor", label: "Лимит Cursor", hint: "период, Auto, API" },
  { kind: "grok", label: "Лимит Grok", hint: "недельный процент" },
  { kind: "text", label: "Надпись", hint: "свой текст" },
  { kind: "board", label: "Плата", hint: "температура и память" },
] as const;

export type WidgetKind = (typeof WIDGETS)[number]["kind"];
export type WidgetSpan = "full" | "half";

export type PanelWidget = {
  kind: WidgetKind;
  span: WidgetSpan;
  label: string;
};

export type PanelColumns = 1 | 2;
export type PanelFont = "compact" | "plain" | "display";

export type PanelTheme = {
  font: PanelFont;
  ink: string;
  bg: string;
  card: string;
  accent: string;
};

export type PanelPage = {
  title: string;
  columns: PanelColumns;
  widgets: PanelWidget[];
};

export type PanelLayout = {
  city: string;
  theme: PanelTheme;
  pages: PanelPage[];
};

export type PanelLive = {
  temp: number | null;
  condition: string;
  place: string;
  humidity: number | null;
  diskUsed: number;
  diskTotal: number;
  host: string;
  linked: boolean;
  /** data-url JPEG с платы (лаг UART ~15–20 с на кадр 400×240) */
  frameJpeg?: string | null;
  frameW?: number | null;
  frameH?: number | null;
  frameAgeMs?: number | null;
  frameErr?: string | null;
};

export function widgetMeta(kind: WidgetKind) {
  return WIDGETS.find((item) => item.kind === kind) ?? WIDGETS[0];
}

export function defaultSpan(kind: WidgetKind): WidgetSpan {
  if (kind === "date" || kind === "cpu" || kind === "gpu" || kind === "ram" || kind === "vram" || kind === "disk" || kind === "uptime" || kind === "host" || kind === "board") {
    return "half";
  }
  return "full";
}

export const FONTS = [
  { id: "compact", label: "Плотный", sample: 18 },
  { id: "plain", label: "Обычный", sample: 26 },
  { id: "display", label: "Крупный", sample: 34 },
] as const;

export const PALETTES = [
  { id: "night", label: "Ночь", ink: "F4F4F5", bg: "09090B", card: "101012", accent: "D5DDD0" },
  { id: "paper", label: "Бумага", ink: "1C1917", bg: "F4F1EA", card: "FFFDF8", accent: "9A3412" },
  { id: "amber", label: "Янтарь", ink: "F6E7C1", bg: "140E08", card: "1C140C", accent: "E8A317" },
  { id: "sea", label: "Море", ink: "E7F2F6", bg: "071018", card: "0C1822", accent: "7EC8C3" },
  { id: "forest", label: "Лес", ink: "E7F0E4", bg: "0C100E", card: "141A16", accent: "8FBF7A" },
] as const;

export const CATEGORIES = [
  { id: "time", label: "Время", kinds: ["clock", "date", "uptime"] },
  { id: "place", label: "Место", kinds: ["weather"] },
  { id: "load", label: "Нагрузка", kinds: ["cpu", "gpu", "ram", "vram", "cores"] },
  { id: "machine", label: "Машина", kinds: ["disk", "host", "board"] },
  { id: "limits", label: "Лимиты", kinds: ["cursor", "grok"] },
  { id: "own", label: "Своё", kinds: ["text"] },
] as const;

export function defaultTheme(): PanelTheme {
  const night = PALETTES[0];
  return { font: "plain", ink: night.ink, bg: night.bg, card: night.card, accent: night.accent };
}

export function defaultLayout(): PanelLayout {
  return {
    city: "Москва",
    theme: defaultTheme(),
    pages: [
      {
        title: "Время",
        columns: 2,
        widgets: [
          { kind: "clock", span: "full", label: "" },
          { kind: "date", span: "half", label: "" },
          { kind: "weather", span: "half", label: "" },
        ],
      },
      {
        title: "Нагрузка",
        columns: 2,
        widgets: [
          { kind: "cpu", span: "half", label: "" },
          { kind: "gpu", span: "half", label: "" },
          { kind: "ram", span: "half", label: "" },
          { kind: "disk", span: "half", label: "" },
        ],
      },
      {
        title: "Лимиты",
        columns: 1,
        widgets: [
          { kind: "cursor", span: "full", label: "" },
          { kind: "grok", span: "full", label: "" },
        ],
      },
      { title: "Ядра", columns: 1, widgets: [{ kind: "cores", span: "full", label: "" }] },
    ],
  };
}

export function isPanelFont(value: string): value is PanelFont {
  return FONTS.some((item) => item.id === value);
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

export function fontScale(font: PanelFont) {
  if (font === "compact") return 0.84;
  if (font === "display") return 1.18;
  return 1;
}

export function columnsOf(page: PanelPage): PanelColumns {
  return page.columns === 1 ? 1 : 2;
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

export function withTheme(layout: PanelLayout): PanelLayout {
  return {
    city: layout.city ?? "Москва",
    theme: normalizeTheme(layout.theme),
    pages: (layout.pages ?? []).map((page) => ({
      title: page.title ?? "Страница",
      columns: page.columns === 1 ? 1 : 2,
      widgets: page.widgets ?? [],
    })),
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
};

function glassPrefer(kind: WidgetKind) {
  if (kind === "clock" || kind === "cores") return 220;
  if (kind === "cpu" || kind === "gpu" || kind === "cursor" || kind === "grok" || kind === "weather") return 168;
  if (kind === "ram" || kind === "vram" || kind === "disk") return 124;
  return 96;
}

export function packGlass(widgets: PanelWidget[]): GlassCell[] {
  const rows: { a: number; b: number; h: number }[] = [];
  let index = 0;
  while (index < widgets.length && rows.length < 6) {
    const pair = widgets[index].span === "half" && widgets[index + 1]?.span === "half";
    const ha = glassPrefer(widgets[index].kind);
    const hb = pair ? glassPrefer(widgets[index + 1].kind) : ha;
    rows.push({ a: index, b: pair ? index + 1 : -1, h: Math.max(ha, hb) });
    index += pair ? 2 : 1;
  }
  if (rows.length === 0) return [];
  const gap = 8;
  let sum = (rows.length - 1) * gap;
  for (const row of rows) sum += row.h;
  let extra = 422 - sum;
  if (extra > 0) {
    let best = 0;
    rows.forEach((row, rowIndex) => {
      if (row.h > rows[best].h) best = rowIndex;
    });
    rows[best].h += extra;
  } else {
    let over = -extra;
    while (over > 0) {
      let best = 0;
      rows.forEach((row, rowIndex) => {
        if (row.h > rows[best].h) best = rowIndex;
      });
      if (rows[best].h <= 72) break;
      rows[best].h -= 1;
      over -= 1;
    }
  }
  const cells: GlassCell[] = [];
  let y = 46;
  for (const row of rows) {
    if (row.b < 0) cells.push({ index: row.a, x: 12, y, w: 776, h: row.h });
    else {
      cells.push({ index: row.a, x: 12, y, w: 382, h: row.h });
      cells.push({ index: row.b, x: 406, y, w: 382, h: row.h });
    }
    y += row.h + gap;
  }
  return cells;
}
