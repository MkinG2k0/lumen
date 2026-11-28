export const MODES = [
  "home",
  "clipboard",
  "load",
  "devices",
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
};

export type ObsidianNote = {
  path: string;
  name: string;
  modifiedAt: number;
};

export type MachineStats = {
  cpu: number;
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

export const FEATURES = [
  { id: "clipboard", label: "Буфер" },
  { id: "load", label: "Нагрузка" },
  { id: "devices", label: "Устройства" },
  { id: "dispatcher", label: "Диспетчер" },
  { id: "translate", label: "Перевод" },
  { id: "capture", label: "Снимок" },
  { id: "notes", label: "Заметки" },
  { id: "obsidian", label: "Obsidian" },
  { id: "timer", label: "Таймер" },
  { id: "dropper", label: "Пипетка" },
  { id: "units", label: "Единицы" },
  { id: "cursor", label: "Cursor" },
  { id: "chat", label: "Чат" },
  { id: "debug", label: "Debug" },
  { id: "taskbar", label: "Тулбар" },
] as const;

export type FeatureId = (typeof FEATURES)[number]["id"];

export type Features = Record<FeatureId, boolean>;

export function defaultFeatures(): Features {
  return {
    clipboard: true,
    load: true,
    devices: true,
    dispatcher: true,
    translate: true,
    capture: false,
    notes: false,
    obsidian: false,
    timer: false,
    dropper: false,
    units: false,
    cursor: false,
    chat: false,
    debug: false,
    taskbar: true,
  };
}

export function modeAllowed(mode: Mode, features: Features): boolean {
  if (mode === "home" || mode === "settings" || mode === "panel") return true;
  if (mode === "tools") return features.timer || features.dropper || features.units;
  if (mode === "clipboard") return features.clipboard;
  if (mode === "load") return features.load;
  if (mode === "devices") return features.devices;
  if (mode === "dispatcher") return features.dispatcher;
  if (mode === "translate") return features.translate;
  if (mode === "capture") return features.capture;
  if (mode === "notes") return features.notes;
  if (mode === "obsidian") return features.obsidian;
  if (mode === "chat") return features.chat;
  if (mode === "debug") return features.debug;
  if (mode === "taskbar") return features.taskbar;
  return features.cursor;
}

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
  theme?: string;
  clipboardLayout?: string;
  /** actionId → "ctrl+shift+t" или "" (выкл). Отсутствует = дефолт. */
  hotkeys?: Record<string, string>;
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
