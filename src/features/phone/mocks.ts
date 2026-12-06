export type PhoneScenarioId = "online" | "charging" | "low" | "offline";
export type RingerMode = "sound" | "vibrate" | "silent";
export type TransportId = "lan" | "bluetooth" | "usb";
export type MediaKind = "photo" | "video" | "screenshot";
export type MediaFilter = "all" | MediaKind;
export type MediaScene =
  | "sunset"
  | "desk"
  | "chat"
  | "street"
  | "board"
  | "rain"
  | "coffee"
  | "code";

export type PhoneMediaItem = {
  id: string;
  kind: MediaKind;
  filename: string;
  caption: string;
  takenAt: string;
  resolution: string;
  sizeLabel: string;
  durationSec?: number;
  scene: MediaScene;
};

export type PhoneScenario = {
  id: PhoneScenarioId;
  label: string;
  connected: boolean;
  lastSeenLabel: string;
  linkLabel: string;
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
  wifiBars: 0 | 1 | 2 | 3 | 4;
  cellularCarrier: string;
  cellularType: string;
  cellularBars: 0 | 1 | 2 | 3 | 4;
  bluetoothEnabled: boolean;
  bluetoothDevice: string | null;
  bluetoothBattery: number | null;
  ringer: RingerMode;
  dnd: boolean;
  screenOn: boolean;
  hotspotOn: boolean;
};

export const MOCK_MEDIA: readonly PhoneMediaItem[] = [
  {
    id: "m1",
    kind: "photo",
    filename: "IMG_20261206_231408.jpg",
    caption: "Рабочий стол и подсветка монитора",
    takenAt: "5 мин назад",
    resolution: "4080×3072",
    sizeLabel: "3.8 МБ",
    scene: "desk",
  },
  {
    id: "m2",
    kind: "video",
    filename: "VID_20261206_224912.mp4",
    caption: "Вечерний проспект после дождя",
    takenAt: "24 мин назад",
    resolution: "1920×1080 · 60 fps",
    sizeLabel: "24.6 МБ",
    durationSec: 18,
    scene: "rain",
  },
  {
    id: "m3",
    kind: "screenshot",
    filename: "Screenshot_20261206-214011.png",
    caption: "Трек-номер доставки и код постамата",
    takenAt: "1 ч назад",
    resolution: "1280×2856",
    sizeLabel: "640 КБ",
    scene: "chat",
  },
  {
    id: "m4",
    kind: "photo",
    filename: "IMG_20261206_192205.jpg",
    caption: "Закат над двором",
    takenAt: "19:22",
    resolution: "4080×3072",
    sizeLabel: "4.4 МБ",
    scene: "sunset",
  },
  {
    id: "m5",
    kind: "video",
    filename: "VID_20261206_181533.mp4",
    caption: "Тест экрана платы ESP32",
    takenAt: "18:15",
    resolution: "1920×1080 · 30 fps",
    sizeLabel: "41.2 МБ",
    durationSec: 47,
    scene: "board",
  },
  {
    id: "m6",
    kind: "photo",
    filename: "IMG_20261206_160940.jpg",
    caption: "Эспрессо и блокнот в кофейне",
    takenAt: "16:09",
    resolution: "4080×3072",
    sizeLabel: "3.1 МБ",
    scene: "coffee",
  },
  {
    id: "m7",
    kind: "screenshot",
    filename: "Screenshot_20261206-143118.png",
    caption: "Схема распиновки и параметры сети",
    takenAt: "14:31",
    resolution: "1280×2856",
    sizeLabel: "510 КБ",
    scene: "code",
  },
  {
    id: "m8",
    kind: "photo",
    filename: "IMG_20261205_210455.jpg",
    caption: "Уличная вывеска в тумане",
    takenAt: "вчера, 21:04",
    resolution: "4080×3072",
    sizeLabel: "4.0 МБ",
    scene: "street",
  },
];

export const MOCK_SCENARIOS: readonly PhoneScenario[] = [
  {
    id: "online",
    label: "Онлайн",
    connected: true,
    lastSeenLabel: "сейчас",
    linkLabel: "Android 15 · Wi-Fi LAN · 12 мс",
    batteryPercent: 78,
    charging: false,
    fastCharging: false,
    powerSave: false,
    batteryEstimate: "~14 ч работы",
    batteryTempC: 31,
    wifiEnabled: true,
    wifiSsid: "Home_5G",
    wifiBand: "5 ГГц",
    wifiSpeedMbps: 433,
    wifiBars: 4,
    cellularCarrier: "MTS",
    cellularType: "5G",
    cellularBars: 3,
    bluetoothEnabled: true,
    bluetoothDevice: "AirPods Pro 2",
    bluetoothBattery: 82,
    ringer: "sound",
    dnd: false,
    screenOn: false,
    hotspotOn: false,
  },
  {
    id: "charging",
    label: "Зарядка",
    connected: true,
    lastSeenLabel: "сейчас",
    linkLabel: "Android 15 · Wi-Fi LAN · 8 мс",
    batteryPercent: 54,
    charging: true,
    fastCharging: true,
    powerSave: false,
    batteryEstimate: "~28 мин до 100%",
    batteryTempC: 36,
    wifiEnabled: true,
    wifiSsid: "Home_5G",
    wifiBand: "5 ГГц",
    wifiSpeedMbps: 866,
    wifiBars: 4,
    cellularCarrier: "MTS",
    cellularType: "LTE",
    cellularBars: 4,
    bluetoothEnabled: true,
    bluetoothDevice: "Колонка",
    bluetoothBattery: 95,
    ringer: "vibrate",
    dnd: false,
    screenOn: true,
    hotspotOn: false,
  },
  {
    id: "low",
    label: "14%",
    connected: true,
    lastSeenLabel: "сейчас",
    linkLabel: "Android 15 · Wi-Fi LAN · 24 мс",
    batteryPercent: 14,
    charging: false,
    fastCharging: false,
    powerSave: true,
    batteryEstimate: "~1 ч 15 м осталось",
    batteryTempC: 29,
    wifiEnabled: true,
    wifiSsid: "Cafe_Guest",
    wifiBand: "2.4 ГГц",
    wifiSpeedMbps: 72,
    wifiBars: 2,
    cellularCarrier: "MTS",
    cellularType: "LTE",
    cellularBars: 2,
    bluetoothEnabled: false,
    bluetoothDevice: null,
    bluetoothBattery: null,
    ringer: "silent",
    dnd: true,
    screenOn: false,
    hotspotOn: true,
  },
  {
    id: "offline",
    label: "Офлайн",
    connected: false,
    lastSeenLabel: "18 мин назад",
    linkLabel: "Не в сети · был 18 мин назад",
    batteryPercent: 62,
    charging: false,
    fastCharging: false,
    powerSave: false,
    batteryEstimate: "последнее · 18 мин назад",
    batteryTempC: null,
    wifiEnabled: false,
    wifiSsid: "Home_5G",
    wifiBand: "—",
    wifiSpeedMbps: null,
    wifiBars: 0,
    cellularCarrier: "MTS",
    cellularType: "—",
    cellularBars: 0,
    bluetoothEnabled: false,
    bluetoothDevice: null,
    bluetoothBattery: null,
    ringer: "sound",
    dnd: false,
    screenOn: false,
    hotspotOn: false,
  },
];

export const COMPANION_TRANSPORTS: ReadonlyArray<{
  id: TransportId;
  label: string;
  hint: string;
}> = [
  {
    id: "lan",
    label: "Wi-Fi LAN",
    hint: "Локальный WebSocket/HTTP в домашней Wi-Fi сети: быстрая передача миниатюр, оригиналов фото/видео и телеметрии без облака.",
  },
  {
    id: "bluetooth",
    label: "Bluetooth",
    hint: "Резервный канал GATT / RFCOMM для статуса заряда и уведомлений, если ПК и телефон не в одной Wi-Fi сети.",
  },
  {
    id: "usb",
    label: "USB (ADB)",
    hint: "Проводной туннель adb forward для отладки и быстрой перекачки тяжёлых видео по кабелю.",
  },
];

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "0:00";
  const whole = Math.floor(seconds);
  const mins = Math.floor(whole / 60);
  const secs = whole % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}
