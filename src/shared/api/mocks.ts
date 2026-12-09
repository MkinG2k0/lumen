import catalog from "../../../features.json";
import type { PanelLayout, PanelLive, PanelStreamStatus } from "@entities/panel";
import {
  DEFAULT_AI_ENDPOINT,
  DEFAULT_ZONES_PREFS,
  defaultUiTheme,
  type AiConfigStatus,
  type AudioSnapshot,
  type ChatThread,
  type ChatTurn,
  type Clip,
  type CursorStatus,
  type DebugSnapshot,
  type DeviceBattery,
  type UpsStatus,
  type DockPrefs,
  type DockSnapshot,
  type FeatureId,
  type Features,
  type GrokUsage,
  type KeyStatus,
  type MachineStats,
  type Note,
  type StartMenuPrefs,
  type WindowPrefs,
} from "@shared/model/types";
import type { HeadsetState, PeripheralInfo } from "@shared/model/peripherals";

function mockDefaultFeatures(): Features {
  const features = {} as Features;
  for (const entry of catalog) {
    features[entry.id as FeatureId] = entry.default;
  }
  return features;
}

function mockDefaultInstalled(): Features {
  const installed = {} as Features;
  for (const entry of catalog) {
    installed[entry.id as FeatureId] = entry.tier === "default" || entry.default;
  }
  return installed;
}

function mockDefaultDock(): DockPrefs {
  return {
    enabled: true,
    height: 52,
    icon: 22,
    radius: 14,
    opacity: 92,
    blur: true,
    margin: 8,
    gap: 2,
    start: true,
    search: false,
    label: true,
    labelLen: 18,
    date: true,
    seconds: false,
    hour24: false,
    lang: true,
    network: true,
    volume: true,
    tray: true,
    trayHidden: false,
    minimizeActive: true,
    preview: true,
    groupApps: true,
    overFullscreen: false,
    autoHide: false,
    showMs: 200,
    hideMs: 200,
    revealZone: 32,
    revealWidth: 100,
    peek: 0,
    monitor: "primary",
    appsEdge: "bottom",
    toolsPlace: "right",
    accentSystem: true,
    accent: "#EABB39",
    theme: "windows",
    customTheme: null,
  };
}

function mockDefaultStartMenu(): StartMenuPrefs {
  return {
    width: 680,
    height: 526,
    radius: 26,
    opacity: 88,
    blur: true,
    margin: 12,
    align: "center",
    pinnedCols: 6,
    collapsedRows: 3,
    iconSize: 38,
    allView: "categories",
    showRecommended: true,
    showViewSwitch: true,
    showAllSection: true,
    showSearch: false,
    quickDownloads: true,
    quickSettings: true,
    quickExplorer: false,
    quickDocuments: false,
    quickPictures: false,
    syncDockTheme: false,
    showPhone: false,
    theme: "glass",
    customTheme: null,
  };
}

export const sampleClips: Clip[] = [
  {
    id: "a",
    kind: "text",
    text: "Собрать панель так, чтобы она появлялась сверху и не спорила с тем, что уже на экране.",
    pinned: true,
    createdAt: Date.now() - 60_000,
  },
  {
    id: "b",
    kind: "text",
    text: "Alt+V открывает буфер. Alt+X прячет окно.",
    pinned: false,
    createdAt: Date.now() - 3_600_000,
  },
];

export const sampleNotes: Note[] = [
  { id: "n", text: "Проверить перевод снимка на русском интерфейсе Windows.", createdAt: Date.now() },
];

export const sampleStats: MachineStats = {
  cpu: 18,
  cpuName: "Intel Core i7-14700KF",
  cpuTemp: 42,
  cpuWatts: 36,
  cpuMhz: 4800,
  cores: [
    22, 18, 40, 12, 9, 15, 11, 8, 30, 6, 14, 20, 4, 28, 10, 16, 12, 8, 6, 18, 5, 9, 11, 7, 14, 3,
    8, 22,
  ],
  coreKinds: [],
  memUsed: 12_400_000_000,
  memTotal: 32_000_000_000,
  gpuName: "NVIDIA GeForce RTX 4080 SUPER",
  gpuLoad: 26,
  gpuTemp: 36,
  gpuWatts: 34,
  gpuMemUsed: 1_500_000_000,
  gpuMemTotal: 16_000_000_000,
  gpuMhz: 1005,
  netRxBps: 4_850_000,
  netTxBps: 620_000,
  netName: "Ethernet",
  netIp: "192.168.1.42",
  disks: [
    { mount: "C:\\", name: "System", fs: "NTFS", kind: "SSD", used: 412_000_000_000, total: 1_000_000_000_000, load: 14, readBps: 42_500_000, writeBps: 8_200_000 },
    { mount: "D:\\", name: "Projects", fs: "NTFS", kind: "SSD", used: 680_000_000_000, total: 2_000_000_000_000, load: 2, readBps: 1_200_000, writeBps: 0 },
  ],
  uptimeSecs: 36_000,
  nodeMem: 1_840_000_000,
  nodeTop: [
    { name: "Vite", cpu: 0, memory: 920_000_000, gpu: 0, gpuMem: 0 },
    { name: "TypeScript", cpu: 0, memory: 640_000_000, gpu: 0, gpuMem: 0 },
    { name: "ESLint", cpu: 0, memory: 180_000_000, gpu: 0, gpuMem: 0 },
    { name: "Playwright", cpu: 0, memory: 96_000_000, gpu: 0, gpuMem: 0 },
  ],
  cpuTop: [
    { name: "Cursor", cpu: 11, memory: 0, gpu: 0, gpuMem: 0 },
    { name: "Chrome", cpu: 6, memory: 0, gpu: 0, gpuMem: 0 },
    { name: "Signalrgb", cpu: 3, memory: 0, gpu: 0, gpuMem: 0 },
    { name: "Discord", cpu: 2, memory: 0, gpu: 0, gpuMem: 0 },
    { name: "Telegram", cpu: 2, memory: 0, gpu: 0, gpuMem: 0 },
    { name: "Steam", cpu: 1, memory: 0, gpu: 0, gpuMem: 0 },
  ],
  ramTop: [
    { name: "Chrome", cpu: 0, memory: 4_200_000_000, gpu: 0, gpuMem: 0 },
    { name: "Cursor", cpu: 0, memory: 2_100_000_000, gpu: 0, gpuMem: 0 },
    { name: "Browser", cpu: 0, memory: 1_400_000_000, gpu: 0, gpuMem: 0 },
    { name: "Telegram", cpu: 0, memory: 680_000_000, gpu: 0, gpuMem: 0 },
    { name: "Discord", cpu: 0, memory: 520_000_000, gpu: 0, gpuMem: 0 },
    { name: "Steam", cpu: 0, memory: 410_000_000, gpu: 0, gpuMem: 0 },
  ],
  gpuTop: [
    { name: "Chrome", cpu: 0, memory: 0, gpu: 14, gpuMem: 980_000_000 },
    { name: "Cursor", cpu: 0, memory: 0, gpu: 8, gpuMem: 420_000_000 },
    { name: "Nvidia overlay", cpu: 0, memory: 0, gpu: 0, gpuMem: 260_000_000 },
    { name: "Рабочий стол", cpu: 0, memory: 0, gpu: 16, gpuMem: 120_000_000 },
  ],
};

export const sampleUsage: GrokUsage = {
  usedPercent: 36,
  periodEnd: "2026-11-26T00:00:00Z",
  products: [
    { name: "Cursor", percent: 36 },
    { name: "GrokBot", percent: 0 },
  ],
  extraUsd: 0,
  extraCapUsd: null,
  creditUsd: 0,
};

export const sampleDebug: DebugSnapshot = {
  version: "0.9.1",
  os: "windows",
  arch: "x86_64",
  pid: 4242,
  root: String.raw`C:\Users\demo\AppData\Roaming\app.lumen.desktop`,
  exePath: String.raw`C:\Users\demo\lumen.exe`,
  openMode: "debug",
  pinned: false,
  closeOutside: false,
  autostart: false,
  hotkeyHints: true,
  theme: "graphite",
  windowW: 460,
  windowH: 640,
  obsidianPath: String.raw`C:\Notes\Vault`,
  features: Object.entries(mockDefaultFeatures()).map(([id, on]) => ({ id, on })),
  clips: 2,
  notes: 1,
  chats: 0,
  panelLinked: false,
  panelPort: null,
  panelPortPref: null,
  panelHost: "",
  panelFrameErr: null,
  shortcutError: null,
  windows: ["main:visible", "clipboard:hidden", "studio:hidden"],
  lumenProcessCount: 1,
  lumenMemory: 180_000_000,
  lumenCpu: 2.4,
  processes: [
    {
      pid: 4242,
      name: "lumen.exe",
      cpu: 2.4,
      memory: 180_000_000,
      path: String.raw`C:\Users\demo\lumen.exe`,
      selfProcess: true,
    },
  ],
  system: sampleStats,
  logs: [
    { at: Date.now() - 12_000, level: "info", message: "старт Lumen 0.9.1" },
    { at: Date.now() - 2_000, level: "info", message: "snapshot: lumen=1 mem=180000000 cpu=2.4%" },
  ],
  collectedAt: Date.now(),
};

export const sampleKey: KeyStatus = { saved: true, hint: "••••demo" };
export const sampleAi: AiConfigStatus = {
  saved: false,
  hint: "",
  endpoint: DEFAULT_AI_ENDPOINT,
};

export const sampleUps: UpsStatus = {
  charge: 100,
  online: true,
  onBattery: false,
  lowBattery: false,
  overload: false,
  boost: false,
  trim: false,
  calibrating: false,
  bypass: false,
  forcedShutdown: false,
  replaceBattery: false,
  voltage: 27,
  inputVoltage: 220,
  outputVoltage: 219,
  frequency: 50,
  temperature: 20.8,
  load: 22,
  watts: 264,
  mfr: "ExeGate",
  model: "SpecialPro Smart LLB-2000",
  serial: "",
  firmware: "V3.65",
  capacityAh: 9,
  beeperStatus: "enabled",
  inputVoltageFault: 0,
  upsType: "offline / line interactive",
  realpowerNominal: 1200,
  inputVoltageNominal: 220,
  inputFrequencyNominal: 50,
  inputCurrentNominal: 5,
  batteryVoltageNominal: 24,
  batteryVoltageHigh: 26,
  batteryVoltageLow: 20.8,
  delayShutdown: 30,
  delayStart: 180,
  driverName: "nutdrv_qx",
  driverVersion: "2.8.5",
  driverSubdriver: "cypress",
  driverProtocol: "Megatec 0.09",
  driverState: "quiet",
  driverPollInterval: 5,
  driverPollFreq: 30,
  vendorId: "0665",
  productId: "5161",
  commands: [
    "beeper.toggle",
    "load.off",
    "load.on",
    "shutdown.default",
    "shutdown.return",
    "shutdown.stayoff",
    "shutdown.stop",
    "test.battery.start",
    "test.battery.start.deep",
    "test.battery.start.quick",
    "test.battery.stop",
  ],
  rwVars: ["ups.delay.shutdown", "ups.delay.start"],
};

export const sampleDevices: DeviceBattery[] = [
  {
    id: "bt:001122334455",
    name: "AirPods Pro",
    kind: "earbuds",
    percent: 95,
    charging: false,
    source: "airpods",
    connected: true,
    leftPercent: 95,
    rightPercent: 95,
    casePercent: null,
  },
  {
    id: "logi:uid:c9e9d679",
    name: "MX Master 4",
    kind: "mouse",
    percent: 65,
    charging: false,
    source: "logitech",
    connected: true,
  },
  {
    id: "logi:uid:g304demo",
    name: "G304 Lightspeed Wireless",
    kind: "mouse",
    percent: 82,
    charging: false,
    source: "logitech",
    connected: true,
  },
  {
    id: "centurion:0af7",
    name: "PRO X 2 LIGHTSPEED",
    kind: "headset",
    percent: 76,
    charging: false,
    source: "logitech",
    connected: true,
  },
];

export const samplePeripherals: PeripheralInfo[] = [
  {
    id: "logi:uid:c9e9d679",
    legacyIds: ["logi:b042:0:00"],
    name: "MX Master 4",
    vendorId: 0x046d,
    productId: 0xc548,
    firmware: "RBM27.03_B0019",
    kind: "mouse",
    transport: "hidppBolt",
    protocolVersion: "4.5",
    features: [],
    capabilities: {
      battery: true,
      dpi: { extended: false, minDpi: 200, maxDpi: 8000, stepDpi: 50, discreteLevels: [], currentDpi: 800 },
      buttons: {
        count: 8,
        supportsDivert: true,
        supportsRawXy: true,
        supportsGestures: true,
        supportsGshift: true,
        controls: [
          { cid: 0x0050, tid: 0x0038, flags: 0x01, pos: 0, group: 1, gmask: 0x01, divertable: false, rawXy: false },
          { cid: 0x0051, tid: 0x0039, flags: 0x01, pos: 0, group: 1, gmask: 0x01, divertable: false, rawXy: false },
          { cid: 0x0052, tid: 0x003a, flags: 0x31, pos: 0, group: 2, gmask: 0x03, divertable: true, rawXy: true },
          { cid: 0x0053, tid: 0x003c, flags: 0x31, pos: 0, group: 2, gmask: 0x03, divertable: true, rawXy: true },
          { cid: 0x0056, tid: 0x003e, flags: 0x31, pos: 0, group: 2, gmask: 0x03, divertable: true, rawXy: true },
          { cid: 0x00c3, tid: 0x00a9, flags: 0x31, pos: 0, group: 2, gmask: 0x03, divertable: true, rawXy: true },
          { cid: 0x00c4, tid: 0x009d, flags: 0x31, pos: 0, group: 2, gmask: 0x03, divertable: true, rawXy: true },
          { cid: 0x01a0, tid: 0x019f, flags: 0x31, pos: 0, group: 2, gmask: 0x03, divertable: true, rawXy: true },
        ],
      },
      haptics: { featureId: 0x19b0, version: 0 },
      forceSensing: { changeable: true, defaultForce: 4988, minForce: 3990, maxForce: 6634, currentForce: 3990 },
      thumbWheel: { divert: true, invert: true },
      smartShift: { featureId: 0x2111, version: 1, tunableTorque: true, autoDisengageDefault: 15, defaultTorque: 75 },
      hiResWheel: true,
      easySwitch: 3,
      sidetone: false,
      autoSleep: false,
      micMuteStatus: false,
      readOnly: false,
    },
    telemetry: { percent: 65, charging: false, connected: true, wirelessActive: true },
  },
  {
    id: "logi:uid:g304demo",
    legacyIds: ["logi:c53f:2:01"],
    name: "G304 Lightspeed Wireless",
    vendorId: 0x046d,
    productId: 0xc53f,
    firmware: "MPM14.01_B0015",
    kind: "mouse",
    transport: "hidppLightspeed",
    protocolVersion: "4.2",
    features: [],
    capabilities: {
      battery: true,
      dpi: { extended: false, minDpi: 200, maxDpi: 12000, stepDpi: 50, discreteLevels: [], currentDpi: 800 },
      reportRate: [125, 250, 500, 1000],
      buttons: {
        count: 6,
        supportsDivert: true,
        supportsRawXy: false,
        supportsGestures: false,
        supportsGshift: true,
        controls: [
          { cid: 0x0101, tid: 1, flags: 0x31, pos: 1, group: 0, gmask: 0, divertable: true, rawXy: false },
          { cid: 0x0102, tid: 2, flags: 0x31, pos: 2, group: 0, gmask: 0, divertable: true, rawXy: false },
          { cid: 0x0103, tid: 3, flags: 0x31, pos: 3, group: 0, gmask: 0, divertable: true, rawXy: false },
          { cid: 0x0104, tid: 4, flags: 0x31, pos: 4, group: 0, gmask: 0, divertable: true, rawXy: false },
          { cid: 0x0105, tid: 5, flags: 0x31, pos: 5, group: 0, gmask: 0, divertable: true, rawXy: false },
          { cid: 0x0106, tid: 6, flags: 0x31, pos: 6, group: 0, gmask: 0, divertable: true, rawXy: false },
        ],
      },
      hiResWheel: false,
      onboardProfiles: { profileCount: 1 },
      sidetone: false,
      autoSleep: false,
      micMuteStatus: false,
      readOnly: false,
    },
    telemetry: { percent: 82, charging: false, connected: true, wirelessActive: true },
  },
  {
    id: "centurion:0af7",
    legacyIds: [],
    name: "Wireless Headset",
    vendorId: 0x046d,
    productId: 0x0af7,
    kind: "headset",
    transport: "centurion",
    protocolVersion: "Centurion",
    features: [],
    capabilities: {
      battery: true,
      hiResWheel: false,
      headsetEq: { bands: 5, minDb: -12, maxDb: 12 },
      sidetone: true,
      autoSleep: true,
      micMuteStatus: true,
      readOnly: false,
    },
    telemetry: { percent: 76, charging: false, connected: true, wirelessActive: true },
  },
  {
    id: "bt:001122334455",
    legacyIds: [],
    name: "AirPods Pro",
    kind: "earbuds",
    transport: "airpodsBle",
    features: [],
    capabilities: {
      battery: true,
      hiResWheel: false,
      sidetone: false,
      autoSleep: false,
      micMuteStatus: false,
      readOnly: true,
    },
    telemetry: { percent: 95, charging: false, connected: true, wirelessActive: true, leftPercent: 95, rightPercent: 95 },
  },
];

export const sampleHeadsetState: HeadsetState = {
  deviceId: "centurion:0af7",
  name: "PRO X 2 LIGHTSPEED",
  online: true,
  batteryPercent: 76,
  charging: false,
  eqEnabled: true,
  eqPresetId: "gaming_music",
  eqBands: [7, 4, -10, -12, -2],
  presets: [
    { id: "flat", name: "Плоский", bands: [0, 0, 0, 0, 0] },
    { id: "gaming_music", name: "Игры и музыка", bands: [7, 4, -10, -12, -2] },
    { id: "fps", name: "FPS / Шаги", bands: [-2, 0, 3, 5, 2] },
  ],
  sidetone: 0,
  autoSleepMinutes: 30,
  micVolume: 50,
  micMuted: false,
  hwMicMuted: false,
};

export const sampleCursor: CursorStatus = {
  running: true,
  processCount: 6,
  memoryMb: 980,
  plan: "premium",
  subscription: "active",
  autoPercent: 42,
  apiPercent: 18,
  totalPercent: 36,
  unlimited: false,
  cycleEnd: null,
  onDemand: "выключен",
  note: "Пример для предпросмотра в браузере. В окне Lumen здесь будут данные этой машины.",
};

export const samplePanelLive: PanelLive = {
  temp: 18,
  condition: "облачно",
  place: "Demo City",
  humidity: 64,
  feels: 17,
  wind: 4,
  uv: 2,
  devices: [],
  prayer: "05:26,11:37,14:37,16:19,17:42",
  printPct: 42,
  printLeft: 95,
  printName: "demo_part",
  printState: "run",
  printNozzle: 215,
  printBed: 58,
  printError: false,
  diskUsed: 400_000_000_000,
  diskTotal: 1_000_000_000_000,
  host: "PC",
  linked: false,
  frameJpeg: null,
  frameErr: "в браузере снимка с платы нет",
  page: 0,
  streamUrl: null,
  streamSeq: null,
  wifiSsid: null,
};

export const samplePanelStreamStatus: PanelStreamStatus = {
  url: "http://127.0.0.1:17865/frame.jpg",
  lanIp: "127.0.0.1",
  port: 17865,
  seq: 0,
  ageMs: null,
  bytes: 0,
  wifi: { ssid: "", pass: "" },
  page: 0,
};

export function samplePanelLayout(): PanelLayout {
  const opts = {
    showLabel: true,
    seconds: true,
    weekday: true,
    place: true,
    condition: true,
    humidity: true,
    feels: true,
    wind: true,
    uv: true,
    detail: true,
    temp: true,
    watts: true,
    bar: true,
    bytes: true,
    shape: "bar" as const,
    font: "inherit" as const,
    fontSize: 0,
    pe: true,
  };
  return {
    city: "",
    weatherLang: "ru",
    prayerMethod: 14,
    prayerSchool: 1,
    theme: { font: "consola", ink: "F4F4F5", bg: "09090B", card: "101012", accent: "D5DDD0" },
    chrome: { header: true, title: true, dots: true, clock: true },
    pages: [
      {
        title: "Время",
        widgets: [
          { kind: "clock", col: 0, row: 0, w: 4, h: 2, label: "", opts },
          { kind: "date", col: 0, row: 2, w: 2, h: 1, label: "", opts },
          { kind: "uptime", col: 2, row: 2, w: 2, h: 1, label: "", opts },
          { kind: "weather", col: 0, row: 3, w: 4, h: 1, label: "", opts },
          { kind: "prayer", col: 0, row: 4, w: 4, h: 2, label: "", opts },
        ],
      },
      {
        title: "Нагрузка",
        widgets: [
          { kind: "cpu", col: 0, row: 0, w: 2, h: 2, label: "", opts },
          { kind: "gpu", col: 2, row: 0, w: 2, h: 2, label: "", opts },
          { kind: "ram", col: 0, row: 2, w: 2, h: 2, label: "", opts },
          { kind: "vram", col: 2, row: 2, w: 2, h: 2, label: "", opts },
          { kind: "disk", col: 0, row: 4, w: 2, h: 2, label: "", opts },
          { kind: "board", col: 2, row: 4, w: 2, h: 2, label: "", opts },
        ],
      },
    ],
  };
}

let browserPrefs: WindowPrefs = {
  closeOutside: false,
  pinned: false,
  autostart: false,
  hotkeyHints: true,
  rememberLastMode: false,
  lastMode: "home",
  w: 460,
  h: 640,
  windowPosition: "top-center",
  windowMonitor: "cursor",
  windowMargin: 16,
  features: mockDefaultFeatures(),
  installedFeatures: mockDefaultInstalled(),
  extensionSettings: {},
  obsidianPath: "",
  obsidianAppendLast: true,
  loadColorApps: false,
  taskbarShown: true,
  winMenu: true,
  dock: mockDefaultDock(),
  startMenu: mockDefaultStartMenu(),
  theme: defaultUiTheme(),
  clipboardLayout: "grid",
  clipboardCloseOnPaste: true,
  audioFollowPlug: true,
  audioVolumeOsd: false,
  hotkeys: {},
  welcomed: true,
  panelIgnoredPorts: [],
  ups: {
    host: "127.0.0.1",
    port: 3493,
    name: "exegate",
    pollMs: 5000,
    user: "",
    password: "",
  },
  upsShowTemperature: false,
  zones: { ...DEFAULT_ZONES_PREFS },
};

export function getSampleWindowPrefs(): WindowPrefs {
  return browserPrefs;
}

export function patchSampleWindowPrefs(patch: Partial<WindowPrefs>): WindowPrefs {
  browserPrefs = { ...browserPrefs, ...patch };
  return browserPrefs;
}

export function mockInstallExtension(id: FeatureId): WindowPrefs {
  const installedFeatures = {
    ...(browserPrefs.installedFeatures ?? mockDefaultInstalled()),
    [id]: true,
  };
  const features = {
    ...browserPrefs.features,
    [id]: true,
  };
  browserPrefs = { ...browserPrefs, installedFeatures, features };
  return browserPrefs;
}

export function mockUninstallExtension(id: FeatureId): WindowPrefs {
  const entry = catalog.find((item) => item.id === id);
  if (entry && entry.tier !== "store") {
    throw new Error("Базовое расширение нельзя удалить — его можно выключить");
  }
  const installedFeatures = {
    ...(browserPrefs.installedFeatures ?? mockDefaultInstalled()),
    [id]: false,
  };
  const features = {
    ...browserPrefs.features,
    [id]: false,
  };
  browserPrefs = { ...browserPrefs, installedFeatures, features };
  return browserPrefs;
}

export function mockSetExtensionSetting(extId: FeatureId, key: string, value: unknown): WindowPrefs {
  const patch: Partial<WindowPrefs> = {};
  if (extId === "obsidian" && key === "appendLast") {
    patch.obsidianAppendLast = Boolean(value);
  } else if (extId === "obsidian" && key === "vaultPath") {
    patch.obsidianPath = String(value ?? "");
  } else if (extId === "clipboard" && key === "layout") {
    patch.clipboardLayout = String(value ?? "grid");
  } else if (extId === "clipboard" && key === "closeOnPaste") {
    patch.clipboardCloseOnPaste = Boolean(value);
  } else if (extId === "audio" && key === "followPlug") {
    patch.audioFollowPlug = Boolean(value);
  } else if (extId === "load" && key === "colorApps") {
    patch.loadColorApps = Boolean(value);
  } else if (extId === "ups" && key === "showTemperature") {
    patch.upsShowTemperature = Boolean(value);
  } else {
    const prev = browserPrefs.extensionSettings ?? {};
    patch.extensionSettings = {
      ...prev,
      [extId]: {
        ...(prev[extId] ?? {}),
        [key]: value,
      },
    };
  }
  return patchSampleWindowPrefs(patch);
}

export const sampleAudioSnapshot: AudioSnapshot = {
  devices: [],
  sessions: [],
  master: 0,
  masterMuted: false,
  inputDevices: [],
  micLevel: 0,
  micMuted: false,
  followPlug: true,
};

export const sampleDockSnapshot: DockSnapshot = {
  apps: [],
  tray: [],
  lang: "РУС",
  online: true,
  volume: 40,
  muted: false,
  micAvailable: true,
  micMuted: false,
  accent: "#EABB39",
  fullscreen: false,
};

const CHAT_STORE = "lumen.chats";

function emptyChat(): ChatThread {
  return { id: `c${Date.now().toString(36)}`, title: "Новый", updatedAt: Date.now(), messages: [] };
}

export function readChats(): ChatThread[] {
  try {
    const raw = localStorage.getItem(CHAT_STORE);
    if (raw) {
      const parsed = JSON.parse(raw) as ChatThread[];
      if (parsed.length > 0) return parsed;
    }
  } catch {
    /* ниже создаём пустой чат */
  }
  const created = [emptyChat()];
  localStorage.setItem(CHAT_STORE, JSON.stringify(created));
  return created;
}

function writeChats(chats: ChatThread[], activeId: string): ChatTurn {
  const next = chats.length > 0 ? chats : [emptyChat()];
  localStorage.setItem(CHAT_STORE, JSON.stringify(next));
  return { chats: next, activeId: activeId || next[0].id };
}

export function browserNew(): ChatTurn {
  const chats = readChats();
  const blank = chats.find((chat) => chat.messages.length === 0);
  if (blank) return { chats, activeId: blank.id };
  const created = emptyChat();
  return writeChats([created, ...chats], created.id);
}

export function browserDelete(id: string): ChatTurn {
  const next = readChats().filter((chat) => chat.id !== id);
  const saved = next.length > 0 ? next : [emptyChat()];
  return writeChats(saved, saved[0].id);
}

export function browserSend(id: string, text: string, images: string[]): ChatTurn {
  const chats = readChats();
  const chat = chats.find((item) => item.id === id) ?? chats[0];
  const now = Date.now();
  chat.messages.push({ id: `m${now}`, role: "user", text, images, createdAt: now });
  chat.messages.push({
    id: `a${now}`,
    role: "assistant",
    text: "В браузере Grok не отвечает. В окне Lumen чат идёт с ключом из настроек.",
    images: [],
    createdAt: now,
  });
  if (chat.title === "Новый") {
    const line = text.trim().split(/\s+/).join(" ");
    chat.title = (line || (images.length > 0 ? "Фото" : "Новый")).slice(0, 42);
  }
  chat.updatedAt = now;
  return writeChats(chats, chat.id);
}
