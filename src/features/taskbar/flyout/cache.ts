import { api, desktop } from "@shared/api";
import type {
  AudioDevice,
  DockBtDevice,
  DockLangItem,
  DockNotificationsSnapshot,
  DockQuickState,
  DockTray,
  DockWifiNetwork,
} from "@shared/model/types";

type FlyoutCacheState = {
  tray: DockTray[] | null;
  lang: DockLangItem[] | null;
  quick: DockQuickState | null;
  wifi: DockWifiNetwork[] | null;
  bt: DockBtDevice[] | null;
  outputs: AudioDevice[] | null;
  notifs: DockNotificationsSnapshot | null;
};

const cache: FlyoutCacheState = {
  tray: null,
  lang: null,
  quick: null,
  wifi: null,
  bt: null,
  outputs: null,
  notifs: null,
};

export function selectTrayIcons(icons: DockTray[]): DockTray[] {
  const hidden = icons.filter((icon) => icon.hidden);
  return hidden.length > 0 ? hidden : icons;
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

export function resetFlyoutCache() {
  cache.tray = null;
  cache.lang = null;
  cache.quick = null;
  cache.wifi = null;
  cache.bt = null;
  cache.outputs = null;
  cache.notifs = null;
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
}
