import { isDigitFace, isWidgetKind } from "./catalog";
import {
  clampFontSize,
  defaultOpts,
  defaultSize,
  findSlot,
  fitsOnGrid,
  makeWidget,
  MAX_GRID_ROWS,
  MAX_WIDGETS,
  normalizeRect,
} from "./grid";
import { defaultTheme, normalizeTheme } from "./theme";
import type { PanelChrome, PanelLayout, PanelTheme, PanelWidget, WidgetKind, WidgetOpts } from "./types";

export function defaultChrome(): PanelChrome {
  return { header: true, title: true, dots: true, clock: true };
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
    shape:
      opts.shape === "donut" || opts.shape === "value"
        ? opts.shape
        : opts.bar === false
          ? "value"
          : "bar",
    font: opts.font && isDigitFace(opts.font) ? opts.font : "inherit",
    fontSize: clampFontSize(opts.fontSize),
    pe: opts.pe ?? true,
  };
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

/**
 * Миграция старого half/full → col/row/w/h.
 * Сохраняет порядок пар half+half в одном ряду.
 */
export function migrateFromSpan(
  items: Array<{
    kind: WidgetKind;
    span?: string;
    label?: string;
    opts?: Partial<WidgetOpts>;
    col?: number;
    row?: number;
    w?: number;
    h?: number;
  }>,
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
    const pair =
      span === "half" && next && (next.span === "half" || (next.w == null && next.span !== "full"));
    if (span === "full" || !pair) {
      const size = span === "half" ? { w: 2, h: defaultSize(item.kind).h } : defaultSize(item.kind);
      const h = Math.min(size.h, MAX_GRID_ROWS - row);
      out.push({
        kind: item.kind,
        col: 0,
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

export function defaultLayout(): PanelLayout {
  return {
    city: "",
    weatherLang: "ru",
    prayerMethod: 14,
    prayerSchool: 1,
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

export function withTheme(
  layout:
    | PanelLayout
    | {
        city?: string;
        weatherLang?: string;
        prayerMethod?: number;
        prayerSchool?: number;
        theme?: Partial<PanelTheme>;
        chrome?: Partial<PanelChrome>;
        pages?: RawPage[];
      },
): PanelLayout {
  const pages = (layout.pages ?? []).map((page) => {
    const rawWidgets = (page.widgets ?? []).filter(
      (widget): widget is RawWidget & { kind: WidgetKind } =>
        Boolean(widget) && isWidgetKind(widget.kind),
    );
    const hasGrid = rawWidgets.some(
      (widget) =>
        widget.col != null && widget.row != null && widget.w != null && widget.h != null,
    );
    const widgets = hasGrid
      ? resolveOverlaps(
          rawWidgets.slice(0, MAX_WIDGETS).map((widget) => {
            const size = defaultSize(widget.kind);
            const rect = normalizeRect(
              widget.col ?? 0,
              widget.row ?? 0,
              widget.w ?? size.w,
              widget.h ?? size.h,
            );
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
    city: layout.city ?? "",
    weatherLang: layout.weatherLang ?? "ru",
    prayerMethod: typeof layout.prayerMethod === "number" ? layout.prayerMethod : 14,
    prayerSchool: typeof layout.prayerSchool === "number" ? layout.prayerSchool : 1,
    theme: normalizeTheme(layout.theme),
    chrome: normalizeChrome(layout.chrome),
    pages: pages.length ? pages : defaultLayout().pages,
  };
}
