export const MODES = [
  "home",
  "clipboard",
  "load",
  "devices",
  "dispatcher",
  "translate",
  "capture",
  "notes",
  "tools",
  "cursor",
  "chat",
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

export type MachineStats = {
  cpu: number;
  cpuTemp: number | null;
  cpuWatts: number | null;
  cpuMhz: number;
  cores: number[];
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
};

export type DeviceBattery = {
  id: string;
  name: string;
  kind: string;
  percent: number | null;
  charging: boolean;
  source: string;
  connected: boolean;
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
  { id: "timer", label: "Таймер" },
  { id: "dropper", label: "Пипетка" },
  { id: "units", label: "Единицы" },
  { id: "cursor", label: "Cursor" },
  { id: "chat", label: "Чат" },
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
    timer: false,
    dropper: false,
    units: false,
    cursor: false,
    chat: false,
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
  if (mode === "chat") return features.chat;
  return features.cursor;
}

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

export type WindowPrefs = {
  closeOutside: boolean;
  pinned: boolean;
  autostart: boolean;
  hotkeyHints: boolean;
  features: Features;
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
