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
  | "dev"
  | "wip";
export type ExtensionSettingsMap = Record<string, Record<string, unknown>>;

export type DockEdge = "bottom" | "top" | "left" | "right";
export type ToolsPlace = "right" | "left" | "above" | "below";

export type DockThemeId = "windows" | "windows-light" | "lumen" | "midnight" | "amoled";

export type DockThemeColors = {
  bg: string;
  ink: string;
  surface: string;
  accent: string;
};

export type StartMenuAlign = "center" | "start";
export type StartMenuAllView = "categories" | "grid" | "list";
export type StartMenuThemeId = "glass" | "windows" | "windows-light" | "lumen" | "midnight" | "amoled";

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
  showMedia: boolean;
  showCalendar: boolean;
  theme: string;
  customTheme: DockThemeColors | null;
};

export type StartMenuBoot = {
  startMenu: StartMenuPrefs;
  dock: DockPrefs;
  shellLayout?: ShellLayout | null;
  userName: string;
  userAvatar: string;
  userAvatarColor: string;
  open: boolean;
  phoneEnabled?: boolean;
  mediaEnabled?: boolean;
  sensorsEnabled?: boolean;
  prayerEnabled?: boolean;
  weatherEnabled?: boolean;
  upsEnabled?: boolean;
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

export type DockStyle = "floating" | "notch";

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
  sensors: boolean;
  ups: boolean;
  minimizeActive: boolean;
  preview: boolean;
  previewRam: boolean;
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
  style: DockStyle;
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
  shellLayout?: ShellLayout | null;
  sensorsEnabled?: boolean;
  phoneEnabled?: boolean;
  mediaEnabled?: boolean;
  prayerEnabled?: boolean;
  weatherEnabled?: boolean;
  upsEnabled?: boolean;
  fullscreen?: boolean;
};

export type ShellBlockKind =
  | "start-btn"
  | "search-btn"
  | "apps"
  | "tray"
  | "lang"
  | "mic"
  | "quick"
  | "clock"
  | "calendar"
  | "sensors"
  | "prayer"
  | "weather"
  | "ups"
  | "phone"
  | "media";

export type ShellVisibility = "toolbar" | "start-menu";
export type ShellInlineContainer = "apps" | "tools";
export type ShellSide = "left" | "right" | "top" | "bottom";
export type ShellSideAlign = "start" | "center" | "end";

export type ShellScreenAnchor = {
  target: "screen";
  edge: ShellSide | "free";
  x: number;
  y: number;
};

export type ShellRelativeAnchor = {
  target: string;
  side: ShellSide;
  align: ShellSideAlign;
  gap: number;
  offset: number;
};

export type ShellAnchor = ShellScreenAnchor | ShellRelativeAnchor;

export function isScreenAnchor(anchor: ShellAnchor): anchor is ShellScreenAnchor {
  return anchor.target === "screen" && "edge" in anchor;
}

export type ShellBlockPlacement =
  | {
      mode: "inline";
      container: ShellInlineContainer;
      order: number;
    }
  | {
      mode: "standalone";
      anchor: ShellAnchor;
      width: number;
      height: number;
      autoSize: boolean;
    };

export type ShellLoadMetricId = "cpu" | "ram" | "disk" | "net" | "gpu";

export type ShellBlockSettings = {
  // sensors
  metrics?: ShellLoadMetricId[];
  showSparklines?: boolean;
  showSubline?: boolean;
  compact?: boolean;
  cardLayout?: "columns" | "rows";
  // prayer
  showIcon?: boolean;
  showName?: boolean;
  showRemaining?: boolean;
  // weather
  showRainChance?: boolean;
  showCity?: boolean;
  showHourly?: boolean;
  showWeekly?: boolean;
  showUv?: boolean;
  // ups
  showPercent?: boolean;
  showLoad?: boolean;
  // phone
  deviceId?: string | null;
  showActions?: boolean;
  showMedia?: boolean;
  // media
  showCover?: boolean;
  showProgress?: boolean;
  showVolume?: boolean;
  // clock / calendar
  hour24?: boolean;
  seconds?: boolean;
  date?: boolean;
  showClock?: boolean;
  showTodayButton?: boolean;
  // quick
  showNetwork?: boolean;
  // tray
  showHiddenInline?: boolean;
  // notch visual merge with nearest dock panel
  mergeNotch?: boolean;
};

export type ShellBlock = {
  id: string;
  kind: ShellBlockKind;
  enabled: boolean;
  whenVisible: ShellVisibility;
  placement: ShellBlockPlacement;
  settings: ShellBlockSettings;
};

export type ShellToolsPanel = {
  anchor: ShellAnchor;
  mergeNotch?: boolean;
};

export type ShellLayout = {
  version: 1;
  blocks: ShellBlock[];
  toolsPanel?: ShellToolsPanel;
};

export type ShellEditorBoot = {
  dock: DockPrefs;
  startMenu: StartMenuPrefs;
  shellLayout: ShellLayout;
  prayer: PrayerPrefs;
  weather?: WeatherPrefs;
  monitorWidth: number;
  monitorHeight: number;
  monitorScale: number;
  features: Partial<Record<FeatureId, boolean>>;
};

export type EditorPreviewItemKind =
  | "bar-apps"
  | "bar-tools"
  | "bar-sensors"
  | "start-main"
  | "start-sidebar";

export type EditorPreviewSidebarKind = "sensors" | "phone" | "weather" | "calendar";

export type EditorPreviewItemRequest = {
  id: string;
  kind: EditorPreviewItemKind;
  sidebarKind?: EditorPreviewSidebarKind;
  width?: number;
  height?: number;
  settings?: Record<string, unknown>;
};

export type EditorPreviewRequest = {
  dock: DockPrefs;
  startMenu: StartMenuPrefs;
  shellLayout?: ShellLayout | null;
  features?: Partial<Record<FeatureId, boolean>>;
  scale: number;
  startOpen: boolean;
  items: EditorPreviewItemRequest[];
};

export type EditorPreviewHit = {
  kind: ShellBlockKind;
  x: number;
  y: number;
  w: number;
  h: number;
};

export type EditorPreviewItemResult = {
  id: string;
  dataUrl: string;
  width: number;
  height: number;
  hits?: EditorPreviewHit[];
};

export type EditorPreviewResponse = {
  items: EditorPreviewItemResult[];
};

export type DockFlyoutKind =
  | "lang"
  | "tray"
  | "calendar"
  | "quick"
  | "ups"
  | "prayer"
  | "weather"
  | "sensors"
  | "sensors:cpu"
  | "sensors:ram"
  | "sensors:disk"
  | "sensors:net"
  | "sensors:gpu"
  | "app-menu";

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
  width?: number | null;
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
  "hub",
  "clipboard",
  "audio",
  "media",
  "load",
  "sensors",
  "fans",
  "rgb",
  "ambilight",
  "hud",
  "devices",
  "ups",
  "climate",
  "prayer",
  "weather",
  "phone",
  "phone_panel",
  "dispatcher",
  "translate",
  "dictation",
  "capture",
  "notes",
  "obsidian",
  "tools",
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
  diskTop?: LoadHit[];
};

export type LoadHit = {
  name: string;
  cpu: number;
  memory: number;
  gpu: number;
  gpuMem: number;
  diskBps?: number;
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

export type AiConfigStatus = {
  saved: boolean;
  hint: string;
  endpoint: string;
  model?: string;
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
  role?: string;
};

export type DebugModuleUsage = {
  id: string;
  label: string;
  category: string;
  active: boolean;
  memoryBytes: number;
  cpuPct: number;
  detail: string;
};

export type DebugWindowInfo = {
  label: string;
  visible: boolean;
  width: number;
  height: number;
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
  windowDetails?: DebugWindowInfo[];
  modules?: DebugModuleUsage[];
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
  { id: "apple-widgets", label: "Apple Widgets", hint: "виджеты OLED" },
  { id: "windows", label: "Windows 11", hint: "Fluent тёмная" },
  { id: "amoled", label: "AMOLED", hint: "чистый чёрный" },
] as const;

export type UiTheme = (typeof UI_THEMES)[number]["id"];

export function isUiTheme(value: string): value is UiTheme {
  return UI_THEMES.some((theme) => theme.id === value);
}

export function defaultUiTheme(): UiTheme {
  return "midnight";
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

export type NotificationTarget = "pc" | "phone" | "both";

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
  target?: NotificationTarget;
  phoneDeviceId?: string | null;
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
  target: "pc",
  phoneDeviceId: null,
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
  const target: NotificationTarget =
    value?.target === "phone" || value?.target === "both" ? value.target : "pc";
  const phoneDeviceId =
    typeof value?.phoneDeviceId === "string" && value.phoneDeviceId.trim().length > 0
      ? value.phoneDeviceId.trim()
      : null;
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
    target,
    phoneDeviceId,
  };
}

export type AudioVolumeOsdStyle = "bar" | "notch";
export type AudioVolumeOsdSide = "left" | "right" | "top" | "bottom";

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
  /** Единая раскладка блоков тулбара и меню «Пуск». */
  shellLayout?: ShellLayout | null;
  theme?: string;
  clipboardLayout?: string;
  /** Попап буфера прячется после вставки. Нет поля = вкл. */
  clipboardCloseOnPaste?: boolean;
  /** Показывать иконку сохранения записи на диск на карточках буфера. Нет поля = вкл. */
  clipboardShowSaveButton?: boolean;
  /** Запомненная папка для сохранения записей буфера на диск. */
  clipboardSaveDir?: string;
  /** Сохранённый размер попапа буфера (ширина/высота в логических пикселях). */
  clipboardW?: number | null;
  clipboardH?: number | null;
  /** Новое устройство сразу становится выходом. Нет поля = вкл. */
  audioFollowPlug?: boolean;
  /** Заменять системную полоску громкости Windows на оверлей Lumen. Нет поля = выкл. */
  audioVolumeOsd?: boolean;
  /** Стиль индикатора громкости: "bar" (полоска снизу) или "notch" (вырез у края экрана). */
  audioVolumeOsdStyle?: AudioVolumeOsdStyle;
  /** Сторона экрана для стиля "notch": "left" или "right". */
  audioVolumeOsdSide?: AudioVolumeOsdSide;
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
  /** Настройки времени намаза и приоритетных напоминаний. */
  prayer?: PrayerPrefs;
  /** Настройки фичи «Погода». */
  weather?: WeatherPrefs;
};

export type PrayerName = "fajr" | "dhuhr" | "asr" | "maghrib" | "isha";

export type PrayerTimings = Record<PrayerName, string>;

export type PrayerEnabledMap = Record<PrayerName, boolean>;

export type PrayerOffsetsMap = Record<PrayerName, number>;

export type PrayerGeoMode = "city" | "coords";

export type PrayerRemindBeforeMin = 0 | 5 | 10 | 15;

export type PrayerPrefs = {
  geoMode: PrayerGeoMode;
  city: string;
  lat: number | null;
  lon: number | null;
  timezone: string;
  method: number;
  school: number;
  showInToolbar: boolean;
  toolbarShowCountdown: boolean;
  remindBeforeMin: PrayerRemindBeforeMin;
  notifyOnTime: boolean;
  priorityNotify: boolean;
  sound: boolean;
  enabledPrayers: PrayerEnabledMap;
  offsets: PrayerOffsetsMap;
};

export const DEFAULT_PRAYER_PREFS: PrayerPrefs = {
  geoMode: "city",
  city: "Москва",
  lat: null,
  lon: null,
  timezone: "",
  method: 14,
  school: 1,
  showInToolbar: true,
  toolbarShowCountdown: true,
  remindBeforeMin: 10,
  notifyOnTime: true,
  priorityNotify: true,
  sound: true,
  enabledPrayers: {
    fajr: true,
    dhuhr: true,
    asr: true,
    maghrib: true,
    isha: true,
  },
  offsets: {
    fajr: 0,
    dhuhr: 0,
    asr: 0,
    maghrib: 0,
    isha: 0,
  },
};

export type PrayerStatus = {
  dateKey: string;
  place: string;
  timezone: string;
  hijriDate: string;
  sunrise: string;
  timings: PrayerTimings;
  nextPrayer: PrayerName | null;
  nextTime: string;
  remainingSeconds: number;
  error: string | null;
  showInToolbar: boolean;
  toolbarShowCountdown: boolean;
};

export type WeatherUnit = "c" | "f";

export type WeatherPrefs = {
  city: string;
  country: string;
  lat: number | null;
  lon: number | null;
  timezone: string;
  unit: WeatherUnit;
  showInToolbar: boolean;
};

export const DEFAULT_WEATHER_PREFS: WeatherPrefs = {
  city: "",
  country: "",
  lat: null,
  lon: null,
  timezone: "",
  unit: "c",
  showInToolbar: true,
};

export type WeatherCurrent = {
  temp: number;
  feelsLike: number;
  weatherCode: number;
  isDay: boolean;
  uvIndex: number;
  rainChance: number;
  precipitationMm: number;
  windSpeedKmh: number;
  windDirDeg: number;
  humidity: number;
  pressureHpa: number;
};

export type WeatherHourlyPoint = {
  time: string;
  hourLabel: string;
  temp: number;
  rainChance: number;
  precipitationMm: number;
  uvIndex: number;
  weatherCode: number;
  isDay: boolean;
};

export type WeatherDailyPoint = {
  date: string;
  weatherCode: number;
  tempMin: number;
  tempMax: number;
  rainChanceMax: number;
  precipitationMm: number;
  uvIndexMax: number;
  sunrise: string;
  sunset: string;
};

export type WeatherStatus = {
  place: string;
  timezone: string;
  updatedAt: string;
  unit: WeatherUnit;
  current: WeatherCurrent;
  hourly: WeatherHourlyPoint[];
  daily: WeatherDailyPoint[];
  error: string | null;
  showInToolbar: boolean;
};

export type WeatherCitySuggestion = {
  name: string;
  admin1: string;
  country: string;
  lat: number;
  lon: number;
  timezone: string;
};

export type DetectedGeo = {
  city: string;
  lat: number;
  lon: number;
  timezone: string;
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

export type MediaAction =
  | "toggle"
  | "play"
  | "pause"
  | "next"
  | "prev"
  | "shuffle"
  | "repeat"
  | "seek_back_10"
  | "seek_fwd_10";

export type MediaSessionInfo = {
  id: string;
  appName: string;
  title: string;
  artist: string;
  album: string;
  status: "playing" | "paused" | "stopped" | "closed" | "opened" | "changing" | string;
  playbackType: "music" | "video" | "image" | "unknown" | string;
  positionMs: number;
  durationMs: number;
  startMs: number;
  endMs: number;
  canPlay: boolean;
  canPause: boolean;
  canNext: boolean;
  canPrev: boolean;
  canSeek: boolean;
  canShuffle: boolean;
  canRepeat: boolean;
  shuffle: boolean;
  repeat: "none" | "track" | "list" | string;
  thumbnail: string | null;
  isCurrent: boolean;
  audioSessionId: string | null;
  appVolume: number | null;
  appMuted: boolean | null;
};

export type MediaSnapshot = {
  sessions: MediaSessionInfo[];
  activeId: string | null;
  audioSessions: AudioApp[];
  masterVolume: number;
  masterMuted: boolean;
  updatedAtMs: number;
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

export type DiscoveredCompanion = {
  host: string;
  port: number;
  deviceName: string;
  androidVersion: string;
  paired: boolean;
};

export type PairedDeviceRole = "phone" | "panel" | "both";

export type AvOutputOption = {
  id: string;
  name: string;
  isVirtualCable: boolean;
  isDefault: boolean;
};

export type AvActiveDevice = {
  deviceId: string;
  deviceName: string;
  level: number;
};

export type AvCameraSession = {
  deviceId: string;
  deviceName: string;
  lens: "back" | "front" | string;
  torch: boolean;
  url: string;
};

export type PhoneAvStatus = {
  speakerActive: boolean;
  speakerDeviceId: string | null;
  speakerDeviceName: string | null;
  speakerDevices: AvActiveDevice[];
  speakerSourceId: string | null;
  micActive: boolean;
  micDeviceId: string | null;
  micDeviceName: string | null;
  micDevices: AvActiveDevice[];
  micOutputId: string | null;
  micMonitor: boolean;
  micLevel: number;
  micGain: number;
  cameraActive: boolean;
  cameraDeviceId: string | null;
  cameraLens: "back" | "front" | string;
  cameraTorch: boolean;
  cameraUrl: string | null;
  cameras: AvCameraSession[];
  outputDevices: AvOutputOption[];
  inputDevices: AvOutputOption[];
  virtualCableId: string | null;
  virtualMicCaptureId: string | null;
  virtualMicCaptureName: string | null;
  virtualMicIsDefault: boolean;
  virtualSpeakerRenderId: string | null;
  virtualSpeakerRenderName: string | null;
  virtualSpeakerIsDefault: boolean;
  virtualSpeakerDedicated: boolean;
  error: string | null;
};

export type PairedDeviceSummary = {
  id: string;
  host: string;
  port: number;
  deviceName: string;
  role: PairedDeviceRole | string;
  active: boolean;
  online: boolean;
  usbToPc?: boolean;
};

export type CompanionInfo = {
  paired: boolean;
  host: string | null;
  port: number | null;
  deviceName: string | null;
  activeDeviceId: string | null;
  devices: PairedDeviceSummary[];
  discovered: DiscoveredCompanion[];
  apkPath: string | null;
  downloadDir: string;
  customDownloadDir: boolean;
  pairCode: string;
  pairPort: number;
  pcHosts: string[];
  pcName: string;
  qrPayload: string;
};

export type PhonePanelWidgetKind =
  | "fps"
  | "cpu"
  | "gpu"
  | "ram"
  | "vram"
  | "network"
  | "disks"
  | "media"
  | "volume"
  | "clock"
  | "weather"
  | "devices"
  | "prayer"
  | "ups"
  | "top_procs"
  | "text";

export type PhonePanelTheme = {
  preset: string;
  bg: string;
  card: string;
  ink: string;
  muted: string;
  accent: string;
  radius: number;
  gap: number;
  fontScale: number;
};

export type PhoneWidgetOpts = {
  showLabel: boolean;
  showGraph: boolean;
  showSub: boolean;
  showTemp: boolean;
  showWatts: boolean;
  showCores: boolean;
  showLows: boolean;
  showArt: boolean;
  showControls: boolean;
  showSeconds: boolean;
  showDate: boolean;
  customText: string;
  variant: string;
};

export type PhonePanelWidget = {
  id: string;
  kind: PhonePanelWidgetKind | string;
  col: number;
  row: number;
  w: number;
  h: number;
  title: string;
  accent: string;
  opts: PhoneWidgetOpts;
};

export type PhonePanelPage = {
  id: string;
  title: string;
  widgets: PhonePanelWidget[];
};

export type PhonePanelOrientation = "landscape" | "portrait" | "tablet";

export type PhonePanelProfile = {
  id: string;
  name: string;
  orientation: PhonePanelOrientation | string;
  cols: number;
  rows: number;
  theme: PhonePanelTheme;
  showHeader: boolean;
  showPageDots: boolean;
  pixelShift: boolean;
  wakeLock: boolean;
  pages: PhonePanelPage[];
};

export type PanelMonitorInfo = {
  id: string;
  name: string;
  friendlyName: string;
  x: number;
  y: number;
  width: number;
  height: number;
  isPrimary: boolean;
  isVirtual: boolean;
  scalePercent: number;
  supportedScales: number[];
};

export type PanelMonitorsSnapshot = {
  monitors: PanelMonitorInfo[];
  vddInstalled: boolean;
  effectiveMonitorId: string | null;
  effectiveMonitorName: string | null;
  hasSecondary: boolean;
  h264Available?: boolean;
  h264Encoder?: string;
};

export type PanelScreenTelemetry = {
  available: boolean;
  hasSecondary: boolean;
  vddInstalled: boolean;
  monitorId: string;
  monitorName: string;
  width: number;
  height: number;
  isPrimary: boolean;
  isVirtual: boolean;
  scalePercent?: number;
  supportedScales?: number[];
  hasWindow: boolean;
  windowTitle: string;
  cursorOnMonitor: boolean;
  cursorOnRightEdge: boolean;
  autoSwitch: boolean;
  defaultFps: number;
  defaultQuality: number;
  defaultMaxWidth?: number;
  h264Available?: boolean;
  h264Encoder?: string;
};

export type PhonePanelConfig = {
  enabled: boolean;
  port: number;
  token: string;
  requireToken: boolean;
  refreshMs: number;
  usbPowerSync?: boolean;
  screenMonitorId?: string;
  screenFps?: number;
  screenQuality?: number;
  screenMaxWidth?: number;
  screenAutoSwitch?: boolean;
  activeProfileId: string;
  deviceProfiles?: Record<string, string>;
  profiles: PhonePanelProfile[];
};

export type PhonePanelClientInfo = {
  id: string;
  ip: string;
  label: string;
  viewport: string;
  connectedSecs: number;
};

export type PhonePanelStatus = {
  running: boolean;
  enabled: boolean;
  port: number;
  url: string;
  urls: string[];
  pcName: string;
  token: string;
  requireToken: boolean;
  clients: PhonePanelClientInfo[];
  activeProfileId: string;
  activeProfileName: string;
};

export type PhonePanelTelemetry = {
  tsMs: number;
  pcName: string;
  fps: {
    fps: number;
    avgFps: number;
    minFps: number;
    maxFps: number;
    low1Fps: number;
    low01Fps: number;
    frametimeMs: number;
    frametimeHistory: number[];
    fpsHistory: number[];
    process: string;
    api: string;
    status: string;
    elevated: boolean;
  };
  system: {
    cpu: number;
    cpuName: string;
    cpuTemp: number | null;
    cpuWatts: number | null;
    cpuMhz: number;
    cores: number[];
    memUsedGb: number;
    memTotalGb: number;
    memPct: number;
    gpuName: string;
    gpuLoad: number | null;
    gpuTemp: number | null;
    gpuWatts: number | null;
    gpuMhz: number;
    vramUsedGb: number;
    vramTotalGb: number;
    vramPct: number;
    netRxBps: number;
    netTxBps: number;
    netName: string;
    netIp: string;
    uptimeSecs: number;
    disks: {
      mount: string;
      name: string;
      usedGb: number;
      totalGb: number;
      pct: number;
      load: number;
      readMbs: number;
      writeMbs: number;
    }[];
    topProcs: {
      name: string;
      cpu: number;
      memMb: number;
    }[];
    cpuHistory: number[];
    gpuHistory: number[];
    ramHistory: number[];
    netHistory: number[];
  };
  media: {
    active: boolean;
    sessionId: string;
    appName: string;
    title: string;
    artist: string;
    album: string;
    status: string;
    positionMs: number;
    durationMs: number;
    thumbnail: string | null;
    canNext: boolean;
    canPrev: boolean;
  };
  audio: {
    masterVolume: number;
    masterMuted: boolean;
    micAvailable: boolean;
    micVolume: number;
    micMuted: boolean;
  };
  weather: {
    available: boolean;
    city: string;
    temp: number | null;
    feels: number | null;
    condition: string;
    humidity: number | null;
    wind: number | null;
  };
  devices: {
    name: string;
    kind: string;
    level: number;
    charging: boolean;
  }[];
  prayer: {
    available: boolean;
    nextName: string;
    nextTime: string;
    remaining: string;
    city: string;
  };
  ups: {
    available: boolean;
    status: string;
    battery: number | null;
    load: number | null;
    runtimeMin: number | null;
  };
  screen?: PanelScreenTelemetry;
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
  usbToPc?: boolean;
  pluggedType?: string | null;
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

export type HwSensor = {
  id: string;
  hardwareId: string;
  hardwareName: string;
  hardwareType: string;
  name: string;
  sensorType: string;
  unit: string;
  index: number;
  defaultHidden: boolean;
  value: number | null;
  min: number | null;
  max: number | null;
  avg: number | null;
  sampleCount: number;
  hasControl: boolean;
  controlId: string | null;
  controlMin: number | null;
  controlMax: number | null;
  controlMode: string | null;
  softwareValue: number | null;
};

export type HwNode = {
  id: string;
  parentId: string | null;
  name: string;
  hardwareType: string;
  sensors: HwSensor[];
};

export type HwMonSnapshot = {
  ts: number;
  connected: boolean;
  elevated: boolean;
  helperFound: boolean;
  motherboardDetected: boolean;
  ring0Open?: boolean;
  driverStatus?: string | null;
  error: string | null;
  hardware: HwNode[];
};

export type FanTempSourceRef = {
  Identifier: string;
  IsHidden: boolean;
  Name: string;
  NickName?: string | null;
  SelectedTempSource?: FanTempSourceRef | null;
  SelectedTime?: number | null;
};

export type FanCustomSensorConfig = {
  Identifier: string;
  IsHidden: boolean;
  Name: string;
  SelectedTempSource?: FanTempSourceRef | null;
  SelectedTime?: number | null;
  SelectedTempSources?: FanTempSourceRef[];
  MixFunction?: string | null;
};

export type FanHysteresisConfig = {
  HysteresisValueDown: number;
  HysteresisValueUp: number;
  IgnoreHysteresisAtLimits: boolean;
  ResponseTimeDown: number;
  ResponseTimeUp: number;
};

export type FanCurveConfig = {
  CommandMode: number;
  HysteresisConfig: FanHysteresisConfig;
  IsHidden: boolean;
  MaximumCommand?: number | null;
  MaximumTemperature: number;
  MinimumTemperature: number;
  MinimumFanSpeed?: number | null;
  MaximumFanSpeed?: number | null;
  Name: string;
  Points: string[];
  SelectedTempSource?: FanTempSourceRef | null;
};

export type FanSensorConfig = {
  Identifier: string;
  IsHidden: boolean;
  Name: string;
  NickName?: string | null;
};

export type FanControlEntry = {
  Calibration: [number, number][];
  Enable: boolean;
  ForceApply?: boolean;
  Identifier: string;
  IsHidden: boolean;
  ManualControl: boolean;
  ManualControlValue: number;
  MinimumPercent: number;
  Name: string;
  NickName?: string | null;
  PairedFanSensor: FanSensorConfig | null;
  SelectedCommandStepDown: number;
  SelectedCommandStepUp: number;
  SelectedFanCurve: FanCurveConfig | null;
  SelectedOffset: number;
  SelectedStart: number;
  SelectedStop: number;
};

export type FanControlFile = {
  __VERSION__: string;
  Main: {
    Controls: FanControlEntry[];
    CustomSensors: FanCustomSensorConfig[];
    Fahrenheit: boolean;
    FanCurves: FanCurveConfig[];
    FanSensors: FanSensorConfig[];
    HideCalibration: boolean;
    HideFanSpeedCards: boolean;
    ShowHiddenCards: boolean;
  };
  MasterEnabled: boolean;
};

export type FanControlLive = {
  identifier: string;
  targetPercent: number | null;
  appliedPercent: number | null;
  rpm: number | null;
  temp: number | null;
  activeCurveName: string | null;
  calibrating: boolean;
  calibrationProgress: number | null;
  softwareActive: boolean;
};

export type FanSensorLive = {
  identifier: string;
  rpm: number | null;
};

export type FanCurveLive = {
  name: string;
  temp: number | null;
  acceptedTemp: number | null;
  outputPercent: number | null;
};

export type FanCustomSensorLive = {
  identifier: string;
  name: string;
  value: number | null;
};

export type FansLiveSnapshot = {
  config: FanControlFile;
  masterEnabled: boolean;
  connected: boolean;
  elevated: boolean;
  motherboardDetected?: boolean;
  ring0Open?: boolean;
  driverStatus?: string | null;
  controls: FanControlLive[];
  fanSensors: FanSensorLive[];
  curves: FanCurveLive[];
  customSensors: FanCustomSensorLive[];
  lastError: string | null;
};

export type HudThresholds = {
  tempWarn: number;
  tempCrit: number;
  loadWarn: number;
  frametimeSpikeMs: number;
};

export type HudStyle = {
  scale: number;
  fontSize: number;
  bgOpacity: number;
  bgColor: string;
  borderRadius: number;
  padding: number;
  borderOpacity: number;
  textShadow: boolean;
  accentFps: string;
  accentCpu: string;
  accentGpu: string;
  accentRam: string;
  accentSys: string;
  thresholds: HudThresholds;
};

export type HudWidgetStyleOverride = {
  bgOpacity?: number;
  bgColor?: string;
  borderRadius?: number;
  fontSize?: number;
  accent?: string;
  textShadow?: boolean;
};

export type HudSensorItem = {
  id: string;
  sensorId: string;
  autoRole?: string;
  label: string;
  showUnit: boolean;
  warnAt?: number;
  critAt?: number;
};

export type HudFpsOptions = {
  showFps: boolean;
  showAvg: boolean;
  showMin: boolean;
  showMax: boolean;
  showLow1: boolean;
  showLow01: boolean;
  showFrametime: boolean;
  showApi: boolean;
  showProcess: boolean;
  graphMode: "none" | "line" | "bars";
  compactRow: boolean;
};

export type HudHardwareCategory = "cpu" | "gpu" | "ram" | "board" | "custom";
export type HudHardwareLayout = "row" | "grid" | "list";

export type HudHardwareOptions = {
  category: HudHardwareCategory;
  layout: HudHardwareLayout;
  items: HudSensorItem[];
};

export type HudGraphOptions = {
  source: "frametime" | "sensor";
  sensorId?: string;
  autoRole?: string;
  mode: "line" | "sparkline" | "bar";
  label: string;
  color?: string;
  min?: number;
  max?: number;
};

export type HudSystemOptions = {
  showClock: boolean;
  showSessionTimer: boolean;
  showProcess: boolean;
  showApi: boolean;
};

export type HudWidgetKind = "fps" | "hardware" | "graph" | "system";

export type HudWidget = {
  id: string;
  kind: HudWidgetKind;
  title: string;
  x: number;
  y: number;
  w: number;
  h: number;
  styleOverride?: HudWidgetStyleOverride;
  fps?: HudFpsOptions;
  hardware?: HudHardwareOptions;
  graph?: HudGraphOptions;
  system?: HudSystemOptions;
};

export type HudScene = {
  id: string;
  name: string;
  preset?: string;
  style: HudStyle;
  widgets: HudWidget[];
};

export type HudAnchor = "top-left" | "top-right" | "bottom-left" | "bottom-right" | "free";

export type HudConfig = {
  version: number;
  visible: boolean;
  editMode: boolean;
  activeSceneId: string;
  monitor: string;
  anchor: HudAnchor;
  offsetX: number;
  offsetY: number;
  targetMode: "auto" | "pinned";
  pinnedProcess: string | null;
  ignoredProcesses: string[];
  scenes: HudScene[];
};

export type HudEtwStatus = "stopped" | "running" | "access_denied" | "error";

export type HudTelemetrySnapshot = {
  etwStatus: HudEtwStatus;
  etwError: string | null;
  elevated: boolean;
  targetPid: number | null;
  targetProcess: string | null;
  graphicsApi: string;
  fps: number;
  avgFps: number;
  minFps: number;
  maxFps: number;
  low1Fps: number;
  low01Fps: number;
  frametimeMs: number;
  frametimeHistory: number[];
  frameCount: number;
  sessionSecs: number;
};

export type HudProcessInfo = {
  pid: number;
  name: string;
  title: string;
  ignored: boolean;
};

export type HudMonitorInfo = {
  id: string;
  name: string;
  width: number;
  height: number;
  x: number;
  y: number;
  scale: number;
  primary: boolean;
};

export type RgbTopology = "linear" | "ring" | "matrix";
export type RgbTransportKind = "openrgb" | "wled" | "virtual";
export type RgbEffectKind =
  | "rainbow_wave"
  | "aurora_plasma"
  | "screen_ambilight"
  | "thermal_pulse"
  | "meteor_rain"
  | "gradient_static"
  | "solid_color";
export type RgbTempSource = "cpu" | "gpu" | "max";

export type RgbPlacement = {
  deviceId: string;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  rotationDeg: number;
  flipX: boolean;
  flipY: boolean;
  enabled: boolean;
  brightness: number;
  topologyOverride?: RgbTopology | null;
};

export type RgbEffectParams = {
  kind: RgbEffectKind;
  speed: number;
  scale: number;
  angleDeg: number;
  primaryColor: [number, number, number];
  secondaryColor: [number, number, number];
  accentColor: [number, number, number];
  tempSource: RgbTempSource;
  saturationBoost: number;
  smoothing: number;
};

export type OpenRgbLink = {
  enabled: boolean;
  autoLaunch?: boolean;
  host: string;
  port: number;
  exePath?: string | null;
  zoneSizes?: Record<string, number>;
};

export type WledEndpoint = {
  id: string;
  name: string;
  host: string;
  port: number;
  ledCount: number;
  enabled: boolean;
};

export type RgbConfig = {
  version: number;
  masterEnabled: boolean;
  masterBrightness: number;
  fps: number;
  blackoutOnExit: boolean;
  virtualRig: boolean;
  openrgb: OpenRgbLink;
  wled: WledEndpoint[];
  activeEffect: RgbEffectParams;
  placements: Record<string, RgbPlacement>;
};

export type RgbLedNode = {
  index: number;
  name: string;
  lx: number;
  ly: number;
};

export type RgbZoneInfo = {
  index: number;
  name: string;
  ledsCount: number;
  ledsMin: number;
  ledsMax: number;
};

export type RgbDevice = {
  id: string;
  name: string;
  vendor: string;
  deviceType: string;
  transport: RgbTransportKind;
  topology: RgbTopology;
  matrixCols?: number | null;
  matrixRows?: number | null;
  hasDirectMode: boolean;
  leds: RgbLedNode[];
  zones?: RgbZoneInfo[];
};

export type RgbConflictApp = {
  id: string;
  name: string;
  processes: string[];
};

export type RgbLiveSnapshot = {
  ts: number;
  config: RgbConfig;
  openrgbConnected: boolean;
  openrgbStarting?: boolean;
  openrgbVersion: number | null;
  openrgbExeFound: boolean;
  openrgbError: string | null;
  devices: RgbDevice[];
  conflicts: RgbConflictApp[];
  telemetryTempC: number | null;
  telemetryLoadPct: number;
};

export type RgbFrameEvent = {
  width: number;
  height: number;
  rgbB64: string;
  deviceLeds: Record<string, string>;
};

export type AmbilightMode = "ambilight" | "static" | "mood";
export type StartCorner = "bottom_right" | "bottom_left" | "top_right" | "top_left";
export type ColorOrder = "RGB" | "RBG" | "GRB" | "GBR" | "BRG" | "BGR";
export type MoodEffect = "color_cycle" | "breathing" | "rainbow_wave" | "warm_fire" | "ocean_calm";

export type AmbilightZone = {
  left: number;
  top: number;
  right: number;
  bottom: number;
  enabled: boolean;
};

export type AmbilightDeviceConfig = {
  port: string;
  baudRate: number;
  colorOrder: ColorOrder;
};

export type AmbilightLayoutConfig = {
  bottom: number;
  right: number;
  top: number;
  left: number;
  startCorner: StartCorner;
  clockwise: boolean;
  skipStart: number;
  depthHorizontal: number;
  depthVertical: number;
  customZones?: AmbilightZone[] | null;
};

export type AmbilightColorConfig = {
  brightness: number;
  saturation: number;
  gamma: number;
  hueShift: number;
  smoothingMs: number;
  darkThreshold: number;
  minBrightness: number;
  whiteR: number;
  whiteG: number;
  whiteB: number;
};

export type AmbilightStaticConfig = {
  color: [number, number, number];
  moodEffect: MoodEffect;
  moodSpeed: number;
};

export type AmbilightCaptureConfig = {
  maxFps: number;
  blackBarDetection: boolean;
};

export type AmbilightConfig = {
  version: number;
  enabled: boolean;
  mode: AmbilightMode;
  device: AmbilightDeviceConfig;
  layout: AmbilightLayoutConfig;
  color: AmbilightColorConfig;
  staticCfg: AmbilightStaticConfig;
  capture: AmbilightCaptureConfig;
};

export type AmbilightPortInfo = {
  name: string;
  label: string;
  vid: number | null;
  pid: number | null;
  isCh340: boolean;
};

export type AmbilightLiveSnapshot = {
  connected: boolean;
  port: string | null;
  fps: number;
  captureMs: number;
  error: string | null;
  portBusy: boolean;
  conflictProcess: string | null;
  rambiboxDetected: boolean;
  ledCount: number;
  zones: AmbilightZone[];
  config: AmbilightConfig;
};

export type AmbilightFrameEvent = {
  ledCount: number;
  rgbB64: string;
  fps: number;
  captureMs: number;
  ts: number;
};

export function isMode(value: string): value is Mode {
  return (MODES as readonly string[]).includes(value);
}
