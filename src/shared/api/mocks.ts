import catalog from "../../../features.json";
import type { PanelLayout, PanelLive, PanelStreamStatus } from "@entities/panel";
import {
  DEFAULT_AI_ENDPOINT,
  DEFAULT_PRAYER_PREFS,
  DEFAULT_WEATHER_PREFS,
  DEFAULT_ZONES_PREFS,
  defaultUiTheme,
  type AiConfigStatus,
  type AudioSnapshot,
  type ChatThread,
  type ChatTurn,
  type Clip,
  type DebugSnapshot,
  type DeviceBattery,
  type PrayerPrefs,
  type PrayerStatus,
  type WeatherCitySuggestion,
  type WeatherPrefs,
  type WeatherStatus,
  type UpsStatus,
  type DockPrefs,
  type DockSnapshot,
  type FeatureId,
  type Features,
  type FansLiveSnapshot,
  type HwMonSnapshot,
  type MachineStats,
  type MediaSnapshot,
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
    sensors: false,
    ups: true,
    minimizeActive: true,
    preview: true,
    previewRam: true,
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
    style: "floating",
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
    showMedia: false,
    showCalendar: false,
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
  diskTop: [
    { name: "Cursor", cpu: 0, memory: 0, gpu: 0, gpuMem: 0, diskBps: 3_400_000 },
    { name: "Chrome", cpu: 0, memory: 0, gpu: 0, gpuMem: 0, diskBps: 1_100_000 },
    { name: "Steam", cpu: 0, memory: 0, gpu: 0, gpuMem: 0, diskBps: 420_000 },
  ],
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
  closeOutside: true,
  autostart: false,
  hotkeyHints: false,
  theme: "midnight",
  windowW: 540,
  windowH: 800,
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
  windows: ["main:visible", "dock:visible", "dock-tools:visible", "start-menu:hidden"],
  windowDetails: [
    { label: "main", visible: true, width: 540, height: 800 },
    { label: "dock", visible: true, width: 520, height: 52 },
    { label: "dock-tools", visible: true, width: 280, height: 52 },
    { label: "start-menu", visible: false, width: 712, height: 558 },
  ],
  modules: [
    {
      id: "webview-renderer",
      label: "WebView2 Renderer (UI/JS)",
      category: "webview",
      active: true,
      memoryBytes: 240_000_000,
      cpuPct: 0.4,
      detail: "4 окон (3 вид., 1 скр.)",
    },
    {
      id: "lumen-core",
      label: "Lumen Core (Rust)",
      category: "process",
      active: true,
      memoryBytes: 120_000_000,
      cpuPct: 1.2,
      detail: "PID 4242",
    },
  ],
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
      role: "Lumen Core",
    },
  ],
  system: sampleStats,
  logs: [
    { at: Date.now() - 12_000, level: "info", message: "старт Lumen 0.9.1" },
    { at: Date.now() - 2_000, level: "info", message: "snapshot: lumen=1 mem=180000000 cpu=2.4%" },
  ],
  collectedAt: Date.now(),
};

export const sampleAi: AiConfigStatus = {
  saved: false,
  hint: "",
  endpoint: DEFAULT_AI_ENDPOINT,
  model: "",
};

export const samplePrayerPrefs: PrayerPrefs = { ...DEFAULT_PRAYER_PREFS };

export const samplePrayerStatus: PrayerStatus = {
  dateKey: "2026-12-10",
  place: "Москва",
  timezone: "Europe/Moscow",
  hijriDate: "20 Jumada Al-Thani 1448",
  sunrise: "08:46",
  timings: {
    fajr: "06:40",
    dhuhr: "12:24",
    asr: "14:02",
    maghrib: "15:57",
    isha: "17:48",
  },
  nextPrayer: "maghrib",
  nextTime: "15:57",
  remainingSeconds: 2400,
  error: null,
  showInToolbar: true,
  toolbarShowCountdown: true,
};

export const sampleWeatherPrefs: WeatherPrefs = {
  ...DEFAULT_WEATHER_PREFS,
  city: "Москва",
  country: "Россия",
  lat: 55.7558,
  lon: 37.6173,
  timezone: "Europe/Moscow",
};

export const sampleWeatherCities: WeatherCitySuggestion[] = [
  { name: "Москва", admin1: "Москва", country: "Россия", lat: 55.7558, lon: 37.6173, timezone: "Europe/Moscow" },
  { name: "Санкт-Петербург", admin1: "Санкт-Петербург", country: "Россия", lat: 59.9343, lon: 30.3351, timezone: "Europe/Moscow" },
  { name: "Казань", admin1: "Татарстан", country: "Россия", lat: 55.7961, lon: 49.1064, timezone: "Europe/Moscow" },
];

export const sampleWeatherStatus: WeatherStatus = {
  place: "Москва",
  timezone: "Europe/Moscow",
  updatedAt: "18:00",
  unit: "c",
  current: {
    temp: 14.2,
    feelsLike: 12.6,
    weatherCode: 2,
    isDay: true,
    uvIndex: 3.4,
    rainChance: 45,
    precipitationMm: 0.2,
    windSpeedKmh: 14.5,
    windDirDeg: 220,
    humidity: 68,
    pressureHpa: 1014.2,
  },
  hourly: Array.from({ length: 24 }, (_, i) => {
    const hour = (18 + i) % 24;
    const isDay = hour >= 7 && hour <= 19;
    const rain = i >= 1 && i <= 5 ? [45, 65, 75, 55, 30][i - 1] : 10 + ((i * 7) % 25);
    const uv = isDay ? Math.max(0.5, Number((5.4 - Math.abs(hour - 13) * 0.85).toFixed(1))) : 0;
    const temp = Number((14 - Math.sin((i / 24) * Math.PI * 2) * 3.5).toFixed(1));
    const code = rain >= 60 ? 61 : rain >= 40 ? 51 : isDay ? 2 : 1;
    return {
      time: `2026-12-14T${String(hour).padStart(2, "0")}:00`,
      hourLabel: `${String(hour).padStart(2, "0")}:00`,
      temp,
      rainChance: rain,
      precipitationMm: rain >= 60 ? 1.2 : 0,
      uvIndex: uv,
      weatherCode: code,
      isDay,
    };
  }),
  daily: [
    { date: "2026-12-14", weatherCode: 61, tempMin: 9.2, tempMax: 16.4, rainChanceMax: 75, precipitationMm: 3.4, uvIndexMax: 5.2, sunrise: "08:45", sunset: "16:02" },
    { date: "2026-12-15", weatherCode: 2, tempMin: 10.1, tempMax: 18.8, rainChanceMax: 15, precipitationMm: 0.0, uvIndexMax: 6.1, sunrise: "08:46", sunset: "16:02" },
    { date: "2026-12-16", weatherCode: 0, tempMin: 11.4, tempMax: 20.5, rainChanceMax: 5, precipitationMm: 0.0, uvIndexMax: 6.8, sunrise: "08:47", sunset: "16:02" },
    { date: "2026-12-17", weatherCode: 63, tempMin: 8.5, tempMax: 14.2, rainChanceMax: 85, precipitationMm: 8.6, uvIndexMax: 3.1, sunrise: "08:48", sunset: "16:03" },
    { date: "2026-12-18", weatherCode: 3, tempMin: 7.0, tempMax: 12.8, rainChanceMax: 35, precipitationMm: 0.6, uvIndexMax: 2.9, sunrise: "08:49", sunset: "16:03" },
    { date: "2026-12-19", weatherCode: 1, tempMin: 8.8, tempMax: 15.9, rainChanceMax: 10, precipitationMm: 0.0, uvIndexMax: 5.0, sunrise: "08:50", sunset: "16:03" },
    { date: "2026-12-20", weatherCode: 80, tempMin: 9.4, tempMax: 16.1, rainChanceMax: 60, precipitationMm: 2.8, uvIndexMax: 4.4, sunrise: "08:50", sunset: "16:04" },
  ],
  error: null,
  showInToolbar: true,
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
  closeOutside: true,
  pinned: false,
  autostart: false,
  hotkeyHints: false,
  rememberLastMode: true,
  lastMode: "home",
  w: 540,
  h: 800,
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
  audioVolumeOsdStyle: "bar",
  audioVolumeOsdSide: "left",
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

export const sampleHwMon: HwMonSnapshot = {
  ts: Date.now(),
  connected: true,
  elevated: true,
  helperFound: true,
  motherboardDetected: true,
  ring0Open: true,
  driverStatus: null,
  error: null,
  hardware: [
    {
      id: "/lpc/nct6687d",
      parentId: "/motherboard",
      name: "Nuvoton NCT6687D",
      hardwareType: "SuperIO",
      sensors: [
        {
          id: "/lpc/nct6687d/temperature/0",
          hardwareId: "/lpc/nct6687d",
          hardwareName: "Nuvoton NCT6687D",
          hardwareType: "SuperIO",
          name: "CPU",
          sensorType: "Temperature",
          unit: "°C",
          index: 0,
          defaultHidden: false,
          value: 54.0,
          min: 39.0,
          max: 78.0,
          avg: 52.3,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
        {
          id: "/lpc/nct6687d/temperature/1",
          hardwareId: "/lpc/nct6687d",
          hardwareName: "Nuvoton NCT6687D",
          hardwareType: "SuperIO",
          name: "System",
          sensorType: "Temperature",
          unit: "°C",
          index: 1,
          defaultHidden: false,
          value: 36.0,
          min: 32.0,
          max: 41.0,
          avg: 35.4,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
        {
          id: "/lpc/nct6687d/fan/0",
          hardwareId: "/lpc/nct6687d",
          hardwareName: "Nuvoton NCT6687D",
          hardwareType: "SuperIO",
          name: "CPU Fan",
          sensorType: "Fan",
          unit: "RPM",
          index: 0,
          defaultHidden: false,
          value: 810,
          min: 760,
          max: 1450,
          avg: 840,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
        {
          id: "/lpc/nct6687d/fan/1",
          hardwareId: "/lpc/nct6687d",
          hardwareName: "Nuvoton NCT6687D",
          hardwareType: "SuperIO",
          name: "Pump Fan",
          sensorType: "Fan",
          unit: "RPM",
          index: 1,
          defaultHidden: false,
          value: 920,
          min: 840,
          max: 1850,
          avg: 950,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
        {
          id: "/lpc/nct6687d/control/0",
          hardwareId: "/lpc/nct6687d",
          hardwareName: "Nuvoton NCT6687D",
          hardwareType: "SuperIO",
          name: "CPU Fan",
          sensorType: "Control",
          unit: "%",
          index: 0,
          defaultHidden: false,
          value: 28,
          min: 15,
          max: 80,
          avg: 29,
          sampleCount: 40,
          hasControl: true,
          controlId: "/lpc/nct6687d/control/0",
          controlMin: 0,
          controlMax: 100,
          controlMode: "Software",
          softwareValue: 28,
        },
        {
          id: "/lpc/nct6687d/control/1",
          hardwareId: "/lpc/nct6687d",
          hardwareName: "Nuvoton NCT6687D",
          hardwareType: "SuperIO",
          name: "Pump Fan",
          sensorType: "Control",
          unit: "%",
          index: 1,
          defaultHidden: false,
          value: 30,
          min: 15,
          max: 80,
          avg: 30,
          sampleCount: 40,
          hasControl: true,
          controlId: "/lpc/nct6687d/control/1",
          controlMin: 0,
          controlMax: 100,
          controlMode: "Software",
          softwareValue: 30,
        },
      ],
    },
    {
      id: "/intelcpu/0",
      parentId: null,
      name: "Intel Core i7-14700KF",
      hardwareType: "Cpu",
      sensors: [
        {
          id: "/intelcpu/0/temperature/24",
          hardwareId: "/intelcpu/0",
          hardwareName: "Intel Core i7-14700KF",
          hardwareType: "Cpu",
          name: "CPU Package",
          sensorType: "Temperature",
          unit: "°C",
          index: 24,
          defaultHidden: false,
          value: 58.0,
          min: 38.0,
          max: 82.0,
          avg: 54.1,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
        {
          id: "/intelcpu/0/temperature/2",
          hardwareId: "/intelcpu/0",
          hardwareName: "Intel Core i7-14700KF",
          hardwareType: "Cpu",
          name: "CPU Core #1",
          sensorType: "Temperature",
          unit: "°C",
          index: 2,
          defaultHidden: false,
          value: 53.0,
          min: 34.0,
          max: 79.0,
          avg: 49.5,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
        {
          id: "/intelcpu/0/power/0",
          hardwareId: "/intelcpu/0",
          hardwareName: "Intel Core i7-14700KF",
          hardwareType: "Cpu",
          name: "CPU Package",
          sensorType: "Power",
          unit: "W",
          index: 0,
          defaultHidden: false,
          value: 46.2,
          min: 12.1,
          max: 168.4,
          avg: 42.0,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
      ],
    },
    {
      id: "/gpu-nvidia/0",
      parentId: null,
      name: "NVIDIA GeForce RTX 4080 SUPER",
      hardwareType: "GpuNvidia",
      sensors: [
        {
          id: "/gpu-nvidia/0/temperature/0",
          hardwareId: "/gpu-nvidia/0",
          hardwareName: "NVIDIA GeForce RTX 4080 SUPER",
          hardwareType: "GpuNvidia",
          name: "GPU Core",
          sensorType: "Temperature",
          unit: "°C",
          index: 0,
          defaultHidden: false,
          value: 35.0,
          min: 31.0,
          max: 68.0,
          avg: 36.2,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
        {
          id: "/gpu-nvidia/0/temperature/2",
          hardwareId: "/gpu-nvidia/0",
          hardwareName: "NVIDIA GeForce RTX 4080 SUPER",
          hardwareType: "GpuNvidia",
          name: "GPU Hot Spot",
          sensorType: "Temperature",
          unit: "°C",
          index: 2,
          defaultHidden: false,
          value: 43.5,
          min: 38.0,
          max: 79.0,
          avg: 44.1,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
        {
          id: "/gpu-nvidia/0/fan/1",
          hardwareId: "/gpu-nvidia/0",
          hardwareName: "NVIDIA GeForce RTX 4080 SUPER",
          hardwareType: "GpuNvidia",
          name: "GPU Fan",
          sensorType: "Fan",
          unit: "RPM",
          index: 1,
          defaultHidden: false,
          value: 0,
          min: 0,
          max: 1450,
          avg: 120,
          sampleCount: 40,
          hasControl: false,
          controlId: null,
          controlMin: null,
          controlMax: null,
          controlMode: null,
          softwareValue: null,
        },
        {
          id: "/gpu-nvidia/0/control/1",
          hardwareId: "/gpu-nvidia/0",
          hardwareName: "NVIDIA GeForce RTX 4080 SUPER",
          hardwareType: "GpuNvidia",
          name: "GPU Fan",
          sensorType: "Control",
          unit: "%",
          index: 1,
          defaultHidden: false,
          value: 0,
          min: 0,
          max: 70,
          avg: 10,
          sampleCount: 40,
          hasControl: true,
          controlId: "/gpu-nvidia/0/control/1",
          controlMin: 0,
          controlMax: 100,
          controlMode: "Default",
          softwareValue: 0,
        },
      ],
    },
  ],
};

export const sampleFansLive: FansLiveSnapshot = {
  masterEnabled: true,
  connected: true,
  elevated: true,
  motherboardDetected: true,
  ring0Open: true,
  driverStatus: null,
  lastError: null,
  config: {
    __VERSION__: "227",
    MasterEnabled: true,
    Main: {
      Fahrenheit: false,
      HideCalibration: false,
      HideFanSpeedCards: false,
      ShowHiddenCards: false,
      CustomSensors: [
        {
          Identifier: "Time/Time Average",
          IsHidden: false,
          Name: "Time Average",
          SelectedTempSource: {
            Identifier: "/lpc/nct6687d/temperature/0",
            IsHidden: false,
            Name: "CPU",
            NickName: "CPU",
          },
          SelectedTime: 10,
        },
      ],
      FanCurves: [
        {
          CommandMode: 0,
          HysteresisConfig: {
            HysteresisValueDown: 2,
            HysteresisValueUp: 2,
            IgnoreHysteresisAtLimits: true,
            ResponseTimeDown: 3,
            ResponseTimeUp: 3,
          },
          IsHidden: false,
          MaximumCommand: 80,
          MaximumTemperature: 90,
          MinimumTemperature: 45,
          Name: "CPU",
          Points: ["45,15", "60.5,21", "75,35.4", "84.6,58.6", "90,80"],
          SelectedTempSource: {
            Identifier: "Time/Time Average",
            IsHidden: false,
            Name: "Time Average",
            SelectedTime: 10,
          },
        },
        {
          CommandMode: 0,
          HysteresisConfig: {
            HysteresisValueDown: 2,
            HysteresisValueUp: 2,
            IgnoreHysteresisAtLimits: true,
            ResponseTimeDown: 1,
            ResponseTimeUp: 1,
          },
          IsHidden: false,
          MaximumCommand: 80,
          MaximumTemperature: 80,
          MinimumTemperature: 30,
          Name: "GPU",
          Points: ["45,30", "60.4,35.9", "73.4,56.4", "80,80"],
          SelectedTempSource: {
            Identifier: "/gpu-nvidia/0/temperature/0",
            IsHidden: false,
            Name: "GPU Core",
            NickName: "GPU",
          },
        },
      ],
      FanSensors: [
        { Identifier: "/lpc/nct6687d/fan/0", IsHidden: false, Name: "CPU Fan", NickName: "CPU Fan" },
        { Identifier: "/lpc/nct6687d/fan/1", IsHidden: false, Name: "Pump Fan", NickName: "Pump Fan" },
        { Identifier: "/gpu-nvidia/0/fan/1", IsHidden: false, Name: "GPU Fan", NickName: "GPU Fan" },
      ],
      Controls: [
        {
          Calibration: [
            [0, 804],
            [30, 808],
            [50, 1177],
            [100, 1916],
          ],
          Enable: true,
          Identifier: "/lpc/nct6687d/control/0",
          IsHidden: false,
          ManualControl: false,
          ManualControlValue: 50,
          MinimumPercent: 0,
          Name: "CPU Fan",
          NickName: "CPU Fan",
          PairedFanSensor: {
            Identifier: "/lpc/nct6687d/fan/0",
            IsHidden: false,
            Name: "CPU Fan",
            NickName: "CPU Fan",
          },
          SelectedCommandStepDown: 8,
          SelectedCommandStepUp: 8,
          SelectedFanCurve: {
            CommandMode: 0,
            HysteresisConfig: {
              HysteresisValueDown: 2,
              HysteresisValueUp: 2,
              IgnoreHysteresisAtLimits: true,
              ResponseTimeDown: 3,
              ResponseTimeUp: 3,
            },
            IsHidden: false,
            MaximumCommand: 80,
            MaximumTemperature: 90,
            MinimumTemperature: 45,
            Name: "CPU",
            Points: ["45,15", "60.5,21", "75,35.4", "84.6,58.6", "90,80"],
            SelectedTempSource: {
              Identifier: "Time/Time Average",
              IsHidden: false,
              Name: "Time Average",
            },
          },
          SelectedOffset: 0,
          SelectedStart: 0,
          SelectedStop: 0,
        },
      ],
    },
  },
  controls: [
    {
      identifier: "/lpc/nct6687d/control/0",
      targetPercent: 26.1,
      appliedPercent: 26.1,
      rpm: 810,
      temp: 54.0,
      activeCurveName: "CPU",
      calibrating: false,
      calibrationProgress: null,
      softwareActive: true,
    },
  ],
  fanSensors: [
    { identifier: "/lpc/nct6687d/fan/0", rpm: 810 },
    { identifier: "/lpc/nct6687d/fan/1", rpm: 920 },
    { identifier: "/gpu-nvidia/0/fan/1", rpm: 0 },
  ],
  curves: [
    { name: "CPU", temp: 54.0, acceptedTemp: 54.0, outputPercent: 26.1 },
    { name: "GPU", temp: 35.0, acceptedTemp: 35.0, outputPercent: 30.0 },
  ],
  customSensors: [{ identifier: "Time/Time Average", name: "Time Average", value: 54.0 }],
};

export const sampleHudTelemetry: import("@shared/model/types").HudTelemetrySnapshot = {
  etwStatus: "running",
  etwError: null,
  elevated: true,
  targetPid: 18420,
  targetProcess: "Cyberpunk2077.exe",
  graphicsApi: "DXGI",
  fps: 118.4,
  avgFps: 114.2,
  minFps: 76.5,
  maxFps: 144.0,
  low1Fps: 92.3,
  low01Fps: 79.8,
  frametimeMs: 8.45,
  frametimeHistory: [
    8.2, 8.4, 8.1, 8.6, 8.3, 8.9, 8.2, 8.5, 11.4, 8.4, 8.2, 8.3, 8.5, 8.1, 8.6, 8.4, 8.2, 13.8,
    8.5, 8.3, 8.1, 8.4, 8.2, 8.6, 8.3, 8.5, 8.2, 8.4, 8.1, 8.5, 8.3, 8.4,
  ],
  frameCount: 14280,
  sessionSecs: 742,
};

export const sampleHudProcesses: import("@shared/model/types").HudProcessInfo[] = [
  { pid: 18420, name: "Cyberpunk2077.exe", title: "Cyberpunk 2077", ignored: false },
  { pid: 9412, name: "cs2.exe", title: "Counter-Strike 2", ignored: false },
  { pid: 4120, name: "chrome.exe", title: "Google Chrome", ignored: true },
];

export const sampleHudMonitors: import("@shared/model/types").HudMonitorInfo[] = [
  {
    id: "monitor:0",
    name: "DISPLAY1 (2560×1440)",
    width: 2560,
    height: 1440,
    x: 0,
    y: 0,
    scale: 1,
    primary: true,
  },
];

function mockRingLeds(count: number) {
  return Array.from({ length: count }, (_, i) => {
    const a = -Math.PI / 2 + (i / count) * Math.PI * 2;
    return { index: i, name: `Ring LED ${i + 1}`, lx: 0.5 + 0.42 * Math.cos(a), ly: 0.5 + 0.42 * Math.sin(a) };
  });
}

function mockLinearLeds(count: number, vertical = false) {
  return Array.from({ length: count }, (_, i) => {
    const t = count <= 1 ? 0.5 : i / (count - 1);
    return { index: i, name: `LED ${i + 1}`, lx: vertical ? 0.5 : t, ly: vertical ? t : 0.5 };
  });
}

function mockMatrixLeds(cols: number, rows: number) {
  const out: { index: number; name: string; lx: number; ly: number }[] = [];
  let idx = 0;
  for (let r = 0; r < rows; r += 1) {
    for (let c = 0; c < cols; c += 1) {
      out.push({
        index: idx,
        name: `Zone ${r + 1}:${c + 1}`,
        lx: cols <= 1 ? 0.5 : c / (cols - 1),
        ly: rows <= 1 ? 0.5 : r / (rows - 1),
      });
      idx += 1;
    }
  }
  return out;
}

export const sampleRgbLive: import("@shared/model/types").RgbLiveSnapshot = {
  ts: Date.now(),
  openrgbConnected: false,
  openrgbVersion: null,
  openrgbExeFound: true,
  openrgbError: null,
  conflicts: [],
  telemetryTempC: 54,
  telemetryLoadPct: 32,
  devices: [
    {
      id: "virtual:fan-top",
      name: "ARGB Fan 120 (Top)",
      vendor: "Lumen Virtual",
      deviceType: "cooler",
      transport: "virtual",
      topology: "ring",
      hasDirectMode: true,
      leds: mockRingLeds(16),
    },
    {
      id: "virtual:fan-bottom",
      name: "ARGB Fan 120 (Bottom)",
      vendor: "Lumen Virtual",
      deviceType: "cooler",
      transport: "virtual",
      topology: "ring",
      hasDirectMode: true,
      leds: mockRingLeds(16),
    },
    {
      id: "virtual:ram-a2",
      name: "DDR5 RGB (DIMM A2)",
      vendor: "Lumen Virtual",
      deviceType: "dram",
      transport: "virtual",
      topology: "linear",
      hasDirectMode: true,
      leds: mockLinearLeds(8, true),
    },
    {
      id: "virtual:ram-b2",
      name: "DDR5 RGB (DIMM B2)",
      vendor: "Lumen Virtual",
      deviceType: "dram",
      transport: "virtual",
      topology: "linear",
      hasDirectMode: true,
      leds: mockLinearLeds(8, true),
    },
    {
      id: "virtual:gpu-bar",
      name: "GPU ARGB Lightbar",
      vendor: "Lumen Virtual",
      deviceType: "gpu",
      transport: "virtual",
      topology: "linear",
      hasDirectMode: true,
      leds: mockLinearLeds(16, false),
    },
    {
      id: "virtual:keyboard-tkl",
      name: "RGB Keyboard TKL",
      vendor: "Lumen Virtual",
      deviceType: "keyboard",
      transport: "virtual",
      topology: "matrix",
      matrixCols: 6,
      matrixRows: 3,
      hasDirectMode: true,
      leds: mockMatrixLeds(6, 3),
    },
    {
      id: "virtual:mouse-pro",
      name: "RGB Gaming Mouse",
      vendor: "Lumen Virtual",
      deviceType: "mouse",
      transport: "virtual",
      topology: "linear",
      hasDirectMode: true,
      leds: mockLinearLeds(4, true),
    },
  ],
  config: {
    version: 1,
    masterEnabled: true,
    masterBrightness: 85,
    fps: 30,
    blackoutOnExit: false,
    virtualRig: true,
    openrgb: {
      enabled: true,
      host: "127.0.0.1",
      port: 6742,
      exePath: null,
    },
    wled: [],
    activeEffect: {
      kind: "rainbow_wave",
      speed: 1,
      scale: 1,
      angleDeg: 45,
      primaryColor: [0, 229, 255],
      secondaryColor: [168, 85, 247],
      accentColor: [244, 63, 94],
      tempSource: "max",
      saturationBoost: 1.3,
      smoothing: 0.65,
    },
    placements: {
      "virtual:fan-top": {
        deviceId: "virtual:fan-top",
        x: 52,
        y: 52,
        width: 52,
        height: 52,
        scale: 1,
        rotationDeg: 0,
        flipX: false,
        flipY: false,
        enabled: true,
        brightness: 100,
        topologyOverride: null,
      },
      "virtual:fan-bottom": {
        deviceId: "virtual:fan-bottom",
        x: 52,
        y: 124,
        width: 52,
        height: 52,
        scale: 1,
        rotationDeg: 0,
        flipX: false,
        flipY: false,
        enabled: true,
        brightness: 100,
        topologyOverride: null,
      },
      "virtual:ram-a2": {
        deviceId: "virtual:ram-a2",
        x: 118,
        y: 66,
        width: 18,
        height: 68,
        scale: 1,
        rotationDeg: 0,
        flipX: false,
        flipY: false,
        enabled: true,
        brightness: 100,
        topologyOverride: null,
      },
      "virtual:ram-b2": {
        deviceId: "virtual:ram-b2",
        x: 142,
        y: 66,
        width: 18,
        height: 68,
        scale: 1,
        rotationDeg: 0,
        flipX: false,
        flipY: false,
        enabled: true,
        brightness: 100,
        topologyOverride: null,
      },
      "virtual:gpu-bar": {
        deviceId: "virtual:gpu-bar",
        x: 164,
        y: 126,
        width: 96,
        height: 20,
        scale: 1,
        rotationDeg: 0,
        flipX: false,
        flipY: false,
        enabled: true,
        brightness: 100,
        topologyOverride: null,
      },
      "virtual:keyboard-tkl": {
        deviceId: "virtual:keyboard-tkl",
        x: 204,
        y: 168,
        width: 104,
        height: 36,
        scale: 1,
        rotationDeg: 0,
        flipX: false,
        flipY: false,
        enabled: true,
        brightness: 100,
        topologyOverride: null,
      },
      "virtual:mouse-pro": {
        deviceId: "virtual:mouse-pro",
        x: 286,
        y: 168,
        width: 28,
        height: 38,
        scale: 1,
        rotationDeg: 0,
        flipX: false,
        flipY: false,
        enabled: true,
        brightness: 100,
        topologyOverride: null,
      },
    },
  },
};

export const sampleMediaSnapshot: MediaSnapshot = {
  sessions: [
    {
      id: "chrome.exe",
      appName: "Google Chrome",
      title: "Lofi Hip Hop Radio — Beats to Relax/Study to",
      artist: "Lofi Girl · YouTube",
      album: "",
      status: "playing",
      playbackType: "video",
      positionMs: 142_000,
      durationMs: 360_000,
      startMs: 0,
      endMs: 360_000,
      canPlay: true,
      canPause: true,
      canNext: true,
      canPrev: true,
      canSeek: true,
      canShuffle: false,
      canRepeat: false,
      shuffle: false,
      repeat: "none",
      thumbnail: null,
      isCurrent: true,
      audioSessionId: "chrome",
      appVolume: 72,
      appMuted: false,
    },
  ],
  activeId: "chrome.exe",
  audioSessions: [
    {
      id: "chrome",
      name: "Google Chrome",
      icon: "",
      volume: 72,
      muted: false,
    },
  ],
  masterVolume: 64,
  masterMuted: false,
  updatedAtMs: Date.now(),
};

export const sampleAmbilightPorts: import("@shared/model/types").AmbilightPortInfo[] = [
  {
    name: "COM13",
    label: "USB-SERIAL CH340",
    vid: 0x1a86,
    pid: 0x7523,
    isCh340: true,
  },
];

export const sampleAmbilightLive: import("@shared/model/types").AmbilightLiveSnapshot = {
  connected: false,
  port: null,
  fps: 0,
  captureMs: 0,
  error: null,
  portBusy: false,
  conflictProcess: null,
  rambiboxDetected: true,
  ledCount: 92,
  zones: [],
  config: {
    version: 1,
    enabled: false,
    mode: "ambilight",
    device: {
      port: "COM13",
      baudRate: 115200,
      colorOrder: "RGB",
    },
    layout: {
      bottom: 30,
      right: 16,
      top: 30,
      left: 16,
      startCorner: "bottom_right",
      clockwise: false,
      skipStart: 0,
      depthHorizontal: 0.06,
      depthVertical: 0.0437,
      customZones: null,
    },
    color: {
      brightness: 1,
      saturation: 1.3,
      gamma: 1,
      hueShift: 0,
      smoothingMs: 100,
      darkThreshold: 0.039,
      minBrightness: 0,
      whiteR: 0.67,
      whiteG: 0.67,
      whiteB: 0.67,
    },
    staticCfg: {
      color: [0, 255, 0],
      moodEffect: "color_cycle",
      moodSpeed: 1,
    },
    capture: {
      maxFps: 30,
      blackBarDetection: true,
    },
  },
};
