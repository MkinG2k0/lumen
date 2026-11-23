export const MODES = [
  "home",
  "clipboard",
  "load",
  "translate",
  "capture",
  "notes",
  "tools",
  "cursor",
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

export type Snippet = {
  id: string;
  title: string;
  body: string;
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
