import {
  isScreenAnchor,
  type DockPrefs,
  type FeatureId,
  type PrayerPrefs,
  type WeatherPrefs,
  type ShellAnchor,
  type ShellBlock,
  type ShellBlockKind,
  type ShellBlockPlacement,
  type ShellBlockSettings,
  type ShellInlineContainer,
  type ShellLayout,
  type ShellLoadMetricId,
  type ShellSide,
  type ShellSideAlign,
  type ShellToolsPanel,
  type ShellVisibility,
  type StartMenuPrefs,
} from "@shared/model/types";
import { edgeIsSide } from "./model";

export type ShellRect = {
  x: number;
  y: number;
  w: number;
  h: number;
};

export type ShellBlockMeta = {
  kind: ShellBlockKind;
  label: string;
  shortLabel: string;
  description: string;
  category: "feature" | "system";
  featureId?: FeatureId;
  allowInline: boolean;
  allowStandalone: boolean;
  allowStartMenuVisibility: boolean;
  resizable: boolean;
  defaultSize: { w: number; h: number };
  minSize: { w: number; h: number };
  maxSize: { w: number; h: number };
  defaultVisibility: ShellVisibility;
  defaultContainer: ShellInlineContainer;
  defaultSettings: ShellBlockSettings;
};

export const ALL_LOAD_METRICS: readonly ShellLoadMetricId[] = [
  "cpu",
  "ram",
  "disk",
  "net",
  "gpu",
];

export const SHELL_BLOCK_CATALOG: Record<ShellBlockKind, ShellBlockMeta> = {
  sensors: {
    kind: "sensors",
    label: "Нагрузка ПК",
    shortLabel: "Нагрузка",
    description: "CPU, RAM, диск, сеть и GPU с мини-графиками.",
    category: "feature",
    featureId: "sensors",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: true,
    defaultSize: { w: 410, h: 52 },
    minSize: { w: 120, h: 36 },
    maxSize: { w: 2400, h: 2000 },
    defaultVisibility: "toolbar",
    defaultContainer: "tools",
    defaultSettings: {
      metrics: ["cpu", "ram", "disk", "net", "gpu"],
      showSparklines: true,
      showSubline: true,
      compact: false,
      cardLayout: "columns",
    },
  },
  prayer: {
    kind: "prayer",
    label: "Время намаза",
    shortLabel: "Намаз",
    description: "Следующий намаз, обратный отсчёт и расписание по клику.",
    category: "feature",
    featureId: "prayer",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: true,
    defaultSize: { w: 124, h: 52 },
    minSize: { w: 72, h: 36 },
    maxSize: { w: 2400, h: 2000 },
    defaultVisibility: "toolbar",
    defaultContainer: "tools",
    defaultSettings: {
      showIcon: true,
      showName: false,
      showRemaining: false,
    },
  },
  weather: {
    kind: "weather",
    label: "Погода",
    shortLabel: "Погода",
    description: "Температура, УФ-индекс, вероятность дождя и прогноз на неделю.",
    category: "feature",
    featureId: "weather",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: true,
    defaultSize: { w: 112, h: 52 },
    minSize: { w: 68, h: 36 },
    maxSize: { w: 2400, h: 2000 },
    defaultVisibility: "toolbar",
    defaultContainer: "tools",
    defaultSettings: {
      showIcon: true,
      showRainChance: false,
      showCity: false,
      showUv: true,
      showHourly: true,
      showWeekly: true,
    },
  },
  ups: {
    kind: "ups",
    label: "ИБП",
    shortLabel: "ИБП",
    description: "Заряд батареи и состояние питания от сети.",
    category: "feature",
    featureId: "ups",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: true,
    defaultSize: { w: 96, h: 52 },
    minSize: { w: 64, h: 36 },
    maxSize: { w: 2400, h: 2000 },
    defaultVisibility: "toolbar",
    defaultContainer: "tools",
    defaultSettings: {
      showIcon: true,
      showPercent: true,
      showLoad: false,
    },
  },
  phone: {
    kind: "phone",
    label: "Телефон",
    shortLabel: "Телефон",
    description: "Карточка смартфона с зарядом, действиями и галереей.",
    category: "feature",
    featureId: "phone",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: true,
    defaultSize: { w: 310, h: 526 },
    minSize: { w: 220, h: 180 },
    maxSize: { w: 2400, h: 2000 },
    defaultVisibility: "start-menu",
    defaultContainer: "tools",
    defaultSettings: {
      showActions: true,
      showMedia: true,
    },
  },
  media: {
    kind: "media",
    label: "Медиа",
    shortLabel: "Медиа",
    description: "Мини-плеер с обложкой, перемоткой и громкостью.",
    category: "feature",
    featureId: "media",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: true,
    defaultSize: { w: 310, h: 260 },
    minSize: { w: 200, h: 52 },
    maxSize: { w: 2400, h: 2000 },
    defaultVisibility: "start-menu",
    defaultContainer: "tools",
    defaultSettings: {
      showCover: true,
      showProgress: true,
      showVolume: true,
    },
  },
  "start-btn": {
    kind: "start-btn",
    label: "Кнопка «Пуск»",
    shortLabel: "Пуск",
    description: "Кнопка открытия меню «Пуск».",
    category: "system",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: false,
    resizable: false,
    defaultSize: { w: 52, h: 52 },
    minSize: { w: 36, h: 36 },
    maxSize: { w: 96, h: 96 },
    defaultVisibility: "toolbar",
    defaultContainer: "apps",
    defaultSettings: {},
  },
  "search-btn": {
    kind: "search-btn",
    label: "Поиск",
    shortLabel: "Поиск",
    description: "Кнопка быстрого поиска по приложениям и файлам.",
    category: "system",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: false,
    defaultSize: { w: 52, h: 52 },
    minSize: { w: 36, h: 36 },
    maxSize: { w: 120, h: 96 },
    defaultVisibility: "toolbar",
    defaultContainer: "apps",
    defaultSettings: {},
  },
  apps: {
    kind: "apps",
    label: "Приложения",
    shortLabel: "Приложения",
    description: "Список закреплённых и открытых окон.",
    category: "system",
    allowInline: true,
    allowStandalone: false,
    allowStartMenuVisibility: false,
    resizable: false,
    defaultSize: { w: 360, h: 52 },
    minSize: { w: 120, h: 36 },
    maxSize: { w: 1400, h: 120 },
    defaultVisibility: "toolbar",
    defaultContainer: "apps",
    defaultSettings: {},
  },
  tray: {
    kind: "tray",
    label: "Системный трей",
    shortLabel: "Трей",
    description: "Значки фоновых программ и шеврон скрытых иконок.",
    category: "system",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: false,
    defaultSize: { w: 96, h: 52 },
    minSize: { w: 48, h: 36 },
    maxSize: { w: 360, h: 120 },
    defaultVisibility: "toolbar",
    defaultContainer: "tools",
    defaultSettings: {
      showHiddenInline: false,
    },
  },
  lang: {
    kind: "lang",
    label: "Раскладка",
    shortLabel: "Язык",
    description: "Текущая раскладка клавиатуры и переключение по клику.",
    category: "system",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: false,
    defaultSize: { w: 56, h: 52 },
    minSize: { w: 40, h: 36 },
    maxSize: { w: 120, h: 96 },
    defaultVisibility: "toolbar",
    defaultContainer: "tools",
    defaultSettings: {},
  },
  mic: {
    kind: "mic",
    label: "Микрофон",
    shortLabel: "Микрофон",
    description: "Быстрое включение и выключение микрофона.",
    category: "system",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: false,
    defaultSize: { w: 44, h: 52 },
    minSize: { w: 36, h: 36 },
    maxSize: { w: 96, h: 96 },
    defaultVisibility: "toolbar",
    defaultContainer: "tools",
    defaultSettings: {},
  },
  quick: {
    kind: "quick",
    label: "Сеть и звук",
    shortLabel: "Сеть/Звук",
    description: "Индикаторы Wi‑Fi и громкости с быстрой панелью.",
    category: "system",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: false,
    defaultSize: { w: 72, h: 52 },
    minSize: { w: 44, h: 36 },
    maxSize: { w: 140, h: 96 },
    defaultVisibility: "toolbar",
    defaultContainer: "tools",
    defaultSettings: {
      showNetwork: true,
      showVolume: true,
    },
  },
  clock: {
    kind: "clock",
    label: "Часы и дата",
    shortLabel: "Часы",
    description: "Время, дата и календарь с уведомлениями по клику.",
    category: "system",
    allowInline: true,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: true,
    defaultSize: { w: 108, h: 52 },
    minSize: { w: 68, h: 36 },
    maxSize: { w: 2400, h: 2000 },
    defaultVisibility: "toolbar",
    defaultContainer: "tools",
    defaultSettings: {
      hour24: false,
      seconds: false,
      date: true,
    },
  },
  calendar: {
    kind: "calendar",
    label: "Календарь",
    shortLabel: "Календарь",
    description: "Виджет календаря с живыми часами, переключением месяцев и выделением дат.",
    category: "system",
    allowInline: false,
    allowStandalone: true,
    allowStartMenuVisibility: true,
    resizable: true,
    defaultSize: { w: 300, h: 320 },
    minSize: { w: 236, h: 248 },
    maxSize: { w: 420, h: 480 },
    defaultVisibility: "start-menu",
    defaultContainer: "tools",
    defaultSettings: {
      showClock: true,
      hour24: true,
      seconds: false,
      showTodayButton: true,
      compact: false,
    },
  },
};

export const SHELL_BLOCK_KINDS = Object.keys(SHELL_BLOCK_CATALOG) as ShellBlockKind[];

export function isShellBlockKind(value: unknown): value is ShellBlockKind {
  return typeof value === "string" && value in SHELL_BLOCK_CATALOG;
}

function clampNum(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, Math.round(value)));
}

function clampSide(value: unknown, fallback: ShellSide = "left"): ShellSide {
  return value === "left" || value === "right" || value === "top" || value === "bottom"
    ? value
    : fallback;
}

function clampAlign(value: unknown, fallback: ShellSideAlign = "center"): ShellSideAlign {
  return value === "start" || value === "center" || value === "end" ? value : fallback;
}

export function sanitizeBlockSettings(
  kind: ShellBlockKind,
  raw?: Partial<ShellBlockSettings> | null,
): ShellBlockSettings {
  const defaults = SHELL_BLOCK_CATALOG[kind].defaultSettings;
  const s = raw ?? {};
  const withCommon = (res: ShellBlockSettings): ShellBlockSettings =>
    s.mergeNotch ? { ...res, mergeNotch: true } : res;
  switch (kind) {
    case "sensors": {
      const rawMetrics = Array.isArray(s.metrics)
        ? s.metrics.filter((m): m is ShellLoadMetricId =>
            ALL_LOAD_METRICS.includes(m as ShellLoadMetricId),
          )
        : [];
      const dedup = Array.from(new Set(rawMetrics));
      return withCommon({
        metrics: dedup.length > 0 ? dedup : [...(defaults.metrics ?? ALL_LOAD_METRICS)],
        showSparklines: s.showSparklines !== false,
        showSubline: s.showSubline !== false,
        compact: Boolean(s.compact),
        cardLayout: s.cardLayout === "rows" ? "rows" : "columns",
      });
    }
    case "prayer":
      return withCommon({
        showIcon: s.showIcon !== false,
        showName: Boolean(s.showName),
        showRemaining: Boolean(s.showRemaining),
      });
    case "weather":
      return withCommon({
        showIcon: s.showIcon !== false,
        showRainChance: Boolean(s.showRainChance),
        showCity: Boolean(s.showCity),
        showUv: s.showUv !== false,
        showHourly: s.showHourly !== false,
        showWeekly: s.showWeekly !== false,
      });
    case "ups":
      return withCommon({
        showIcon: s.showIcon !== false,
        showPercent: s.showPercent !== false,
        showLoad: Boolean(s.showLoad),
      });
    case "phone":
      return withCommon({
        showActions: s.showActions !== false,
        showMedia: s.showMedia !== false,
      });
    case "media":
      return withCommon({
        showCover: s.showCover !== false,
        showProgress: s.showProgress !== false,
        showVolume: s.showVolume !== false,
      });
    case "clock":
      return withCommon({
        hour24: Boolean(s.hour24),
        seconds: Boolean(s.seconds),
        date: s.date !== false,
      });
    case "calendar":
      return withCommon({
        showClock: s.showClock !== false,
        hour24: s.hour24 !== false,
        seconds: Boolean(s.seconds),
        showTodayButton: s.showTodayButton !== false,
        compact: Boolean(s.compact),
      });
    case "quick":
      return withCommon({
        showNetwork: s.showNetwork !== false,
        showVolume: s.showVolume !== false,
      });
    case "tray":
      return withCommon({
        showHiddenInline: Boolean(s.showHiddenInline),
      });
    default:
      return withCommon({});
  }
}

export function buildLegacyShellLayout(
  dock: DockPrefs,
  startMenu: StartMenuPrefs,
  prayer?: Pick<PrayerPrefs, "showInToolbar" | "toolbarShowCountdown"> | null,
  weather?: Pick<WeatherPrefs, "showInToolbar"> | null,
): ShellLayout {
  const side = edgeIsSide(dock.appsEdge);
  const sensorsSide: ShellSide = side
    ? dock.toolsPlace === "above"
      ? "bottom"
      : "top"
    : dock.toolsPlace === "left"
      ? "right"
      : "left";

  const blocks: ShellBlock[] = [
    {
      id: "start-btn",
      kind: "start-btn",
      enabled: dock.start,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "apps", order: 0 },
      settings: {},
    },
    {
      id: "search-btn",
      kind: "search-btn",
      enabled: dock.search,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "apps", order: 1 },
      settings: {},
    },
    {
      id: "apps",
      kind: "apps",
      enabled: true,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "apps", order: 2 },
      settings: {},
    },
    {
      id: "tray",
      kind: "tray",
      enabled: dock.tray,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "tools", order: 0 },
      settings: { showHiddenInline: dock.trayHidden },
    },
    {
      id: "lang",
      kind: "lang",
      enabled: dock.lang,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "tools", order: 1 },
      settings: {},
    },
    {
      id: "mic",
      kind: "mic",
      enabled: dock.volume,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "tools", order: 2 },
      settings: {},
    },
    {
      id: "quick",
      kind: "quick",
      enabled: dock.network || dock.volume,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "tools", order: 3 },
      settings: { showNetwork: dock.network, showVolume: dock.volume },
    },
    {
      id: "prayer",
      kind: "prayer",
      enabled: prayer ? prayer.showInToolbar : true,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "tools", order: 4 },
      settings: {
        showIcon: true,
        showName: false,
        showRemaining: Boolean(prayer?.toolbarShowCountdown),
      },
    },
    {
      id: "weather",
      kind: "weather",
      enabled: weather ? weather.showInToolbar : true,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "tools", order: 4.5 },
      settings: {
        showIcon: true,
        showRainChance: false,
        showCity: false,
        showUv: true,
        showHourly: true,
        showWeekly: true,
      },
    },
    {
      id: "ups",
      kind: "ups",
      enabled: dock.ups,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "tools", order: 5 },
      settings: { showIcon: true, showPercent: true, showLoad: false },
    },
    {
      id: "clock",
      kind: "clock",
      enabled: true,
      whenVisible: "toolbar",
      placement: { mode: "inline", container: "tools", order: 6 },
      settings: {
        hour24: dock.hour24,
        seconds: dock.seconds,
        date: dock.date,
      },
    },
    {
      id: "sensors",
      kind: "sensors",
      enabled: dock.sensors,
      whenVisible: "toolbar",
      placement: {
        mode: "standalone",
        anchor: {
          target: "apps",
          side: sensorsSide,
          align: "center",
          gap: 10,
          offset: 0,
        },
        width: 410,
        height: dock.height,
        autoSize: true,
      },
      settings: sanitizeBlockSettings("sensors"),
    },
    {
      id: "media",
      kind: "media",
      enabled: startMenu.showMedia,
      whenVisible: "start-menu",
      placement: {
        mode: "standalone",
        anchor: {
          target: "start-menu",
          side: "left",
          align: "end",
          gap: 12,
          offset: 0,
        },
        width: 310,
        height: 260,
        autoSize: true,
      },
      settings: sanitizeBlockSettings("media"),
    },
    {
      id: "phone",
      kind: "phone",
      enabled: startMenu.showPhone,
      whenVisible: "start-menu",
      placement: {
        mode: "standalone",
        anchor: {
          target: "start-menu",
          side: "right",
          align: "end",
          gap: 12,
          offset: 0,
        },
        width: 310,
        height: startMenu.height,
        autoSize: false,
      },
      settings: sanitizeBlockSettings("phone"),
    },
    {
      id: "calendar",
      kind: "calendar",
      enabled: startMenu.showCalendar,
      whenVisible: "start-menu",
      placement: {
        mode: "standalone",
        anchor: {
          target: "start-menu",
          side: "right",
          align: "start",
          gap: 12,
          offset: 0,
        },
        width: 300,
        height: 320,
        autoSize: false,
      },
      settings: sanitizeBlockSettings("calendar"),
    },
  ];

  return { version: 1, blocks };
}

function sanitizeAnchor(raw: unknown, fallbackTarget = "apps"): ShellAnchor {
  if (!raw || typeof raw !== "object") {
    return { target: fallbackTarget, side: "left", align: "center", gap: 10, offset: 0 };
  }
  const a = raw as Record<string, unknown>;
  if (a.target === "screen") {
    const edge =
      a.edge === "left" || a.edge === "right" || a.edge === "top" || a.edge === "bottom"
        ? a.edge
        : "free";
    return {
      target: "screen",
      edge,
      x: clampNum(Number(a.x ?? 40), -4000, 8000),
      y: clampNum(Number(a.y ?? 40), -4000, 8000),
    };
  }
  const target = typeof a.target === "string" && a.target.trim() ? a.target.trim() : fallbackTarget;
  return {
    target,
    side: clampSide(a.side, "left"),
    align: clampAlign(a.align, "center"),
    gap: clampNum(Number(a.gap ?? 10), 0, 120),
    offset: clampNum(Number(a.offset ?? 0), -1200, 1200),
  };
}

function sanitizePlacement(
  kind: ShellBlockKind,
  raw: unknown,
  fallbackOrder: number,
): ShellBlockPlacement {
  const meta = SHELL_BLOCK_CATALOG[kind];
  const p = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const wantsStandalone = p.mode === "standalone";

  if ((!wantsStandalone && meta.allowInline) || !meta.allowStandalone) {
    const container: ShellInlineContainer =
      p.container === "apps" || p.container === "tools" ? p.container : meta.defaultContainer;
    return {
      mode: "inline",
      container: kind === "apps" ? "apps" : container,
      order: clampNum(Number(p.order ?? fallbackOrder), 0, 999),
    };
  }

  return {
    mode: "standalone",
    anchor: sanitizeAnchor(p.anchor, meta.defaultVisibility === "start-menu" ? "start-menu" : "apps"),
    width: clampNum(Number(p.width ?? meta.defaultSize.w), meta.minSize.w, meta.maxSize.w),
    height: clampNum(Number(p.height ?? meta.defaultSize.h), meta.minSize.h, meta.maxSize.h),
    autoSize: Boolean(p.autoSize),
  };
}

export function defaultToolsPanel(dock: DockPrefs): ShellToolsPanel {
  const side = edgeIsSide(dock.appsEdge);
  const anchorSide: ShellSide = side
    ? dock.toolsPlace === "above"
      ? "top"
      : "bottom"
    : dock.toolsPlace === "left"
      ? "left"
      : "right";
  return {
    anchor: {
      target: "apps",
      side: anchorSide,
      align: "center",
      gap: 8,
      offset: 0,
    },
    mergeNotch: false,
  };
}

function sanitizeToolsPanel(raw: unknown): ShellToolsPanel | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const tp = raw as Record<string, unknown>;
  let anchor = sanitizeAnchor(tp.anchor, "apps");
  if (!isScreenAnchor(anchor) && anchor.target === "tools") {
    anchor = { ...anchor, target: "apps" };
  }
  return tp.mergeNotch ? { anchor, mergeNotch: true } : { anchor };
}

export function clampShellLayout(
  raw: Partial<ShellLayout> | null | undefined,
  dock: DockPrefs,
  startMenu: StartMenuPrefs,
  prayer?: Pick<PrayerPrefs, "showInToolbar" | "toolbarShowCountdown"> | null,
): ShellLayout {
  const legacy = buildLegacyShellLayout(dock, startMenu, prayer);
  if (!raw || !Array.isArray(raw.blocks) || raw.blocks.length === 0) {
    return legacy;
  }

  const seenIds = new Set<string>();
  const seenKinds = new Set<ShellBlockKind>();
  const blocks: ShellBlock[] = [];

  for (let i = 0; i < raw.blocks.length; i += 1) {
    const item = raw.blocks[i];
    if (!item || typeof item !== "object" || !isShellBlockKind(item.kind)) continue;
    const meta = SHELL_BLOCK_CATALOG[item.kind];
    const id =
      typeof item.id === "string" && item.id.trim() && !seenIds.has(item.id.trim())
        ? item.id.trim()
        : !seenIds.has(item.kind)
          ? item.kind
          : `${item.kind}-${i}`;
    seenIds.add(id);
    seenKinds.add(item.kind);

    const whenVisible: ShellVisibility =
      item.whenVisible === "start-menu" && meta.allowStartMenuVisibility
        ? "start-menu"
        : "toolbar";

    blocks.push({
      id,
      kind: item.kind,
      enabled: item.kind === "apps" ? true : Boolean(item.enabled),
      whenVisible,
      placement: sanitizePlacement(item.kind, item.placement, i),
      settings: sanitizeBlockSettings(item.kind, item.settings),
    });
  }

  // Ensure every built-in kind exists in the catalog list (missing ones appended disabled or legacy)
  for (const fallback of legacy.blocks) {
    if (!seenKinds.has(fallback.kind)) {
      blocks.push({ ...fallback, enabled: fallback.kind === "apps" ? true : false });
    }
  }

  const toolsPanel = sanitizeToolsPanel(raw.toolsPanel);
  return toolsPanel ? { version: 1, blocks, toolsPanel } : { version: 1, blocks };
}

/**
 * Synchronizes legacy booleans on DockPrefs / StartMenuPrefs / PrayerPrefs from ShellLayout
 * so older consumers remain consistent.
 */
export function syncLegacyFromShellLayout(
  layout: ShellLayout,
  dock: DockPrefs,
  startMenu: StartMenuPrefs,
): {
  dock: DockPrefs;
  startMenu: StartMenuPrefs;
  prayerShowInToolbar: boolean;
  weatherShowInToolbar: boolean;
} {
  const byKind = (kind: ShellBlockKind) =>
    layout.blocks.find((b) => b.kind === kind && b.enabled) ??
    layout.blocks.find((b) => b.kind === kind);
  const startBtn = byKind("start-btn");
  const searchBtn = byKind("search-btn");
  const tray = byKind("tray");
  const lang = byKind("lang");
  const mic = byKind("mic");
  const quick = byKind("quick");
  const clock = byKind("clock");
  const sensors = byKind("sensors");
  const ups = byKind("ups");
  const prayer = byKind("prayer");
  const weather = byKind("weather");
  const phone = byKind("phone");
  const media = byKind("media");
  const calendar = byKind("calendar");

  let nextToolsPlace = dock.toolsPlace;
  if (
    layout.toolsPanel &&
    !isScreenAnchor(layout.toolsPanel.anchor) &&
    layout.toolsPanel.anchor.target === "apps"
  ) {
    const isSide = edgeIsSide(dock.appsEdge);
    const s = layout.toolsPanel.anchor.side;
    if (isSide && (s === "top" || s === "bottom")) {
      nextToolsPlace = s === "top" ? "above" : "below";
    } else if (!isSide && (s === "left" || s === "right")) {
      nextToolsPlace = s;
    }
  }

  const nextDock: DockPrefs = {
    ...dock,
    toolsPlace: nextToolsPlace,
    start: startBtn ? startBtn.enabled : dock.start,
    search: searchBtn ? searchBtn.enabled : dock.search,
    tray: tray ? tray.enabled : dock.tray,
    trayHidden: tray ? Boolean(tray.settings.showHiddenInline) : dock.trayHidden,
    lang: lang ? lang.enabled : dock.lang,
    network: quick ? quick.enabled && quick.settings.showNetwork !== false : dock.network,
    volume:
      (quick ? quick.enabled && quick.settings.showVolume !== false : dock.volume) ||
      Boolean(mic?.enabled),
    hour24: clock ? Boolean(clock.settings.hour24) : dock.hour24,
    seconds: clock ? Boolean(clock.settings.seconds) : dock.seconds,
    date: clock ? clock.settings.date !== false : dock.date,
    sensors: sensors ? sensors.enabled : dock.sensors,
    ups: ups ? ups.enabled : dock.ups,
  };

  const nextStartMenu: StartMenuPrefs = {
    ...startMenu,
    showPhone: phone ? phone.enabled : startMenu.showPhone,
    showMedia: media ? media.enabled : startMenu.showMedia,
    showCalendar: calendar ? calendar.enabled : startMenu.showCalendar,
  };

  return {
    dock: nextDock,
    startMenu: nextStartMenu,
    prayerShowInToolbar: prayer ? prayer.enabled : true,
    weatherShowInToolbar: weather ? weather.enabled : true,
  };
}

export function inlineBlocksFor(
  layout: ShellLayout,
  container: ShellInlineContainer,
  options?: { startMenuOpen?: boolean; showAll?: boolean },
): ShellBlock[] {
  const startOpen = Boolean(options?.startMenuOpen);
  const showAll = Boolean(options?.showAll);
  return layout.blocks
    .filter((b) => {
      if (!b.enabled) return false;
      if (b.placement.mode !== "inline" || b.placement.container !== container) return false;
      if (showAll) return true;
      return b.whenVisible === "toolbar" || (b.whenVisible === "start-menu" && startOpen);
    })
    .sort((a, b) => {
      const oa = a.placement.mode === "inline" ? a.placement.order : 0;
      const ob = b.placement.mode === "inline" ? b.placement.order : 0;
      return oa - ob;
    });
}

export function standaloneBlocksFor(
  layout: ShellLayout,
  visibility: ShellVisibility | "all",
): ShellBlock[] {
  return layout.blocks.filter((b) => {
    if (!b.enabled) return false;
    if (b.placement.mode !== "standalone") return false;
    if (visibility === "all") return true;
    return b.whenVisible === visibility;
  });
}

/**
 * Computes base anchor rects (`apps`, `tools`, `start-menu`) on a monitor of size (screenW, screenH).
 */
export function computeBaseShellRects(
  screenW: number,
  screenH: number,
  dock: DockPrefs,
  startMenu: StartMenuPrefs,
  measured?: {
    apps?: { w: number; h: number };
    tools?: { w: number; h: number };
  },
): { apps: ShellRect; tools: ShellRect; "start-menu": ShellRect } {
  const side = edgeIsSide(dock.appsEdge);
  const isNotch = dock.style === "notch";
  const m = isNotch ? 0 : Math.max(0, dock.margin);
  const appsW = Math.round(measured?.apps?.w ?? (side ? dock.height : 390));
  const appsH = Math.round(measured?.apps?.h ?? (side ? 360 : dock.height));
  const toolsW = Math.round(measured?.tools?.w ?? (side ? dock.height : 280));
  const toolsH = Math.round(measured?.tools?.h ?? (side ? 260 : dock.height));

  let apps: ShellRect;
  let tools: ShellRect;
  const companionGap = 8;

  if (dock.appsEdge === "bottom") {
    const y = screenH - m - appsH;
    apps = { x: Math.round((screenW - appsW) / 2), y, w: appsW, h: appsH };
    const toolsX =
      dock.toolsPlace === "left"
        ? apps.x - companionGap - toolsW
        : apps.x + apps.w + companionGap;
    tools = {
      x: clampNum(toolsX, m, Math.max(m, screenW - m - toolsW)),
      y: screenH - m - toolsH,
      w: toolsW,
      h: toolsH,
    };
  } else if (dock.appsEdge === "top") {
    const y = m;
    apps = { x: Math.round((screenW - appsW) / 2), y, w: appsW, h: appsH };
    const toolsX =
      dock.toolsPlace === "left"
        ? apps.x - companionGap - toolsW
        : apps.x + apps.w + companionGap;
    tools = {
      x: clampNum(toolsX, m, Math.max(m, screenW - m - toolsW)),
      y: m,
      w: toolsW,
      h: toolsH,
    };
  } else if (dock.appsEdge === "left") {
    const x = m;
    apps = { x, y: Math.round((screenH - appsH) / 2), w: appsW, h: appsH };
    const toolsY =
      dock.toolsPlace === "above"
        ? apps.y - companionGap - toolsH
        : apps.y + apps.h + companionGap;
    tools = {
      x: m,
      y: clampNum(toolsY, m, Math.max(m, screenH - m - toolsH)),
      w: toolsW,
      h: toolsH,
    };
  } else {
    const x = screenW - m - appsW;
    apps = { x, y: Math.round((screenH - appsH) / 2), w: appsW, h: appsH };
    const toolsY =
      dock.toolsPlace === "above"
        ? apps.y - companionGap - toolsH
        : apps.y + apps.h + companionGap;
    tools = {
      x: screenW - m - toolsW,
      y: clampNum(toolsY, m, Math.max(m, screenH - m - toolsH)),
      w: toolsW,
      h: toolsH,
    };
  }

  const smW = startMenu.width;
  const smH = startMenu.height;
  const smGap = Math.max(4, startMenu.margin);
  let smX: number;
  let smY: number;

  if (dock.appsEdge === "bottom") {
    smX =
      startMenu.align === "start"
        ? Math.max(8, apps.x)
        : Math.round((screenW - smW) / 2);
    smY = Math.max(8, apps.y - smGap - smH);
  } else if (dock.appsEdge === "top") {
    smX =
      startMenu.align === "start"
        ? Math.max(8, apps.x)
        : Math.round((screenW - smW) / 2);
    smY = Math.min(screenH - smH - 8, apps.y + apps.h + smGap);
  } else if (dock.appsEdge === "left") {
    smX = Math.min(screenW - smW - 8, apps.x + apps.w + smGap);
    smY =
      startMenu.align === "start"
        ? Math.max(8, apps.y)
        : Math.round((screenH - smH) / 2);
  } else {
    smX = Math.max(8, apps.x - smGap - smW);
    smY =
      startMenu.align === "start"
        ? Math.max(8, apps.y)
        : Math.round((screenH - smH) / 2);
  }

  const startMenuRect: ShellRect = {
    x: clampNum(smX, 8, Math.max(8, screenW - smW - 8)),
    y: clampNum(smY, 8, Math.max(8, screenH - smH - 8)),
    w: smW,
    h: smH,
  };

  return { apps, tools, "start-menu": startMenuRect };
}

export function resolveAnchorRect(
  anchor: ShellAnchor,
  size: { w: number; h: number },
  resolved: Record<string, ShellRect>,
  screenW: number,
  screenH: number,
  margin: number,
  mergeNotch = false,
): ShellRect {
  const { w, h } = size;
  if (isScreenAnchor(anchor)) {
    let x = anchor.x;
    let y = anchor.y;
    if (anchor.edge === "left") x = margin;
    else if (anchor.edge === "right") x = screenW - margin - w;
    else if (anchor.edge === "top") y = margin;
    else if (anchor.edge === "bottom") y = screenH - margin - h;
    return {
      x: clampNum(x, 0, Math.max(0, screenW - w)),
      y: clampNum(y, 0, Math.max(0, screenH - h)),
      w,
      h,
    };
  }

  const targetRect = resolved[anchor.target] ?? resolved.apps;
  if (!targetRect) {
    return { x: margin, y: margin, w, h };
  }

  const gap = mergeNotch ? 0 : anchor.gap;
  const offset = anchor.offset;
  let x = targetRect.x;
  let y = targetRect.y;

  if (anchor.side === "left" || anchor.side === "right") {
    x = anchor.side === "left" ? targetRect.x - gap - w : targetRect.x + targetRect.w + gap;
    if (anchor.align === "start") {
      y = targetRect.y + offset;
    } else if (anchor.align === "end") {
      y = targetRect.y + targetRect.h - h + offset;
    } else {
      y = targetRect.y + Math.round((targetRect.h - h) / 2) + offset;
    }
  } else {
    y = anchor.side === "top" ? targetRect.y - gap - h : targetRect.y + targetRect.h + gap;
    if (anchor.align === "start") {
      x = targetRect.x + offset;
    } else if (anchor.align === "end") {
      x = targetRect.x + targetRect.w - w + offset;
    } else {
      x = targetRect.x + Math.round((targetRect.w - w) / 2) + offset;
    }
  }

  return {
    x: clampNum(x, 0, Math.max(0, screenW - w)),
    y: clampNum(y, 0, Math.max(0, screenH - h)),
    w,
    h,
  };
}

/**
 * Resolves exact screen rects for `apps`, `tools`, `start-menu`, and all enabled standalone blocks.
 * Handles chained anchors (block -> block -> apps) with cycle detection.
 */
export function resolveShellLayout(input: {
  screenW: number;
  screenH: number;
  dock: DockPrefs;
  startMenu: StartMenuPrefs;
  layout: ShellLayout;
  measured?: Record<string, { w: number; h: number }>;
}): Record<string, ShellRect> {
  const { screenW, screenH, dock, startMenu, layout, measured } = input;
  const base = computeBaseShellRects(screenW, screenH, dock, startMenu, {
    apps: measured?.apps,
    tools: measured?.tools,
  });

  const resolved: Record<string, ShellRect> = {
    apps: base.apps,
    "start-menu": base["start-menu"],
  };
  if (!layout.toolsPanel) {
    resolved.tools = base.tools;
  }

  const standalone = layout.blocks.filter(
    (b): b is ShellBlock & { placement: Extract<ShellBlockPlacement, { mode: "standalone" }> } =>
      b.enabled && b.placement.mode === "standalone",
  );
  const byId = new Map(standalone.map((b) => [b.id, b]));
  const visiting = new Set<string>();

  const isNotch = dock.style === "notch";
  const effMargin = isNotch ? 0 : dock.margin;

  const resolveTools = () => {
    if (resolved.tools || !layout.toolsPanel) return;
    if (visiting.has("tools")) {
      resolved.tools = base.tools;
      return;
    }
    visiting.add("tools");
    const anchor = layout.toolsPanel.anchor;
    if (!isScreenAnchor(anchor) && !resolved[anchor.target]) {
      const dep = byId.get(anchor.target);
      if (dep) resolveOne(dep);
    }
    resolved.tools = resolveAnchorRect(
      anchor,
      { w: base.tools.w, h: base.tools.h },
      resolved,
      screenW,
      screenH,
      effMargin,
      isNotch && Boolean(layout.toolsPanel.mergeNotch),
    );
    visiting.delete("tools");
  };

  const resolveOne = (block: ShellBlock & { placement: Extract<ShellBlockPlacement, { mode: "standalone" }> }) => {
    if (resolved[block.id]) return;
    if (visiting.has(block.id)) {
      // Break cycle safely by falling back to screen edge
      const size = blockSize(block, dock, measured);
      resolved[block.id] = { x: effMargin, y: effMargin, w: size.w, h: size.h };
      return;
    }
    visiting.add(block.id);

    const anchor = block.placement.anchor;
    if (anchor.target !== "screen" && !resolved[anchor.target]) {
      if (anchor.target === "tools") {
        resolveTools();
      } else {
        const dep = byId.get(anchor.target);
        if (dep) resolveOne(dep);
      }
    }

    const size = blockSize(block, dock, measured);
    resolved[block.id] = resolveAnchorRect(
      anchor,
      size,
      resolved,
      screenW,
      screenH,
      effMargin,
      isNotch && block.whenVisible === "toolbar" && Boolean(block.settings.mergeNotch),
    );
    visiting.delete(block.id);
  };

  if (layout.toolsPanel) {
    resolveTools();
  }
  for (const block of standalone) {
    resolveOne(block);
  }

  return resolved;
}

function blockSize(
  block: ShellBlock & { placement: Extract<ShellBlockPlacement, { mode: "standalone" }> },
  dock: DockPrefs,
  measured?: Record<string, { w: number; h: number }>,
): { w: number; h: number } {
  const meta = SHELL_BLOCK_CATALOG[block.kind];
  if (block.placement.autoSize && measured?.[block.id]) {
    return {
      w: clampNum(measured[block.id].w, meta.minSize.w, meta.maxSize.w),
      h: clampNum(measured[block.id].h, meta.minSize.h, meta.maxSize.h),
    };
  }
  const h =
    block.placement.autoSize &&
    (block.kind === "sensors" ||
      block.kind === "prayer" ||
      block.kind === "weather" ||
      block.kind === "ups" ||
      block.kind === "clock" ||
      block.kind === "lang" ||
      block.kind === "mic" ||
      block.kind === "quick" ||
      block.kind === "tray" ||
      block.kind === "start-btn" ||
      block.kind === "search-btn")
      ? clampNum(dock.height, meta.minSize.h, meta.maxSize.h)
      : block.placement.height;
  return {
    w: clampNum(block.placement.width, meta.minSize.w, meta.maxSize.w),
    h: clampNum(h, meta.minSize.h, meta.maxSize.h),
  };
}

export type SnapGuide = {
  axis: "x" | "y";
  pos: number;
  from: number;
  to: number;
  label?: string;
};

export type SnapResult = {
  x: number;
  y: number;
  anchor: ShellAnchor;
  snappedLabel: string | null;
  guides: SnapGuide[];
};

const ANCHOR_LABELS: Record<string, string> = {
  apps: "Приложения",
  tools: "Правая панель",
  "start-menu": "Меню «Пуск»",
  screen: "Край экрана",
};

const SIDE_LABELS: Record<ShellSide, string> = {
  left: "слева от",
  right: "справа от",
  top: "сверху от",
  bottom: "снизу от",
};

export function blockDisplayLabel(
  block: ShellBlock,
  blocks: ShellBlock[],
  short = false,
): string {
  const meta = SHELL_BLOCK_CATALOG[block.kind];
  const base = short ? meta.shortLabel : meta.label;
  const sameKind = blocks.filter((b) => b.kind === block.kind);
  if (sameKind.length <= 1) return base;
  const idx = sameKind.findIndex((b) => b.id === block.id);
  return `${base} #${idx >= 0 ? idx + 1 : sameKind.length}`;
}

function rectsOverlap(a: ShellRect, b: ShellRect, pad = 4): boolean {
  return (
    a.x < b.x + b.w + pad &&
    a.x + a.w + pad > b.x &&
    a.y < b.y + b.h + pad &&
    a.y + a.h + pad > b.y
  );
}

/**
 * Creates a new standalone copy of an existing block with a unique ID and
 * places it on screen near the source block without overlapping existing rects.
 */
export function duplicateShellBlock(
  layout: ShellLayout,
  sourceBlockId: string,
  options?: {
    rects?: Record<string, ShellRect>;
    screenW?: number;
    screenH?: number;
    margin?: number;
    dockHeight?: number;
  },
): { layout: ShellLayout; created: ShellBlock } | null {
  const sourceIndex = layout.blocks.findIndex((b) => b.id === sourceBlockId);
  if (sourceIndex < 0) return null;
  const source = layout.blocks[sourceIndex];
  if (source.kind === "apps") return null;

  const meta = SHELL_BLOCK_CATALOG[source.kind];
  if (!meta.allowStandalone) return null;

  const existingIds = new Set(layout.blocks.map((b) => b.id));
  let suffix = 2;
  while (existingIds.has(`${source.kind}-${suffix}`)) {
    suffix += 1;
  }
  const newId = `${source.kind}-${suffix}`;

  const screenW = options?.screenW ?? 1920;
  const screenH = options?.screenH ?? 1080;
  const margin = Math.max(8, options?.margin ?? 8);
  const dockHeight = options?.dockHeight ?? 52;
  const rects = options?.rects ?? {};

  let width: number;
  let height: number;
  let autoSize: boolean;
  if (source.placement.mode === "standalone") {
    width = source.placement.width;
    height = source.placement.height;
    autoSize = source.placement.autoSize;
  } else {
    width = meta.defaultSize.w;
    height =
      source.kind === "phone" || source.kind === "media" || source.kind === "calendar"
        ? meta.defaultSize.h
        : clampNum(dockHeight, meta.minSize.h, meta.maxSize.h);
    autoSize = source.kind !== "phone" && source.kind !== "calendar";
  }

  const refRect =
    source.placement.mode === "standalone"
      ? rects[source.id]
      : rects[source.placement.container];

  const occupied = Object.values(rects);
  const maxX = Math.max(margin, screenW - margin - width);
  const maxY = Math.max(margin, screenH - margin - height);
  const gap = 12;

  let chosenX = clampNum(Math.round((screenW - width) / 2), margin, maxX);
  let chosenY = clampNum(Math.round((screenH - height) / 2), margin, maxY);

  if (refRect) {
    const candidates: Array<{ x: number; y: number }> = [
      { x: refRect.x, y: refRect.y - gap - height },
      { x: refRect.x + refRect.w + gap, y: refRect.y },
      { x: refRect.x - gap - width, y: refRect.y },
      { x: refRect.x, y: refRect.y + refRect.h + gap },
    ];
    let found = false;
    for (const cand of candidates) {
      if (
        cand.x >= margin &&
        cand.y >= margin &&
        cand.x + width <= screenW - margin &&
        cand.y + height <= screenH - margin
      ) {
        const probe: ShellRect = { x: Math.round(cand.x), y: Math.round(cand.y), w: width, h: height };
        if (!occupied.some((r) => rectsOverlap(probe, r))) {
          chosenX = probe.x;
          chosenY = probe.y;
          found = true;
          break;
        }
      }
    }
    if (!found) {
      const step = 28 * (suffix - 1);
      const rawX = refRect.x + step;
      const rawY = refRect.y - step >= margin ? refRect.y - step : refRect.y + step;
      chosenX = clampNum(Math.round(rawX), margin, maxX);
      chosenY = clampNum(Math.round(rawY), margin, maxY);
    }
  }

  const created: ShellBlock = {
    id: newId,
    kind: source.kind,
    enabled: true,
    whenVisible: source.whenVisible,
    placement: {
      mode: "standalone",
      anchor: {
        target: "screen",
        edge: "free",
        x: chosenX,
        y: chosenY,
      },
      width,
      height,
      autoSize,
    },
    settings: sanitizeBlockSettings(source.kind, source.settings),
  };

  let insertAt = sourceIndex + 1;
  for (let i = sourceIndex + 1; i < layout.blocks.length; i += 1) {
    if (layout.blocks[i].kind === source.kind) {
      insertAt = i + 1;
    }
  }

  const nextBlocks = [...layout.blocks];
  nextBlocks.splice(insertAt, 0, created);

  return {
    layout: { ...layout, blocks: nextBlocks },
    created,
  };
}

/**
 * Removes a duplicate block from the layout when more than one instance of its kind exists,
 * detaching any other blocks anchored to it so no dangling anchors remain.
 */
export function removeShellBlock(
  layout: ShellLayout,
  blockId: string,
  rects?: Record<string, ShellRect>,
): ShellLayout {
  const target = layout.blocks.find((b) => b.id === blockId);
  if (!target || target.kind === "apps") return layout;
  const sameKindCount = layout.blocks.filter((b) => b.kind === target.kind).length;
  if (sameKindCount <= 1) return layout;

  const nextBlocks = layout.blocks
    .filter((b) => b.id !== blockId)
    .map((b) => {
      if (
        b.placement.mode === "standalone" &&
        !isScreenAnchor(b.placement.anchor) &&
        b.placement.anchor.target === blockId
      ) {
        const r = rects?.[b.id];
        return {
          ...b,
          placement: {
            ...b.placement,
            anchor: {
              target: "screen" as const,
              edge: "free" as const,
              x: r ? Math.round(r.x) : 40,
              y: r ? Math.round(r.y) : 40,
            },
          },
        };
      }
      return b;
    });

  let nextToolsPanel = layout.toolsPanel;
  if (
    nextToolsPanel &&
    !isScreenAnchor(nextToolsPanel.anchor) &&
    nextToolsPanel.anchor.target === blockId
  ) {
    const r = rects?.tools;
    nextToolsPanel = {
      ...nextToolsPanel,
      mergeNotch: false,
      anchor: {
        target: "screen",
        edge: "free",
        x: r ? Math.round(r.x) : 40,
        y: r ? Math.round(r.y) : 40,
      },
    };
  }

  return nextToolsPanel
    ? { ...layout, blocks: nextBlocks, toolsPanel: nextToolsPanel }
    : { ...layout, blocks: nextBlocks };
}

export function describeAnchor(anchor: ShellAnchor, blocks?: ShellBlock[]): string {
  if (isScreenAnchor(anchor)) {
    if (anchor.edge === "free") return `Свободно (${anchor.x}, ${anchor.y})`;
    const edgeNames: Record<ShellSide, string> = {
      left: "левому краю",
      right: "правому краю",
      top: "верхнему краю",
      bottom: "нижнему краю",
    };
    return `К ${edgeNames[anchor.edge]} экрана`;
  }
  const targetBlock = blocks?.find((b) => b.id === anchor.target);
  const targetName =
    ANCHOR_LABELS[anchor.target] ??
    (targetBlock && blocks
      ? blockDisplayLabel(targetBlock, blocks, true)
      : isShellBlockKind(anchor.target)
        ? SHELL_BLOCK_CATALOG[anchor.target].shortLabel
        : anchor.target);
  return `${SIDE_LABELS[anchor.side]} «${targetName}»`;
}

/**
 * Computes magnetic snapping when dragging a standalone block on the editor stage.
 */
export function computeSnapAnchor(input: {
  blockId: string;
  dragRect: ShellRect;
  targets: Record<string, ShellRect>;
  screenW: number;
  screenH: number;
  margin: number;
  defaultGap?: number;
  threshold?: number;
}): SnapResult {
  const {
    blockId,
    dragRect,
    targets,
    screenW,
    screenH,
    margin,
    defaultGap = 10,
    threshold = 18,
  } = input;

  const gridSnap = (v: number) => Math.round(v / 4) * 4;
  let bestScore = threshold + 1;
  let best: SnapResult | null = null;

  for (const [targetId, tr] of Object.entries(targets)) {
    if (targetId === blockId) continue;

    // Check left / right side attachment (requires vertical proximity)
    const verticalOverlap =
      dragRect.y < tr.y + tr.h + 48 && dragRect.y + dragRect.h > tr.y - 48;
    if (verticalOverlap) {
      const candidates: Array<{ side: "left" | "right"; targetX: number; guideX: number }> = [
        { side: "left", targetX: tr.x - defaultGap - dragRect.w, guideX: tr.x },
        { side: "right", targetX: tr.x + tr.w + defaultGap, guideX: tr.x + tr.w },
      ];
      for (const cand of candidates) {
        const dist = Math.abs(dragRect.x - cand.targetX);
        if (dist <= threshold && dist < bestScore) {
          const { align, snappedY, offset, yGuide } = pickAlignAxis(
            dragRect.y,
            dragRect.h,
            tr.y,
            tr.h,
            threshold,
          );
          const anchor: ShellAnchor = {
            target: targetId,
            side: cand.side,
            align,
            gap: defaultGap,
            offset,
          };
          const guides: SnapGuide[] = [
            {
              axis: "x",
              pos: cand.guideX,
              from: Math.min(snappedY, tr.y),
              to: Math.max(snappedY + dragRect.h, tr.y + tr.h),
            },
          ];
          if (yGuide !== null) {
            guides.push({
              axis: "y",
              pos: yGuide,
              from: Math.min(cand.targetX, tr.x),
              to: Math.max(cand.targetX + dragRect.w, tr.x + tr.w),
            });
          }
          bestScore = dist;
          best = {
            x: clampNum(cand.targetX, 0, Math.max(0, screenW - dragRect.w)),
            y: clampNum(snappedY, 0, Math.max(0, screenH - dragRect.h)),
            anchor,
            snappedLabel: describeAnchor(anchor),
            guides,
          };
        }
      }
    }

    // Check top / bottom side attachment (requires horizontal proximity)
    const horizontalOverlap =
      dragRect.x < tr.x + tr.w + 48 && dragRect.x + dragRect.w > tr.x - 48;
    if (horizontalOverlap) {
      const candidates: Array<{ side: "top" | "bottom"; targetY: number; guideY: number }> = [
        { side: "top", targetY: tr.y - defaultGap - dragRect.h, guideY: tr.y },
        { side: "bottom", targetY: tr.y + tr.h + defaultGap, guideY: tr.y + tr.h },
      ];
      for (const cand of candidates) {
        const dist = Math.abs(dragRect.y - cand.targetY);
        if (dist <= threshold && dist < bestScore) {
          const { align, snappedY: snappedX, offset, yGuide: xGuide } = pickAlignAxis(
            dragRect.x,
            dragRect.w,
            tr.x,
            tr.w,
            threshold,
          );
          const anchor: ShellAnchor = {
            target: targetId,
            side: cand.side,
            align,
            gap: defaultGap,
            offset,
          };
          const guides: SnapGuide[] = [
            {
              axis: "y",
              pos: cand.guideY,
              from: Math.min(snappedX, tr.x),
              to: Math.max(snappedX + dragRect.w, tr.x + tr.w),
            },
          ];
          if (xGuide !== null) {
            guides.push({
              axis: "x",
              pos: xGuide,
              from: Math.min(cand.targetY, tr.y),
              to: Math.max(cand.targetY + dragRect.h, tr.y + tr.h),
            });
          }
          bestScore = dist;
          best = {
            x: clampNum(snappedX, 0, Math.max(0, screenW - dragRect.w)),
            y: clampNum(cand.targetY, 0, Math.max(0, screenH - dragRect.h)),
            anchor,
            snappedLabel: describeAnchor(anchor),
            guides,
          };
        }
      }
    }
  }

  if (best) return best;

  // Screen edges
  const clampedX = clampNum(gridSnap(dragRect.x), 0, Math.max(0, screenW - dragRect.w));
  const clampedY = clampNum(gridSnap(dragRect.y), 0, Math.max(0, screenH - dragRect.h));

  if (Math.abs(clampedX - margin) <= threshold) {
    const anchor: ShellAnchor = { target: "screen", edge: "left", x: margin, y: clampedY };
    return {
      x: margin,
      y: clampedY,
      anchor,
      snappedLabel: describeAnchor(anchor),
      guides: [{ axis: "x", pos: margin, from: 0, to: screenH }],
    };
  }
  if (Math.abs(clampedX + dragRect.w - (screenW - margin)) <= threshold) {
    const x = screenW - margin - dragRect.w;
    const anchor: ShellAnchor = { target: "screen", edge: "right", x, y: clampedY };
    return {
      x,
      y: clampedY,
      anchor,
      snappedLabel: describeAnchor(anchor),
      guides: [{ axis: "x", pos: screenW - margin, from: 0, to: screenH }],
    };
  }
  if (Math.abs(clampedY - margin) <= threshold) {
    const anchor: ShellAnchor = { target: "screen", edge: "top", x: clampedX, y: margin };
    return {
      x: clampedX,
      y: margin,
      anchor,
      snappedLabel: describeAnchor(anchor),
      guides: [{ axis: "y", pos: margin, from: 0, to: screenW }],
    };
  }
  if (Math.abs(clampedY + dragRect.h - (screenH - margin)) <= threshold) {
    const y = screenH - margin - dragRect.h;
    const anchor: ShellAnchor = { target: "screen", edge: "bottom", x: clampedX, y };
    return {
      x: clampedX,
      y,
      anchor,
      snappedLabel: describeAnchor(anchor),
      guides: [{ axis: "y", pos: screenH - margin, from: 0, to: screenW }],
    };
  }

  return {
    x: clampedX,
    y: clampedY,
    anchor: { target: "screen", edge: "free", x: clampedX, y: clampedY },
    snappedLabel: null,
    guides: [],
  };
}

function pickAlignAxis(
  pos: number,
  size: number,
  targetPos: number,
  targetSize: number,
  threshold: number,
): { align: ShellSideAlign; snappedY: number; offset: number; yGuide: number | null } {
  const startPos = targetPos;
  const centerPos = targetPos + Math.round((targetSize - size) / 2);
  const endPos = targetPos + targetSize - size;

  const dStart = Math.abs(pos - startPos);
  const dCenter = Math.abs(pos - centerPos);
  const dEnd = Math.abs(pos - endPos);

  if (dCenter <= threshold && dCenter <= dStart && dCenter <= dEnd) {
    return {
      align: "center",
      snappedY: centerPos,
      offset: 0,
      yGuide: targetPos + Math.round(targetSize / 2),
    };
  }
  if (dEnd <= threshold && dEnd <= dStart) {
    return { align: "end", snappedY: endPos, offset: 0, yGuide: targetPos + targetSize };
  }
  if (dStart <= threshold) {
    return { align: "start", snappedY: startPos, offset: 0, yGuide: targetPos };
  }
  return {
    align: "start",
    snappedY: Math.round(pos / 4) * 4,
    offset: Math.round((pos - targetPos) / 4) * 4,
    yGuide: null,
  };
}

/**
 * Computes the union bounding box covering the Start Menu card and all enabled `start-menu` standalone modules.
 */
export function computeStartMenuBoundingBox(
  startMenuRect: ShellRect,
  moduleRects: ShellRect[],
  pad = 16,
): ShellRect {
  let minX = startMenuRect.x;
  let minY = startMenuRect.y;
  let maxX = startMenuRect.x + startMenuRect.w;
  let maxY = startMenuRect.y + startMenuRect.h;

  for (const r of moduleRects) {
    minX = Math.min(minX, r.x);
    minY = Math.min(minY, r.y);
    maxX = Math.max(maxX, r.x + r.w);
    maxY = Math.max(maxY, r.y + r.h);
  }

  return {
    x: minX - pad,
    y: minY - pad,
    w: maxX - minX + pad * 2,
    h: maxY - minY + pad * 2,
  };
}

/**
 * Toggles visual notch merging for a standalone toolbar block with the nearest
 * dock panel (`apps` or `tools`) without converting it to inline mode.
 */
export function mergeBlockWithNearestContainer(
  block: ShellBlock,
  _layout: ShellLayout,
  rects: Record<string, ShellRect>,
  side: boolean,
): ShellBlock {
  if (block.placement.mode !== "standalone") return block;

  if (block.settings.mergeNotch) {
    const prevAnchor = block.placement.anchor;
    const nextAnchor: ShellAnchor =
      !isScreenAnchor(prevAnchor) && prevAnchor.gap === 0
        ? { ...prevAnchor, gap: 8 }
        : prevAnchor;
    return {
      ...block,
      placement: { ...block.placement, anchor: nextAnchor },
      settings: { ...block.settings, mergeNotch: false },
    };
  }

  const blockRect = rects[block.id];
  const appsRect = rects.apps;
  const toolsRect = rects.tools;

  let target: "apps" | "tools" = "apps";
  let anchorSide: ShellSide = side ? "top" : "left";

  if (blockRect && (appsRect || toolsRect)) {
    const bcx = blockRect.x + blockRect.w / 2;
    const bcy = blockRect.y + blockRect.h / 2;
    const dist = (r: ShellRect) => Math.hypot(bcx - (r.x + r.w / 2), bcy - (r.y + r.h / 2));
    if (appsRect && toolsRect) {
      target = dist(appsRect) <= dist(toolsRect) ? "apps" : "tools";
    } else if (toolsRect && !appsRect) {
      target = "tools";
    }
    const targetRect = target === "apps" ? appsRect : toolsRect;
    if (targetRect) {
      if (side) {
        anchorSide = bcy < targetRect.y + targetRect.h / 2 ? "top" : "bottom";
      } else {
        anchorSide = bcx < targetRect.x + targetRect.w / 2 ? "left" : "right";
      }
    }
  } else if (!isScreenAnchor(block.placement.anchor)) {
    if (block.placement.anchor.target === "apps" || block.placement.anchor.target === "tools") {
      target = block.placement.anchor.target;
    }
    anchorSide = block.placement.anchor.side;
  }

  return {
    ...block,
    whenVisible: "toolbar",
    placement: {
      ...block.placement,
      anchor: {
        target,
        side: anchorSide,
        align: "center",
        gap: 0,
        offset: 0,
      },
    },
    settings: {
      ...block.settings,
      mergeNotch: true,
    },
  };
}

/**
 * Toggles visual notch merging for the right `tools` panel with the nearest
 * dock panel (`apps` or a standalone toolbar block).
 */
export function mergeToolsPanelWithNearestContainer(
  layout: ShellLayout,
  dock: DockPrefs,
  rects: Record<string, ShellRect>,
): ShellToolsPanel {
  const current = layout.toolsPanel ?? defaultToolsPanel(dock);
  const side = edgeIsSide(dock.appsEdge);

  if (current.mergeNotch) {
    const prevAnchor = current.anchor;
    const nextAnchor: ShellAnchor =
      !isScreenAnchor(prevAnchor) && prevAnchor.gap === 0
        ? { ...prevAnchor, gap: 8 }
        : prevAnchor;
    return {
      anchor: nextAnchor,
      mergeNotch: false,
    };
  }

  const toolsRect = rects.tools;
  const candidates: Array<{ id: string; rect: ShellRect }> = [];
  if (rects.apps) {
    candidates.push({ id: "apps", rect: rects.apps });
  }
  for (const b of layout.blocks) {
    if (
      b.enabled &&
      b.whenVisible === "toolbar" &&
      b.placement.mode === "standalone" &&
      rects[b.id]
    ) {
      // Avoid creating an anchor cycle if this block is already anchored to `tools`
      const a = b.placement.anchor;
      if (!isScreenAnchor(a) && a.target === "tools") continue;
      candidates.push({ id: b.id, rect: rects[b.id] });
    }
  }

  let target = "apps";
  let anchorSide: ShellSide = side
    ? dock.toolsPlace === "above"
      ? "top"
      : "bottom"
    : dock.toolsPlace === "left"
      ? "left"
      : "right";

  if (toolsRect && candidates.length > 0) {
    const tcx = toolsRect.x + toolsRect.w / 2;
    const tcy = toolsRect.y + toolsRect.h / 2;
    let best = candidates[0];
    let bestDist = Math.hypot(
      tcx - (best.rect.x + best.rect.w / 2),
      tcy - (best.rect.y + best.rect.h / 2),
    );
    for (let i = 1; i < candidates.length; i += 1) {
      const c = candidates[i];
      const d = Math.hypot(
        tcx - (c.rect.x + c.rect.w / 2),
        tcy - (c.rect.y + c.rect.h / 2),
      );
      if (d < bestDist) {
        best = c;
        bestDist = d;
      }
    }
    target = best.id;
    if (side) {
      anchorSide = tcy < best.rect.y + best.rect.h / 2 ? "top" : "bottom";
    } else {
      anchorSide = tcx < best.rect.x + best.rect.w / 2 ? "left" : "right";
    }
  } else if (!isScreenAnchor(current.anchor) && current.anchor.target !== "tools") {
    target = current.anchor.target;
    anchorSide = current.anchor.side;
  }

  return {
    anchor: {
      target,
      side: anchorSide,
      align: "center",
      gap: 0,
      offset: 0,
    },
    mergeNotch: true,
  };
}

/**
 * Computes explicit visual notch join flags for `apps`, `tools`, and standalone
 * blocks that have `settings.mergeNotch === true`.
 */
export function computeExplicitNotchJoins(
  layout: ShellLayout,
  dock: DockPrefs,
): Record<string, { joinStart: boolean; joinEnd: boolean }> {
  const joins: Record<string, { joinStart: boolean; joinEnd: boolean }> = {};
  if (dock.style !== "notch") return joins;

  const ensure = (id: string) => {
    if (!joins[id]) joins[id] = { joinStart: false, joinEnd: false };
    return joins[id];
  };
  const vertical = edgeIsSide(dock.appsEdge);

  for (const block of layout.blocks) {
    if (
      !block.enabled ||
      block.whenVisible !== "toolbar" ||
      !block.settings.mergeNotch ||
      block.placement.mode !== "standalone" ||
      isScreenAnchor(block.placement.anchor)
    ) {
      continue;
    }
    const { target, side } = block.placement.anchor;
    const isBefore = vertical ? side === "top" : side === "left";
    const isAfter = vertical ? side === "bottom" : side === "right";
    if (isBefore) {
      ensure(block.id).joinEnd = true;
      ensure(target).joinStart = true;
    } else if (isAfter) {
      ensure(block.id).joinStart = true;
      ensure(target).joinEnd = true;
    }
  }

  if (layout.toolsPanel?.mergeNotch && !isScreenAnchor(layout.toolsPanel.anchor)) {
    const { target, side } = layout.toolsPanel.anchor;
    if (target !== "tools") {
      const isBefore = vertical ? side === "top" : side === "left";
      const isAfter = vertical ? side === "bottom" : side === "right";
      if (isBefore) {
        ensure("tools").joinEnd = true;
        ensure(target).joinStart = true;
      } else if (isAfter) {
        ensure("tools").joinStart = true;
        ensure(target).joinEnd = true;
      }
    }
  }

  return joins;
}
