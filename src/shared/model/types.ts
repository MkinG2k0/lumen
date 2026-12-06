import type catalog from "../../../features.json";

export type FeatureId = (typeof catalog)[number]["id"];
export type Features = Record<FeatureId, boolean>;

export type DockEdge = "bottom" | "top" | "left" | "right";
export type ToolsPlace = "right" | "left" | "above" | "below";

export type DockThemeId = "windows" | "windows-light" | "lumen" | "midnight";

export type DockThemeColors = {
  bg: string;
  ink: string;
  surface: string;
  accent: string;
};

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
  overFullscreen: boolean;
  autoHide: boolean;
  showMs: number;
  hideMs: number;
  revealZone: number;
  peek: number;
  monitor: "primary" | "cursor";
  appsEdge: DockEdge;
  toolsPlace: ToolsPlace;
  accentSystem: boolean;
  accent: string;
  theme: string;
  customTheme: DockThemeColors | null;
};

export type DockApp = {
  hwnd: string;
  title: string;
  icon: string;
  active: boolean;
  launch?: string;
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
  accent: string;
  fullscreen: boolean;
};

export type DockLive = {
  taskbarShown: boolean;
  dock: DockPrefs;
};

export type DockFlyoutKind = "lang" | "tray" | "calendar" | "quick" | "ups";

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
  { id: "graphite", label: "Графит", hint: "как сейчас" },
  { id: "midnight", label: "Полночь", hint: "холодный синий" },
  { id: "ember", label: "Уголь", hint: "тёплый акцент" },
  { id: "chalk", label: "Мел", hint: "светлая" },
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
  features: Features;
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
  theme?: string;
  clipboardLayout?: string;
  /** Попап буфера прячется после вставки. Нет поля = вкл. */
  clipboardCloseOnPaste?: boolean;
  /** Новое устройство сразу становится выходом. Нет поля = вкл. */
  audioFollowPlug?: boolean;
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

export type AudioForm = "headphones" | "speakers" | "display";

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
  followPlug: boolean;
};

export type OcrResult = {
  text: string;
  preview: string;
  error: string | null;
};

export type TimerState = {
  running: boolean;
  endsAt: number | null;
  remaining: number;
  total: number;
  label: string;
};

export function isMode(value: string): value is Mode {
  return (MODES as readonly string[]).includes(value);
}
