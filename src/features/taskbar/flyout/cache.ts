import { api, desktop } from "@shared/api";
import type {
  AudioDevice,
  DockBtDevice,
  DockLangItem,
  DockNotificationsSnapshot,
  DockQuickState,
  DockTray,
  DockWifiNetwork,
  HwMonSnapshot,
  MachineStats,
  WeatherStatus,
} from "@shared/model/types";
import {
  EMPTY_DOCK_LOAD_HISTORY,
  appendDockLoadHistory,
  extractDockLoadSummary,
  type DockLoadHistory,
  type DockLoadMetric,
} from "../sensors-summary";

export type CachedSensorsState = {
  connected: boolean;
  metrics: DockLoadMetric[];
  history: DockLoadHistory;
  lastTickAt: number;
};

type FlyoutCacheState = {
  tray: DockTray[] | null;
  lang: DockLangItem[] | null;
  quick: DockQuickState | null;
  wifi: DockWifiNetwork[] | null;
  bt: DockBtDevice[] | null;
  outputs: AudioDevice[] | null;
  notifs: DockNotificationsSnapshot | null;
  sensors: CachedSensorsState | null;
  stats: MachineStats | null;
  weather: WeatherStatus | null;
};

const cache: FlyoutCacheState = {
  tray: null,
  lang: null,
  quick: null,
  wifi: null,
  bt: null,
  outputs: null,
  notifs: null,
  sensors: null,
  stats: null,
  weather: null,
};

export function selectTrayIcons(icons: DockTray[]): DockTray[] {
  return icons.filter((icon) => icon.hidden);
}

export function getCachedTray(): DockTray[] | null {
  return cache.tray;
}

export function setCachedTray(icons: DockTray[]) {
  cache.tray = icons;
}

export function getCachedLang(): DockLangItem[] | null {
  return cache.lang;
}

export function setCachedLang(items: DockLangItem[]) {
  cache.lang = items;
}

export function getCachedQuick(): DockQuickState | null {
  return cache.quick;
}

export function setCachedQuick(next: DockQuickState) {
  cache.quick = next;
}

export function getCachedWifi(): DockWifiNetwork[] | null {
  return cache.wifi;
}

export function setCachedWifi(list: DockWifiNetwork[]) {
  cache.wifi = list;
}

export function getCachedBt(): DockBtDevice[] | null {
  return cache.bt;
}

export function setCachedBt(list: DockBtDevice[]) {
  cache.bt = list;
}

export function getCachedOutputs(): AudioDevice[] | null {
  return cache.outputs;
}

export function setCachedOutputs(list: AudioDevice[]) {
  cache.outputs = list;
}

export function getCachedNotifs(): DockNotificationsSnapshot | null {
  return cache.notifs;
}

export function setCachedNotifs(next: DockNotificationsSnapshot) {
  cache.notifs = next;
}

export function getCachedSensors(): CachedSensorsState | null {
  return cache.sensors;
}

export function getCachedStats(): MachineStats | null {
  return cache.stats;
}

export function setCachedStats(next: MachineStats | null) {
  cache.stats = next;
}

export function getCachedWeather(): WeatherStatus | null {
  return cache.weather;
}

export function setCachedWeather(next: WeatherStatus | null) {
  cache.weather = next;
}

export function ingestCachedSensors(snap: HwMonSnapshot): CachedSensorsState {
  const metrics = extractDockLoadSummary(snap);
  const prevHistory = cache.sensors?.history ?? EMPTY_DOCK_LOAD_HISTORY;
  const next: CachedSensorsState = {
    connected: snap.connected,
    metrics,
    history: appendDockLoadHistory(prevHistory, metrics),
    lastTickAt: Date.now(),
  };
  cache.sensors = next;
  return next;
}

export function resetFlyoutCache() {
  cache.tray = null;
  cache.lang = null;
  cache.quick = null;
  cache.wifi = null;
  cache.bt = null;
  cache.outputs = null;
  cache.notifs = null;
  cache.sensors = null;
  cache.stats = null;
  cache.weather = null;
}

export function prewarmFlyoutCache() {
  if (!desktop()) return;
  void api
    .dockSnapshot()
    .then((snap) => setCachedTray(selectTrayIcons(snap.tray)))
    .catch(() => undefined);
  void api
    .dockLangList()
    .then(setCachedLang)
    .catch(() => undefined);
  void api
    .dockQuickState()
    .then(setCachedQuick)
    .catch(() => undefined);
  void api
    .dockNotificationsList()
    .then(setCachedNotifs)
    .catch(() => undefined);
  void api
    .hwmonSnapshot()
    .then((snap) => {
      ingestCachedSensors(snap);
    })
    .catch(() => undefined);
  void api
    .statsSnapshot()
    .then((next) => {
      if (next) setCachedStats(next);
    })
    .catch(() => undefined);
  void api
    .weatherStatus()
    .then(setCachedWeather)
    .catch(() => undefined);
}
