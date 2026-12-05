import type { DeviceBattery } from "@shared/model/types";

export type WidgetKind =
  | "clock"
  | "date"
  | "weather"
  | "prayer"
  | "print"
  | "devices"
  | "cpu"
  | "gpu"
  | "ram"
  | "vram"
  | "disk"
  | "cores"
  | "top"
  | "uptime"
  | "host"
  | "cursor"
  | "grok"
  | "text"
  | "board";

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
  weatherLang: string;
  prayerMethod: number;
  prayerSchool: number;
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
  streamWanted?: boolean;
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

export type CardZones = {
  label: boolean;
  meta: boolean;
  bar: boolean;
  caption: boolean;
  split: boolean;
};

export type GridMetrics = {
  maxRow: number;
  rowH: number[];
  rowY: number[];
};
