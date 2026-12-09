import type catalog from "../../../features.json";

export type FeatureId = (typeof catalog)[number]["id"];
export type Features = Record<FeatureId, boolean>;
export type FeatureTier = "default" | "store";
export type FeatureRuntime = "builtin" | "esm" | "sidecar";
export type FeatureCategory =
  | "system"
  | "workspace"
  | "productivity"
  | "notes"
  | "ai"
  | "hardware"
  | "dev";
export type ExtensionSettingsMap = Record<string, Record<string, unknown>>;

export type DockEdge = "bottom" | "top" | "left" | "right";
export type ToolsPlace = "right" | "left" | "above" | "below";

export type DockThemeId = "windows" | "windows-light" | "lumen" | "midnight";

export type DockThemeColors = {
  bg: string;
  ink: string;
  surface: string;
  accent: string;
};

export type StartMenuAlign = "center" | "start";
export type StartMenuAllView = "categories" | "grid" | "list";
export type StartMenuThemeId = "glass" | "windows" | "windows-light" | "lumen" | "midnight";

export type StartMenuPrefs = {
  width: number;
  height: number;
  radius: number;
  opacity: number;
  blur: boolean;
  margin: number;
  align: StartMenuAlign;
  pinnedCols: number;
  collapsedRows: number;
  iconSize: number;
  allView: StartMenuAllView;
  showRecommended: boolean;
  showViewSwitch: boolean;
  showAllSection: boolean;
  showSearch: boolean;
  quickDownloads: boolean;
  quickSettings: boolean;
  quickExplorer: boolean;
  quickDocuments: boolean;
  quickPictures: boolean;
  syncDockTheme: boolean;
  showPhone: boolean;
  theme: string;
  customTheme: DockThemeColors | null;
};

export type StartMenuBoot = {
  startMenu: StartMenuPrefs;
  dock: DockPrefs;
  userName: string;
  userAvatar: string;
  userAvatarColor: string;
  open: boolean;
  phoneEnabled?: boolean;
};

export type StartMenuEvent = {
  open: boolean;
  seq: number;
  focusSearch?: boolean;
  closeMs?: number;
};

export type StartMenuApp = {
  id: string;
  name: string;
  icon: string;
  categoryId: string;
  category: string;
  canRunAsAdmin: boolean;
  canOpenLocation: boolean;
};

export type StartMenuPin =
  | {
      kind: "app";
      appId: string;
    }
  | {
      kind: "folder";
      id: string;
      name: string;
      appIds: string[];
    };

export type StartMenuRecent = {
  id: string;
  name: string;
  detail: string;
  icon: string;
  kind: "app" | "file" | "folder";
  timestamp: number;
};

export type StartMenuCatalogSnapshot = {
  apps: StartMenuApp[];
  pins: StartMenuPin[];
  recent: StartMenuRecent[];
  userName: string;
  userAvatar: string;
  userAvatarColor: string;
  loaded: boolean;
};

export type StartMenuQuickAction =
  | "explorer"
  | "downloads"
  | "documents"
  | "pictures"
  | "settings"
  | "account-settings"
  | "lock"
  | "signout"
  | "sleep"
  | "shutdown"
  | "restart";

export type DockPrefs = {
  enabled: boolean;
  height: number;
  icon: number;
  radius: number;
  opacity: number;
  blur: boolean;
  margin: number;
  gap: number;
  start: boolean;
  search: boolean;
  label: boolean;
  labelLen: number;
  date: boolean;
  seconds: boolean;
  hour24: boolean;
  lang: boolean;
  network: boolean;
  volume: boolean;
  tray: boolean;
  trayHidden: boolean;
  minimizeActive: boolean;
  preview: boolean;
  groupApps: boolean;
  overFullscreen: boolean;
  autoHide: boolean;
  showMs: number;
  hideMs: number;
  revealZone: number;
  revealWidth: number;
  peek: number;
  monitor: "primary" | "cursor";
  appsEdge: DockEdge;
  toolsPlace: ToolsPlace;
  accentSystem: boolean;
  accent: string;
  theme: string;
  customTheme: DockThemeColors | null;
};

export type DockAppWindow = {
  hwnd: string;
  title: string;
  active: boolean;
};

export type DockApp = {
  hwnd: string;
  title: string;
  icon: string;
  active: boolean;
  launch?: string;
  orderKey?: string;
  windows?: DockAppWindow[];
};

export type DockTray = {
  id: string;
  tip: string;
  icon: string;
  hidden: boolean;
};

export type DockSnapshot = {
  apps: DockApp[];
  tray: DockTray[];
  lang: string;
  online: boolean;
  volume: number;
  muted: boolean;
  micAvailable?: boolean;
  micMuted?: boolean;
  accent: string;
  fullscreen: boolean;
};

export type DockLive = {
  taskbarShown: boolean;
  dock: DockPrefs;
};

export type DockFlyoutKind = "lang" | "tray" | "calendar" | "quick" | "ups" | "app-menu";

export type DockAppMenuAction =
  | "open"
  | "run_admin"
  | "open_location"
  | "pin"
  | "unpin"
  | "minimize"
  | "restore"
  | "maximize"
  | "close";

export type DockAppMenuInfo = {
  orderKey: string;
  title: string;
  icon: string;
  running: boolean;
  pinned: boolean;
  minimized: boolean;
  maximized: boolean;
  canLaunch: boolean;
  canRunAsAdmin: boolean;
  canOpenLocation: boolean;
  canPin: boolean;
  windowCount?: number;
};

export type UpsStatus = {
  charge: number;
  online: boolean;
  onBattery: boolean;
  lowBattery: boolean;
  overload: boolean;
  boost?: boolean;
  trim?: boolean;
  calibrating?: boolean;
  bypass?: boolean;
  forcedShutdown?: boolean;
  replaceBattery?: boolean;
  voltage: number | null;
  inputVoltage: number | null;
  outputVoltage: number | null;
  frequency: number | null;
  temperature: number | null;
  load: number | null;
  watts: number | null;
  mfr: string;
  model: string;
  serial: string;
  firmware: string;
  /** Секунды от ИБП, если NUT прислал battery.runtime меньше 86400. */
  runtimeSeconds?: number | null;
  /** А·ч из battery.capacity. Нет поля — оценка WinNUT берёт 7. */
  capacityAh?: number | null;
  beeperStatus?: string | null;
  inputVoltageFault?: number | null;
  upsType?: string | null;
  realpowerNominal?: number | null;
  inputVoltageNominal?: number | null;
  inputFrequencyNominal?: number | null;
  inputCurrentNominal?: number | null;
  batteryVoltageNominal?: number | null;
  batteryVoltageHigh?: number | null;
  batteryVoltageLow?: number | null;
  delayShutdown?: number | null;
  delayStart?: number | null;
  driverName?: string | null;
  driverVersion?: string | null;
  driverSubdriver?: string | null;
  driverProtocol?: string | null;
  driverState?: string | null;
  driverPollInterval?: number | null;
  driverPollFreq?: number | null;
  vendorId?: string | null;
  productId?: string | null;
  commands?: string[];
  rwVars?: string[];
};

export type DockFlyoutEvent = {
  kind: DockFlyoutKind | null;
  seq: number;
};

export type DockTrayDragEvent = {
  phase: "move" | "drop" | "cancel";
  id: string;
  source: "flyout" | "bar";
  over: "tools" | "flyout" | null;
  toolsX: number;
  toolsY: number;
  flyoutX: number;
  flyoutY: number;
};

export type DockLangItem = {
  hkl: string;
  code: string;
  name: string;
  layoutName: string;
  active: boolean;
};

export type DockNotification = {
  id: string;
  app: string;
  title: string;
  body: string;
  arrivedAt: number;
};

export type DockNotificationsSnapshot = {
  dnd: boolean;
  items: DockNotification[];
};

export type DockQuickState = {
  wifiAvailable: boolean;
  wifiEnabled: boolean;
  wifiSsid: string;
  btAvailable: boolean;
  btEnabled: boolean;
  btLabel: string;
  nightLight: boolean;
  volume: number;
  muted: boolean;
  outputName: string;
  micAvailable?: boolean;
  micVolume?: number;
  micMuted?: boolean;
};

export type DockWifiNetwork = {
  ssid: string;
  signal: number;
  secured: boolean;
  connected: boolean;
  hasProfile: boolean;
};

export type DockBtDevice = {
  id: string;
  address: string;
  name: string;
  kind: string;
  connected: boolean;
  battery: number | null;
};

export const MODES = [
  "home",
  "clipboard",
  "audio",
  "load",
  "devices",
  "ups",
  "climate",
  "phone",
  "dispatcher",
  "translate",
  "capture",
  "notes",
  "obsidian",
  "tools",
  "cursor",
  "chat",
  "debug",
  "taskbar",
  "panel",
  "zones",
  "store",
  "settings",
] as const;

export type Mode = (typeof MODES)[number];

export type Clip = {
  id: string;
  kind: string;
  text?: string | null;
  thumb?: string | null;
  pinned: boolean;
  createdAt: number;
};

export type Note = {
  id: string;
  text: string;
  createdAt: number;
  /** JPEG data URL for UI; filename lives in `imageFile` on disk (desktop). */
  image?: string;
  imageFile?: string;
};

export type ObsidianNote = {
  path: string;
  name: string;
  modifiedAt: number;
};

export type DiskStat = {
  mount: string;
  name: string;
  fs: string;
  kind: string;
  used: number;
  total: number;
  load?: number;
  readBps?: number;
  writeBps?: number;
};

export type MachineStats = {
  cpu: number;
  cpuName: string;
  cpuTemp: number | null;
  cpuWatts: number | null;
  cpuMhz: number;
  cores: number[];
  /** 1 — P-ядро, 2 — E-ядро, 0 — без деления. */
  coreKinds: number[];
  memUsed: number;
  memTotal: number;
  gpuName: string;
  gpuLoad: number | null;
  gpuTemp: number | null;
  gpuWatts: number | null;
  gpuMemUsed: number;
  gpuMemTotal: number;
  gpuMhz: number;
  netRxBps?: number;
  netTxBps?: number;
  netName?: string;
  netIp?: string;
  disks?: DiskStat[];
  uptimeSecs: number;
  nodeMem: number;
  nodeTop: LoadHit[];
  cpuTop: LoadHit[];
  ramTop: LoadHit[];
  gpuTop: LoadHit[];
};

export type LoadHit = {
  name: string;
  cpu: number;
  memory: number;
  gpu: number;
  gpuMem: number;
};

export type DeviceBattery = {
  id: string;
  name: string;
  kind: string;
  percent: number | null;
  charging: boolean;
  source: string;
  connected: boolean;
  leftPercent?: number | null;
  rightPercent?: number | null;
  casePercent?: number | null;
};

export type CursorStatus = {
  running: boolean;
  processCount: number;
  memoryMb: number;
  plan: string | null;
  subscription: string | null;
  autoPercent: number | null;
  apiPercent: number | null;
  totalPercent: number | null;
  unlimited: boolean | null;
  cycleEnd: string | null;
  onDemand: string | null;
  note: string;
};

export type GrokProduct = {
  name: string;
  percent: number | null;
};

export type GrokUsage = {
  usedPercent: number;
  periodEnd: string | null;
  products: GrokProduct[];
  extraUsd: number | null;
  extraCapUsd: number | null;
  creditUsd: number | null;
};

export type KeyStatus = {
  saved: boolean;
  hint: string;
};

export type AiConfigStatus = {
  saved: boolean;
  hint: string;
  endpoint: string;
};

export const DEFAULT_AI_ENDPOINT = "https://api.deepseek.com";

export type KillResult = {
  killed: number;
  message: string;
};

export type ListeningPort = {
  port: number;
  pid: number;
  name: string;
  address: string;
  memory: number;
  selfProcess: boolean;
};

export type DevStackGroup = {
  id: string;
  label: string;
  count: number;
  memory: number;
  killable: boolean;
};

export type DispatcherSnapshot = {
  ports: ListeningPort[];
  stacks: DevStackGroup[];
};

export type DebugLogLine = {
  at: number;
  level: string;
  message: string;
};

export type DebugProcess = {
  pid: number;
  name: string;
  cpu: number;
  memory: number;
  path: string;
  selfProcess: boolean;
};

export type DebugFeatureFlag = {
  id: string;
  on: boolean;
};

export type DebugSnapshot = {
  version: string;
  os: string;
  arch: string;
  pid: number;
  root: string;
  exePath: string;
  openMode: string;
  pinned: boolean;
  closeOutside: boolean;
  autostart: boolean;
  hotkeyHints: boolean;
  theme: string;
  windowW: number | null;
  windowH: number | null;
  obsidianPath: string;
  features: DebugFeatureFlag[];
  clips: number;
  notes: number;
  chats: number;
  panelLinked: boolean;
  panelPort: string | null;
  panelPortPref: string | null;
  panelHost: string;
  panelFrameErr: string | null;
  shortcutError: string | null;
  windows: string[];
  lumenProcessCount: number;
  lumenMemory: number;
  lumenCpu: number;
  processes: DebugProcess[];
  system: MachineStats;
  logs: DebugLogLine[];
  collectedAt: number;
};

export type ChatMessage = {
  id: string;
  role: string;
  text: string;
  images: string[];
  createdAt: number;
};

export type ChatThread = {
  id: string;
  title: string;
  updatedAt: number;
  messages: ChatMessage[];
};

export type ChatTurn = {
  chats: ChatThread[];
  activeId: string;
};

export const UI_THEMES = [
  { id: "graphite", label: "Графит", hint: "белый акцент" },
  { id: "midnight", label: "Полночь", hint: "холодный синий" },
  { id: "ember", label: "Уголь", hint: "тёплый акцент" },
  { id: "moss", label: "Хвоя", hint: "лесной зелёный" },
  { id: "plum", label: "Сумерки", hint: "мягкий фиолет" },
  { id: "chalk", label: "Мел", hint: "светлая" },
  { id: "liquid-glass", label: "Liquid Glass", hint: "стекло Apple" },
  { id: "windows", label: "Windows 11", hint: "Fluent тёмная" },
] as const;

export type UiTheme = (typeof UI_THEMES)[number]["id"];

export function isUiTheme(value: string): value is UiTheme {
  return UI_THEMES.some((theme) => theme.id === value);
}

export function defaultUiTheme(): UiTheme {
  return "graphite";
}

export const CLIPBOARD_LAYOUTS = [
  { id: "grid", label: "Сетка", hint: "компактные карточки" },
  { id: "list", label: "Список", hint: "на всю ширину" },
] as const;

export type ClipboardLayout = (typeof CLIPBOARD_LAYOUTS)[number]["id"];

export function isClipboardLayout(value: string): value is ClipboardLayout {
  return CLIPBOARD_LAYOUTS.some((item) => item.id === value);
}

export function defaultClipboardLayout(): ClipboardLayout {
  return "grid";
}

export const WINDOW_POSITIONS = [
  { id: "top-left", label: "Сверху слева" },
  { id: "top-center", label: "Сверху по центру" },
  { id: "top-right", label: "Сверху справа" },
  { id: "center-left", label: "Слева по центру" },
  { id: "center", label: "По центру" },
  { id: "center-right", label: "Справа по центру" },
  { id: "bottom-left", label: "Снизу слева" },
  { id: "bottom-center", label: "Снизу по центру" },
  { id: "bottom-right", label: "Снизу справа" },
  { id: "cursor", label: "У курсора" },
] as const;

export type WindowPosition = (typeof WINDOW_POSITIONS)[number]["id"];

export function isWindowPosition(value: string): value is WindowPosition {
  return WINDOW_POSITIONS.some((item) => item.id === value);
}

export function defaultWindowPosition(): WindowPosition {
  return "top-center";
}

export const WINDOW_MONITORS = [
  { id: "cursor", label: "Под курсором" },
  { id: "primary", label: "Основной" },
] as const;

export type WindowMonitor = (typeof WINDOW_MONITORS)[number]["id"];

export function isWindowMonitor(value: string): value is WindowMonitor {
  return WINDOW_MONITORS.some((item) => item.id === value);
}

export function defaultWindowMonitor(): WindowMonitor {
  return "cursor";
}

export const DEFAULT_WINDOW_MARGIN = 16;
export const MIN_WINDOW_MARGIN = 0;
export const MAX_WINDOW_MARGIN = 200;

export function clampWindowMargin(value: number | null | undefined): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return DEFAULT_WINDOW_MARGIN;
  return Math.round(Math.min(MAX_WINDOW_MARGIN, Math.max(MIN_WINDOW_MARGIN, value)));
}

export type NormZone = {
  x: number;
  y: number;
  w: number;
  h: number;
};

export type FancyZonesLayout = {
  name: string;
  zones: NormZone[];
  gap: number;
};

export const ZONES_LAYOUTS = [
  { id: "grid-no-space", label: "Grid dev", hint: "27 · 46 · 27% · без отступов" },
  { id: "priority-grid", label: "Приоритет", hint: "25 · 50 · 25%" },
  { id: "columns-2", label: "Пополам", hint: "50 · 50%" },
  { id: "columns-3", label: "Три колонки", hint: "33 · 33 · 33%" },
  { id: "main-side", label: "Основная", hint: "65 · 35%" },
  { id: "main-stack", label: "Стек", hint: "60% + 2 справа" },
  { id: "quad", label: "Сетка 2×2", hint: "4 угла" },
  { id: "focus", label: "Фокус", hint: "центр 70% + края" },
] as const;

export type ZonesLayoutId = (typeof ZONES_LAYOUTS)[number]["id"] | "custom";

export const ZONES_MODES = [
  { id: "ghost", label: "Призрак", hint: "снимок летит и масштабируется, окно меняется 1 раз" },
  { id: "live", label: "Живое", hint: "реальное окно плавно меняет размер каждый кадр" },
  { id: "instant", label: "Мгновенно", hint: "без анимации, сразу в зону" },
] as const;

export type ZonesAnimMode = (typeof ZONES_MODES)[number]["id"];

export const ZONES_GHOST_STYLES = [
  { id: "blur", label: "Блюр", hint: "мягкий расфокус в полёте — растяжения не видно" },
  { id: "glass", label: "Стекло", hint: "размытый фон в цветах окна и иконка по центру" },
  { id: "crop", label: "Шторка 1:1", hint: "без искажения шрифтов, края заливаются фоном" },
  { id: "stretch", label: "Снимок", hint: "масштабирование кадра окна целиком" },
] as const;

export type ZonesGhostStyle = (typeof ZONES_GHOST_STYLES)[number]["id"];

export const ZONES_EASINGS = [
  { id: "quint", label: "Плавно", hint: "мягкое торможение" },
  { id: "cubic", label: "Мягко", hint: "классический ease-out" },
  { id: "expo", label: "Резко", hint: "быстрый старт и плавная посадка" },
] as const;

export type ZonesEasing = (typeof ZONES_EASINGS)[number]["id"];

export type ZonesPrefs = {
  enabled: boolean;
  layout: ZonesLayoutId;
  mode: ZonesAnimMode;
  ghostStyle: ZonesGhostStyle;
  durationMs: number;
  fadeMs: number;
  blurInMs: number;
  unblurMs: number;
  gap: number;
  outerGap: number;
  easing: ZonesEasing;
  wrap: boolean;
  dragShift: boolean;
  snapNewWindows: boolean;
  seamless: boolean;
  customName: string;
  customZones: NormZone[];
};

export const DEFAULT_ZONES_PREFS: ZonesPrefs = {
  enabled: false,
  layout: "grid-no-space",
  mode: "ghost",
  ghostStyle: "blur",
  durationMs: 220,
  fadeMs: 55,
  blurInMs: 120,
  unblurMs: 160,
  gap: 0,
  outerGap: 0,
  easing: "quint",
  wrap: true,
  dragShift: true,
  snapNewWindows: true,
  seamless: true,
  customName: "",
  customZones: [],
};

function sanitizeNormZones(raw: unknown): NormZone[] {
  if (!Array.isArray(raw)) return [];
  const out: NormZone[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const z = item as Partial<NormZone>;
    if (
      typeof z.x !== "number" ||
      typeof z.y !== "number" ||
      typeof z.w !== "number" ||
      typeof z.h !== "number"
    ) {
      continue;
    }
    if (!Number.isFinite(z.x) || !Number.isFinite(z.y) || !Number.isFinite(z.w) || !Number.isFinite(z.h)) {
      continue;
    }
    if (z.w <= 0.01 || z.h <= 0.01) continue;
    const x = Math.min(0.99, Math.max(0, z.x));
    const y = Math.min(0.99, Math.max(0, z.y));
    const w = Math.min(1 - x, Math.max(0.01, z.w));
    const h = Math.min(1 - y, Math.max(0.01, z.h));
    out.push({ x, y, w, h });
    if (out.length >= 16) break;
  }
  return out;
}

export function clampZonesPrefs(value?: Partial<ZonesPrefs> | null): ZonesPrefs {
  const customZones = sanitizeNormZones(value?.customZones);
  const customName =
    typeof value?.customName === "string" ? value.customName.trim().slice(0, 64) : "";
  let layout: ZonesLayoutId =
    value?.layout === "custom"
      ? "custom"
      : ZONES_LAYOUTS.some((item) => item.id === value?.layout)
        ? (value!.layout as ZonesLayoutId)
        : DEFAULT_ZONES_PREFS.layout;
  if (layout === "custom" && customZones.length === 0) {
    layout = DEFAULT_ZONES_PREFS.layout;
  }
  const mode = ZONES_MODES.some((item) => item.id === value?.mode)
    ? (value!.mode as ZonesAnimMode)
    : DEFAULT_ZONES_PREFS.mode;
  const ghostStyle = ZONES_GHOST_STYLES.some((item) => item.id === value?.ghostStyle)
    ? (value!.ghostStyle as ZonesGhostStyle)
    : DEFAULT_ZONES_PREFS.ghostStyle;
  const easing = ZONES_EASINGS.some((item) => item.id === value?.easing)
    ? (value!.easing as ZonesEasing)
    : DEFAULT_ZONES_PREFS.easing;
  const num = (raw: number | undefined, fallback: number, min: number, max: number) =>
    typeof raw === "number" && Number.isFinite(raw)
      ? Math.round(Math.min(max, Math.max(min, raw)))
      : fallback;
  return {
    enabled: typeof value?.enabled === "boolean" ? value.enabled : DEFAULT_ZONES_PREFS.enabled,
    layout,
    mode,
    ghostStyle,
    durationMs: num(value?.durationMs, DEFAULT_ZONES_PREFS.durationMs, 60, 800),
    fadeMs: num(value?.fadeMs, DEFAULT_ZONES_PREFS.fadeMs, 0, 200),
    blurInMs: num(value?.blurInMs, DEFAULT_ZONES_PREFS.blurInMs, 0, 500),
    unblurMs: num(value?.unblurMs, DEFAULT_ZONES_PREFS.unblurMs, 0, 600),
    gap: num(value?.gap, DEFAULT_ZONES_PREFS.gap, -16, 48),
    outerGap: num(value?.outerGap, DEFAULT_ZONES_PREFS.outerGap, -16, 48),
    easing,
    wrap: value?.wrap !== false,
    dragShift: typeof value?.dragShift === "boolean" ? value.dragShift : DEFAULT_ZONES_PREFS.dragShift,
    snapNewWindows:
      typeof value?.snapNewWindows === "boolean"
        ? value.snapNewWindows
        : DEFAULT_ZONES_PREFS.snapNewWindows,
    seamless:
      typeof value?.seamless === "boolean" ? value.seamless : DEFAULT_ZONES_PREFS.seamless,
    customName,
    customZones,
  };
}

export const NOTIFICATION_POSITIONS = [
  { id: "top-left", label: "Сверху слева" },
  { id: "top-center", label: "Сверху по центру" },
  { id: "top-right", label: "Сверху справа" },
  { id: "bottom-left", label: "Снизу слева" },
  { id: "bottom-center", label: "Снизу по центру" },
  { id: "bottom-right", label: "Снизу справа" },
] as const;

export type NotificationPosition = (typeof NOTIFICATION_POSITIONS)[number]["id"];

export type NotificationPrefs = {
  enabled: boolean;
  position: NotificationPosition;
  monitor: WindowMonitor;
  margin: number;
  durationMs: number;
  showProgress: boolean;
  compact: boolean;
  sound: boolean;
  replaceSystem: boolean;
};

export const MIN_NOTIFICATION_MARGIN = 0;
export const MAX_NOTIFICATION_MARGIN = 120;
export const MIN_NOTIFICATION_DURATION_MS = 1000;
export const MAX_NOTIFICATION_DURATION_MS = 15000;

export const DEFAULT_NOTIFICATION_PREFS: NotificationPrefs = {
  enabled: true,
  position: "bottom-right",
  monitor: "cursor",
  margin: 16,
  durationMs: 3200,
  showProgress: true,
  compact: false,
  sound: false,
  replaceSystem: false,
};

export function isNotificationPosition(value: string): value is NotificationPosition {
  return NOTIFICATION_POSITIONS.some((item) => item.id === value);
}

export function clampNotificationPrefs(
  value?: Partial<NotificationPrefs> | null,
): NotificationPrefs {
  const position: NotificationPosition =
    typeof value?.position === "string" && isNotificationPosition(value.position)
      ? value.position
      : DEFAULT_NOTIFICATION_PREFS.position;
  const monitor: WindowMonitor =
    value?.monitor === "primary" ? "primary" : DEFAULT_NOTIFICATION_PREFS.monitor;
  const num = (raw: number | undefined, fallback: number, min: number, max: number) =>
    typeof raw === "number" && Number.isFinite(raw)
      ? Math.round(Math.min(max, Math.max(min, raw)))
      : fallback;
  return {
    enabled: value?.enabled !== false,
    position,
    monitor,
    margin: num(
      value?.margin,
      DEFAULT_NOTIFICATION_PREFS.margin,
      MIN_NOTIFICATION_MARGIN,
      MAX_NOTIFICATION_MARGIN,
    ),
    durationMs: num(
      value?.durationMs,
      DEFAULT_NOTIFICATION_PREFS.durationMs,
      MIN_NOTIFICATION_DURATION_MS,
      MAX_NOTIFICATION_DURATION_MS,
    ),
    showProgress: value?.showProgress !== false,
    compact: value?.compact === true,
    sound: value?.sound === true,
    replaceSystem: value?.replaceSystem === true,
  };
}

export type WindowPrefs = {
  closeOutside: boolean;
  pinned: boolean;
  autostart: boolean;
  hotkeyHints: boolean;
  /** При открытии панели — последний выбранный раздел. По умолчанию выкл. */
  rememberLastMode?: boolean;
  lastMode?: string;
  w?: number | null;
  h?: number | null;
  windowPosition?: WindowPosition;
  windowMonitor?: WindowMonitor;
  windowMargin?: number;
  features: Features;
  installedFeatures?: Features;
  extensionSettings?: ExtensionSettingsMap;
  obsidianPath?: string;
  obsidianAppendLast?: boolean;
  /** Нагрузка: цвет приложений на полосе. Нет поля = выкл, полоса белая. */
  loadColorApps?: boolean;
  /** Панель задач Windows. Нет поля у старых prefs подставляется при чтении. */
  taskbarShown?: boolean;
  /** Меню «Пуск» на Win. Нет поля = открывается. false — Lumen глушит, и из трея тоже. */
  winMenu?: boolean;
  /** Свой тулбар. На экране только когда панель Windows скрыта. */
  dock?: DockPrefs;
  /** Кастомное меню «Пуск». */
  startMenu?: StartMenuPrefs;
  theme?: string;
  clipboardLayout?: string;
  /** Попап буфера прячется после вставки. Нет поля = вкл. */
  clipboardCloseOnPaste?: boolean;
  /** Новое устройство сразу становится выходом. Нет поля = вкл. */
  audioFollowPlug?: boolean;
  /** Заменять системную полоску громкости Windows на оверлей Lumen. Нет поля = выкл. */
  audioVolumeOsd?: boolean;
  /** actionId → "ctrl+shift+t" или "" (выкл). Отсутствует = дефолт. */
  hotkeys?: Record<string, string>;
  /** false — показать приветствие. Нет поля у старых prefs = уже видели. */
  welcomed?: boolean;
  /** COM-порты, которые панель не опрашивает (например, ["COM13"]). */
  panelIgnoredPorts: string[];
  /** Куда ходить за показаниями ИБП. Нет поля = локальный NUT. */
  ups?: UpsLink;
  /** ИБП: показывать температуру. Нет поля = выкл. */
  upsShowTemperature?: boolean;
  /** Плавное перемещение и масштабирование окон по зонам. */
  zones?: ZonesPrefs;
  /** Папка сохранения скриншотов. Пустая строка — дефолтная папка. */
  screenshotDir?: string;
  /** Настройки всплывающих уведомлений. */
  notifications?: NotificationPrefs;
};

export type UpsLink = {
  host: string;
  port: number;
  name: string;
  pollMs: number;
  user: string;
  password: string;
};

export const DEFAULT_UPS_LINK: UpsLink = {
  host: "127.0.0.1",
  port: 3493,
  name: "exegate",
  pollMs: 5000,
  user: "",
  password: "",
};

export function readUpsLink(value: Partial<UpsLink> | null | undefined): UpsLink {
  return {
    host: value?.host?.trim() || DEFAULT_UPS_LINK.host,
    port: value?.port || DEFAULT_UPS_LINK.port,
    name: value?.name?.trim() || DEFAULT_UPS_LINK.name,
    pollMs: value?.pollMs || DEFAULT_UPS_LINK.pollMs,
    user: value?.user ?? "",
    password: value?.password ?? "",
  };
}

export type AudioForm = "headphones" | "speakers" | "display" | "mic";

export type AudioDevice = {
  id: string;
  name: string;
  form: AudioForm;
  selected: boolean;
};

export type AudioApp = {
  id: string;
  name: string;
  icon: string;
  volume: number;
  muted: boolean;
};

export type AudioSnapshot = {
  devices: AudioDevice[];
  sessions: AudioApp[];
  master: number;
  masterMuted: boolean;
  inputDevices: AudioDevice[];
  micLevel: number;
  micMuted: boolean;
  followPlug: boolean;
};

export type OcrResult = {
  text: string;
  preview: string;
  error: string | null;
};

export type DetectTarget = {
  x: number;
  y: number;
  width: number;
  height: number;
  kind: "window" | "block" | "screen";
  zIndex: number;
};

export type ScreenshotSessionMeta = {
  seq: number;
  width: number;
  height: number;
  scale: number;
  targets: DetectTarget[];
};

export type ScreenshotItem = {
  id: string;
  name: string;
  path: string;
  width: number;
  height: number;
  sizeBytes: number;
  createdAt: number;
  thumb: string;
};

export type ScreenshotHistory = {
  dir: string;
  defaultDir: string;
  customDir: boolean;
  total: number;
  items: ScreenshotItem[];
};

export type TimerState = {
  running: boolean;
  endsAt: number | null;
  remaining: number;
  total: number;
  label: string;
};

export type PhoneDevice = {
  serial: string;
  state: string;
  model: string;
  transport: "usb" | "wifi" | string;
};

export type PhoneQrSession = {
  payload: string;
  serviceName: string;
  state: "waiting" | "pairing" | "connecting" | "paired" | "error" | string;
  message: string;
};

export type PhoneStatus = {
  scrcpyFound: boolean;
  scrcpyPath: string | null;
  adbFound: boolean;
  adbPath: string | null;
  installing: boolean;
  running: boolean;
  runningSerial: string | null;
  lastError: string | null;
  devices: PhoneDevice[];
  qr: PhoneQrSession | null;
};

export type PhoneMirrorOptions = {
  serial: string | null;
  alwaysOnTop: boolean;
  turnScreenOff: boolean;
  audio: boolean;
  borderless: boolean;
  maxSize: number | null;
};

export type PhoneStreamOptions = {
  serial: string | null;
  turnScreenOff: boolean;
  maxSize: number | null;
};

export type PhoneStreamMeta = {
  serial: string;
  deviceName: string;
  width: number;
  height: number;
  scrcpyVersion: string;
};

export type DiscoveredCompanion = {
  host: string;
  port: number;
  deviceName: string;
  androidVersion: string;
  paired: boolean;
};

export type CompanionInfo = {
  paired: boolean;
  host: string | null;
  port: number | null;
  deviceName: string | null;
  discovered: DiscoveredCompanion[];
  apkPath: string | null;
  downloadDir: string;
  customDownloadDir: boolean;
};

export type PcReceivedFile = {
  name: string;
  path: string;
  sizeBytes: number;
  modifiedMs: number;
  kind: "image" | "video" | "audio" | "doc" | "archive" | "file" | string;
};

export type CompanionLiveStatus = {
  deviceName: string;
  androidVersion: string;
  connected: boolean;
  latencyMs: number;
  batteryPercent: number;
  charging: boolean;
  fastCharging: boolean;
  powerSave: boolean;
  batteryEstimate: string;
  batteryTempC: number | null;
  wifiEnabled: boolean;
  wifiSsid: string;
  wifiBand: string;
  wifiSpeedMbps: number | null;
  wifiBars: number;
  cellularCarrier: string;
  cellularType: string;
  cellularBars: number;
  bluetoothEnabled: boolean;
  bluetoothDevice: string | null;
  bluetoothBattery: number | null;
  ringer: "sound" | "vibrate" | "silent" | string;
  dnd: boolean;
  screenOn: boolean;
  finding: boolean;
};

export type CompanionMediaItem = {
  id: string;
  kind: "photo" | "video" | "screenshot" | string;
  filename: string;
  takenAtMs: number;
  width: number;
  height: number;
  sizeBytes: number;
  durationSec: number | null;
};

export type ImportConfigResult = {
  prefs: WindowPrefs;
  sections: string[];
  frontend?: Record<string, unknown> | null;
};

export function isMode(value: string): value is Mode {
  return (MODES as readonly string[]).includes(value);
}
