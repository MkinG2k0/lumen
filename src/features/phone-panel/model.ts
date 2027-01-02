import type {
  PhonePanelConfig,
  PhonePanelOrientation,
  PhonePanelProfile,
  PhonePanelTelemetry,
  PhonePanelTheme,
  PhonePanelWidget,
  PhonePanelWidgetKind,
  PhoneWidgetOpts,
} from "@shared/model/types";

export type WidgetCategory = "gaming" | "system" | "media" | "desk";

export type WidgetMeta = {
  kind: PhonePanelWidgetKind;
  label: string;
  desc: string;
  category: WidgetCategory;
  defaultW: number;
  defaultH: number;
  minW: number;
  minH: number;
  defaultAccent: string;
};

export const WIDGET_CATEGORIES: ReadonlyArray<{ id: WidgetCategory; label: string }> = [
  { id: "gaming", label: "Игры и FPS" },
  { id: "system", label: "Нагрузка ПК" },
  { id: "media", label: "Медиа и звук" },
  { id: "desk", label: "Стол и инфо" },
];

export const WIDGET_CATALOG: ReadonlyArray<WidgetMeta> = [
  {
    kind: "fps",
    label: "FPS и фреймтайм",
    desc: "Счётчик кадров ETW, 1% / 0.1% low и живой график",
    category: "gaming",
    defaultW: 6,
    defaultH: 4,
    minW: 3,
    minH: 2,
    defaultAccent: "#22d3ee",
  },
  {
    kind: "cpu",
    label: "Процессор (CPU)",
    desc: "Загрузка, температура, ватты, частота и ядра",
    category: "system",
    defaultW: 3,
    defaultH: 2,
    minW: 2,
    minH: 2,
    defaultAccent: "#60a5fa",
  },
  {
    kind: "gpu",
    label: "Видеокарта (GPU)",
    desc: "Загрузка, температура, ватты, VRAM и график",
    category: "system",
    defaultW: 3,
    defaultH: 2,
    minW: 2,
    minH: 2,
    defaultAccent: "#34d399",
  },
  {
    kind: "ram",
    label: "Память (RAM)",
    desc: "Использовано / всего ГБ и график нагрузки",
    category: "system",
    defaultW: 3,
    defaultH: 2,
    minW: 2,
    minH: 2,
    defaultAccent: "#a78bfa",
  },
  {
    kind: "vram",
    label: "Видеопамять (VRAM)",
    desc: "Заполнение памяти GPU в реальном времени",
    category: "system",
    defaultW: 3,
    defaultH: 2,
    minW: 2,
    minH: 2,
    defaultAccent: "#22d3ee",
  },
  {
    kind: "network",
    label: "Сеть (↓ / ↑)",
    desc: "Текущая скорость скачивания и отдачи",
    category: "system",
    defaultW: 4,
    defaultH: 2,
    minW: 3,
    minH: 2,
    defaultAccent: "#38bdf8",
  },
  {
    kind: "disks",
    label: "Диски",
    desc: "Свободное место и активность накопителей",
    category: "system",
    defaultW: 4,
    defaultH: 3,
    minW: 3,
    minH: 2,
    defaultAccent: "#a78bfa",
  },
  {
    kind: "top_procs",
    label: "Топ процессов",
    desc: "Самые тяжёлые процессы по CPU и памяти",
    category: "system",
    defaultW: 4,
    defaultH: 3,
    minW: 3,
    minH: 2,
    defaultAccent: "#fb7185",
  },
  {
    kind: "media",
    label: "Медиаплеер",
    desc: "Обложка, трек, прогресс и кнопки управления",
    category: "media",
    defaultW: 6,
    defaultH: 2,
    minW: 4,
    minH: 2,
    defaultAccent: "#f472b6",
  },
  {
    kind: "volume",
    label: "Громкость и микрофон",
    desc: "Слайдер громкости Windows, Mute и микрофон",
    category: "media",
    defaultW: 3,
    defaultH: 2,
    minW: 2,
    minH: 2,
    defaultAccent: "#f59e0b",
  },
  {
    kind: "clock",
    label: "Часы и аптайм",
    desc: "Крупное время, дата и время работы ПК",
    category: "desk",
    defaultW: 4,
    defaultH: 2,
    minW: 2,
    minH: 2,
    defaultAccent: "",
  },
  {
    kind: "weather",
    label: "Погода",
    desc: "Температура, ощущения и ветер из Lumen",
    category: "desk",
    defaultW: 4,
    defaultH: 2,
    minW: 3,
    minH: 2,
    defaultAccent: "#fbbf24",
  },
  {
    kind: "devices",
    label: "Заряд устройств",
    desc: "Батарея мыши, гарнитуры и AirPods",
    category: "desk",
    defaultW: 4,
    defaultH: 3,
    minW: 3,
    minH: 2,
    defaultAccent: "#34d399",
  },
  {
    kind: "prayer",
    label: "Время намаза",
    desc: "Следующий намаз и обратный отсчёт",
    category: "desk",
    defaultW: 4,
    defaultH: 2,
    minW: 3,
    minH: 2,
    defaultAccent: "#34d399",
  },
  {
    kind: "ups",
    label: "ИБП (UPS)",
    desc: "Статус питания, заряд и нагрузка ИБП",
    category: "desk",
    defaultW: 3,
    defaultH: 2,
    minW: 3,
    minH: 2,
    defaultAccent: "#fbbf24",
  },
  {
    kind: "text",
    label: "Своя надпись",
    desc: "Произвольный заголовок или заметка",
    category: "desk",
    defaultW: 3,
    defaultH: 1,
    minW: 2,
    minH: 1,
    defaultAccent: "",
  },
];

export function widgetMeta(kind: string): WidgetMeta {
  return (
    WIDGET_CATALOG.find((item) => item.kind === kind) ?? {
      kind: "text",
      label: kind,
      desc: "",
      category: "desk",
      defaultW: 3,
      defaultH: 2,
      minW: 2,
      minH: 1,
      defaultAccent: "",
    }
  );
}

export const THEME_PRESETS: ReadonlyArray<{ id: string; label: string; theme: Partial<PhonePanelTheme> }> = [
  {
    id: "amoled",
    label: "AMOLED Black",
    theme: {
      preset: "amoled",
      bg: "#000000",
      card: "#0d0f14",
      ink: "#f4f6fa",
      muted: "#8c94a6",
      accent: "#22d3ee",
    },
  },
  {
    id: "midnight",
    label: "Midnight",
    theme: {
      preset: "midnight",
      bg: "#07090f",
      card: "#111521",
      ink: "#eef2ff",
      muted: "#8b95b0",
      accent: "#60a5fa",
    },
  },
  {
    id: "graphite",
    label: "Graphite",
    theme: {
      preset: "graphite",
      bg: "#0c0d10",
      card: "#171920",
      ink: "#f4f4f5",
      muted: "#9ca3af",
      accent: "#34d399",
    },
  },
  {
    id: "cyber",
    label: "Cyber Neon",
    theme: {
      preset: "cyber",
      bg: "#05030b",
      card: "#110c1f",
      ink: "#f8f7ff",
      muted: "#a097be",
      accent: "#e879f9",
    },
  },
  {
    id: "amber",
    label: "Warm Amber",
    theme: {
      preset: "amber",
      bg: "#090705",
      card: "#16120e",
      ink: "#fef3c7",
      muted: "#b59d7a",
      accent: "#f59e0b",
    },
  },
];

export const ACCENT_SWATCHES = [
  "",
  "#22d3ee",
  "#60a5fa",
  "#34d399",
  "#a78bfa",
  "#f472b6",
  "#f59e0b",
  "#fb7185",
  "#f4f6fa",
];

export const ORIENTATION_SPECS: Record<
  PhonePanelOrientation,
  { label: string; cols: number; rows: number; aspect: string }
> = {
  landscape: { label: "Горизонтально (телефон)", cols: 12, rows: 6, aspect: "19.5 / 9" },
  portrait: { label: "Вертикально (телефон)", cols: 6, rows: 12, aspect: "9 / 19.5" },
  tablet: { label: "Планшет (16:10)", cols: 12, rows: 8, aspect: "16 / 10" },
};

export function defaultWidgetOpts(): PhoneWidgetOpts {
  return {
    showLabel: true,
    showGraph: true,
    showSub: true,
    showTemp: true,
    showWatts: true,
    showCores: false,
    showLows: true,
    showArt: true,
    showControls: true,
    showSeconds: true,
    showDate: true,
    customText: "",
    variant: "detailed",
  };
}

export function createWidget(
  kind: PhonePanelWidgetKind,
  col: number,
  row: number,
  w?: number,
  h?: number,
): PhonePanelWidget {
  const meta = widgetMeta(kind);
  return {
    id: `w-${kind}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
    kind,
    col,
    row,
    w: w ?? meta.defaultW,
    h: h ?? meta.defaultH,
    title: meta.label.split(" (")[0],
    accent: meta.defaultAccent,
    opts: defaultWidgetOpts(),
  };
}

export function activeProfileOf(cfg: PhonePanelConfig): PhonePanelProfile {
  return (
    cfg.profiles.find((p) => p.id === cfg.activeProfileId) ??
    cfg.profiles[0]
  );
}

export function createDefaultPhonePanelConfig(): PhonePanelConfig {
  return {
    enabled: true,
    port: 18768,
    token: "demo-token",
    requireToken: true,
    refreshMs: 500,
    usbPowerSync: true,
    screenMonitorId: "",
    screenFps: 60,
    screenQuality: 72,
    screenMaxWidth: 1280,
    screenAutoSwitch: true,
    activeProfileId: "gaming-hud",
    profiles: [
      {
        id: "gaming-hud",
        name: "Игровой HUD",
        orientation: "landscape",
        cols: 12,
        rows: 6,
        theme: {
          preset: "amoled",
          bg: "#000000",
          card: "#0d0f14",
          ink: "#f4f6fa",
          muted: "#8c94a6",
          accent: "#22d3ee",
          radius: 18,
          gap: 10,
          fontScale: 1,
        },
        showHeader: false,
        showPageDots: true,
        pixelShift: true,
        wakeLock: true,
        pages: [
          {
            id: "p-main",
            title: "Игра и ПК",
            widgets: [
              { ...createWidget("fps", 0, 0, 6, 4), id: "w-fps", title: "FPS" },
              { ...createWidget("cpu", 6, 0, 3, 2), id: "w-cpu", title: "CPU" },
              { ...createWidget("gpu", 9, 0, 3, 2), id: "w-gpu", title: "GPU" },
              { ...createWidget("ram", 6, 2, 3, 2), id: "w-ram", title: "RAM" },
              { ...createWidget("volume", 9, 2, 3, 2), id: "w-vol", title: "Звук" },
              { ...createWidget("media", 0, 4, 8, 2), id: "w-media", title: "Медиа" },
              { ...createWidget("clock", 8, 4, 4, 2), id: "w-clock", title: "Время" },
            ],
          },
        ],
      },
    ],
  };
}

export function samplePhonePanelTelemetry(): PhonePanelTelemetry {
  return {
    tsMs: Date.now(),
    pcName: "Lumen PC",
    fps: {
      fps: 142,
      avgFps: 138,
      minFps: 94,
      maxFps: 165,
      low1Fps: 112,
      low01Fps: 98,
      frametimeMs: 7.0,
      frametimeHistory: [7.2, 7.1, 6.9, 7.4, 7.0, 6.8, 7.1, 7.0, 6.9, 7.2, 7.0, 6.8],
      fpsHistory: [135, 138, 141, 139, 144, 142, 140, 143, 145, 141, 142, 144],
      process: "Cyberpunk2077.exe",
      api: "DX12",
      status: "running",
      elevated: true,
    },
    system: {
      cpu: 44,
      cpuName: "Ryzen 7 7800X3D",
      cpuTemp: 62,
      cpuWatts: 58,
      cpuMhz: 4850,
      cores: [42, 55, 38, 61, 31, 48, 40, 35, 52, 28, 44, 37, 29, 41, 33, 45],
      memUsedGb: 18.4,
      memTotalGb: 32,
      memPct: 57.5,
      gpuName: "RTX 4080",
      gpuLoad: 88,
      gpuTemp: 67,
      gpuWatts: 245,
      gpuMhz: 2610,
      vramUsedGb: 9.8,
      vramTotalGb: 16,
      vramPct: 61.2,
      netRxBps: 4_850_000,
      netTxBps: 620_000,
      netName: "Ethernet",
      netIp: "192.168.1.10",
      uptimeSecs: 18_420,
      disks: [
        { mount: "C:", name: "NVMe", usedGb: 410, totalGb: 950, pct: 43, load: 4, readMbs: 12, writeMbs: 3 },
        { mount: "D:", name: "Games", usedGb: 1120, totalGb: 1860, pct: 60, load: 1, readMbs: 0, writeMbs: 0 },
      ],
      topProcs: [
        { name: "Cyberpunk2077.exe", cpu: 31, memMb: 7420 },
        { name: "chrome.exe", cpu: 6, memMb: 1840 },
        { name: "Discord.exe", cpu: 2, memMb: 420 },
      ],
      cpuHistory: [36, 40, 42, 48, 45, 43, 44, 46, 41, 44],
      gpuHistory: [80, 84, 86, 89, 87, 90, 88, 86, 89, 88],
      ramHistory: [55, 56, 56, 57, 57, 58, 57, 57, 58, 57.5],
      netHistory: [1_200_000, 2_400_000, 4_850_000, 3_200_000, 5_100_000, 4_850_000],
    },
    media: {
      active: true,
      sessionId: "Spotify.exe",
      appName: "Spotify",
      title: "Nightcall",
      artist: "Kavinsky",
      album: "OutRun",
      status: "playing",
      positionMs: 92_000,
      durationMs: 258_000,
      thumbnail: null,
      canNext: true,
      canPrev: true,
    },
    audio: {
      masterVolume: 68,
      masterMuted: false,
      micAvailable: true,
      micVolume: 100,
      micMuted: false,
    },
    weather: {
      available: true,
      city: "Москва",
      temp: 18,
      feels: 17,
      condition: "Малооблачно",
      humidity: 54,
      wind: 11,
    },
    devices: [
      { name: "MX Master 3S", kind: "mouse", level: 82, charging: false },
      { name: "PRO X 2", kind: "headset", level: 64, charging: false },
    ],
    prayer: {
      available: true,
      nextName: "Магриб",
      nextTime: "19:42",
      remaining: "1ч 15м",
      city: "Москва",
    },
    ups: {
      available: false,
      status: "От сети",
      battery: 100,
      load: 28,
      runtimeMin: 24,
    },
  };
}
