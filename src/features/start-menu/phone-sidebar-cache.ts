import { enqueueThumbLoad } from "@features/phone/phone-prefs";
import { api, desktop } from "@shared/api";
import type {
  CompanionInfo,
  CompanionLiveStatus,
  CompanionMediaItem,
  PhoneStatus,
} from "@shared/model/types";

export const SIDEBAR_MEDIA_FETCH_LIMIT = 60;
export const SIDEBAR_MEDIA_DISPLAY_LIMIT = 30;
export const SIDEBAR_PREWARM_THUMBS = 18;

const STATUS_TTL_MS = 5_000;
const MEDIA_TTL_MS = 30_000;
const THUMB_SIZE = 240;
const LARGE_THUMB_SIZE = 720;
const THUMB_CACHE_MAX = 120;
const LARGE_THUMB_CACHE_MAX = 24;
const PERSISTED_THUMB_MAX = 24;

const META_STORAGE_KEY = "lumen.startMenu.phoneSidebarCache.v1";
const THUMB_STORAGE_KEY = "lumen.startMenu.phoneSidebarThumbs.v1";

export type PhoneSidebarSnapshot = {
  compInfo: CompanionInfo | null;
  live: CompanionLiveStatus | null;
  adbStatus: PhoneStatus | null;
  media: CompanionMediaItem[];
  statusFetchedAt: number;
  mediaFetchedAt: number;
  mediaDirty: boolean;
};

type PersistedMeta = {
  deviceKey: string;
  compInfo: CompanionInfo;
  live: CompanionLiveStatus;
  media: CompanionMediaItem[];
};

type PersistedThumbs = {
  deviceKey: string;
  entries: Array<[string, string]>;
};

let hydrated = false;
let state: PhoneSidebarSnapshot = {
  compInfo: null,
  live: null,
  adbStatus: null,
  media: [],
  statusFetchedAt: 0,
  mediaFetchedAt: 0,
  mediaDirty: true,
};

const thumbCache = new Map<string, string>();
const pendingThumbs = new Map<string, Promise<string | null>>();
const largeThumbCache = new Map<string, string>();
const pendingLargeThumbs = new Map<string, Promise<string | null>>();
const listeners = new Set<() => void>();
let inFlightRefresh: Promise<PhoneSidebarSnapshot> | null = null;
let prewarmEpoch = 0;

function deviceKeyFor(info: CompanionInfo | null | undefined): string {
  if (!info?.paired) return "";
  return `${info.host ?? ""}:${info.port ?? ""}:${info.deviceName ?? ""}`;
}

function getStorage(): Storage | null {
  if (typeof window === "undefined") return null;
  try {
    return window.localStorage ?? null;
  } catch {
    return null;
  }
}

function hydrateOnce(): void {
  if (hydrated) return;
  hydrated = true;
  const storage = getStorage();
  if (!storage) return;

  try {
    const rawMeta = storage.getItem(META_STORAGE_KEY);
    if (rawMeta) {
      const parsed = JSON.parse(rawMeta) as Partial<PersistedMeta>;
      if (parsed?.compInfo?.paired && parsed.live && Array.isArray(parsed.media)) {
        state = {
          ...state,
          compInfo: parsed.compInfo,
          live: parsed.live,
          media: parsed.media,
          mediaDirty: true,
        };

        const rawThumbs = storage.getItem(THUMB_STORAGE_KEY);
        if (rawThumbs) {
          const parsedThumbs = JSON.parse(rawThumbs) as Partial<PersistedThumbs>;
          if (
            parsedThumbs?.deviceKey === parsed.deviceKey &&
            Array.isArray(parsedThumbs.entries)
          ) {
            for (const pair of parsedThumbs.entries) {
              if (
                Array.isArray(pair) &&
                typeof pair[0] === "string" &&
                typeof pair[1] === "string"
              ) {
                thumbCache.set(pair[0], pair[1]);
              }
            }
          }
        }
      }
    }
  } catch {
    // Игнорируем повреждённый кэш
  }
}

function persistMeta(): void {
  const storage = getStorage();
  if (!storage) return;
  try {
    if (!state.compInfo?.paired || !state.live) {
      storage.removeItem(META_STORAGE_KEY);
      return;
    }
    const payload: PersistedMeta = {
      deviceKey: deviceKeyFor(state.compInfo),
      compInfo: state.compInfo,
      live: state.live,
      media: state.media.slice(0, SIDEBAR_MEDIA_FETCH_LIMIT),
    };
    storage.setItem(META_STORAGE_KEY, JSON.stringify(payload));
  } catch {
    // Игнорируем ошибку квоты хранилища
  }
}

function persistThumbs(): void {
  const storage = getStorage();
  if (!storage) return;
  const key = deviceKeyFor(state.compInfo);
  if (!key) {
    try {
      storage.removeItem(THUMB_STORAGE_KEY);
    } catch {
      // ignore
    }
    return;
  }

  const allEntries = Array.from(thumbCache.entries());
  for (const limit of [PERSISTED_THUMB_MAX, 12, 6, 0]) {
    try {
      if (limit === 0) {
        storage.removeItem(THUMB_STORAGE_KEY);
        return;
      }
      const payload: PersistedThumbs = {
        deviceKey: key,
        entries: allEntries.slice(-limit),
      };
      storage.setItem(THUMB_STORAGE_KEY, JSON.stringify(payload));
      return;
    } catch {
      // Уменьшаем число сохранённых миниатюр при нехватке квоты
    }
  }
}

function clearStoredCache(): void {
  const storage = getStorage();
  if (!storage) return;
  try {
    storage.removeItem(META_STORAGE_KEY);
    storage.removeItem(THUMB_STORAGE_KEY);
  } catch {
    // ignore
  }
}

function emit(): void {
  for (const listener of listeners) {
    listener();
  }
}

function setState(patch: Partial<PhoneSidebarSnapshot>): void {
  state = { ...state, ...patch };
  emit();
}

function mediaListsEqual(a: readonly CompanionMediaItem[], b: readonly CompanionMediaItem[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left.id !== right.id ||
      left.takenAtMs !== right.takenAtMs ||
      left.sizeBytes !== right.sizeBytes ||
      left.kind !== right.kind
    ) {
      return false;
    }
  }
  return true;
}

function rememberThumb(id: string, url: string): void {
  if (thumbCache.has(id)) {
    thumbCache.delete(id);
  }
  thumbCache.set(id, url);
  while (thumbCache.size > THUMB_CACHE_MAX) {
    const oldestKey = thumbCache.keys().next().value;
    if (oldestKey === undefined) break;
    thumbCache.delete(oldestKey);
  }
  persistThumbs();
}

function prewarmThumbs(items: readonly CompanionMediaItem[]): void {
  if (!desktop()) return;
  const epoch = prewarmEpoch;
  for (const item of items.slice(0, SIDEBAR_PREWARM_THUMBS)) {
    if (thumbCache.has(item.id)) continue;
    void loadSidebarThumb(item.id, epoch);
  }
}

export function getPhoneSidebarSnapshot(): PhoneSidebarSnapshot {
  hydrateOnce();
  return state;
}

export function subscribePhoneSidebar(listener: () => void): () => void {
  hydrateOnce();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getCachedSidebarThumb(id: string): string | null {
  hydrateOnce();
  return thumbCache.get(id) ?? null;
}

export function loadSidebarThumb(id: string, expectedEpoch = prewarmEpoch): Promise<string | null> {
  hydrateOnce();
  const cached = thumbCache.get(id);
  if (cached) return Promise.resolve(cached);

  const pending = pendingThumbs.get(id);
  if (pending) return pending;

  const task = enqueueThumbLoad(() => api.phoneCompanionThumb(id, THUMB_SIZE))
    .then((url) => {
      if (url && expectedEpoch === prewarmEpoch) {
        rememberThumb(id, url);
        return url;
      }
      return null;
    })
    .catch(() => null)
    .finally(() => {
      pendingThumbs.delete(id);
    });

  pendingThumbs.set(id, task);
  return task;
}

export function getCachedSidebarLargeThumb(id: string): string | null {
  hydrateOnce();
  return largeThumbCache.get(id) ?? null;
}

export function loadSidebarLargeThumb(
  id: string,
  expectedEpoch = prewarmEpoch,
): Promise<string | null> {
  hydrateOnce();
  const cached = largeThumbCache.get(id);
  if (cached) return Promise.resolve(cached);

  const pending = pendingLargeThumbs.get(id);
  if (pending) return pending;

  const task = enqueueThumbLoad(() => api.phoneCompanionThumb(id, LARGE_THUMB_SIZE))
    .then((url) => {
      if (url && expectedEpoch === prewarmEpoch) {
        if (largeThumbCache.has(id)) {
          largeThumbCache.delete(id);
        }
        largeThumbCache.set(id, url);
        while (largeThumbCache.size > LARGE_THUMB_CACHE_MAX) {
          const oldestKey = largeThumbCache.keys().next().value;
          if (oldestKey === undefined) break;
          largeThumbCache.delete(oldestKey);
        }
        return url;
      }
      return null;
    })
    .catch(() => null)
    .finally(() => {
      pendingLargeThumbs.delete(id);
    });

  pendingLargeThumbs.set(id, task);
  return task;
}

export function markPhoneMediaDirty(): void {
  hydrateOnce();
  if (!state.mediaDirty) {
    state = { ...state, mediaDirty: true };
  }
}

export function applyPhoneSidebarLive(next: CompanionLiveStatus): void {
  hydrateOnce();
  setState({ live: next, statusFetchedAt: Date.now() });
  persistMeta();
}

export function applyPhoneSidebarAdb(next: PhoneStatus): void {
  hydrateOnce();
  setState({ adbStatus: next });
}

export function applyPhoneSidebarDiscovered(discovered: CompanionInfo["discovered"]): void {
  hydrateOnce();
  if (!state.compInfo) return;
  setState({ compInfo: { ...state.compInfo, discovered } });
}

export function refreshPhoneSidebarCache(options?: {
  forceStatus?: boolean;
  forceMedia?: boolean;
  now?: number;
}): Promise<PhoneSidebarSnapshot> {
  hydrateOnce();
  if (!desktop()) return Promise.resolve(state);
  if (inFlightRefresh) return inFlightRefresh;

  const forceStatus = options?.forceStatus ?? false;
  const forceMedia = options?.forceMedia ?? false;
  const now = options?.now ?? Date.now();

  const task = (async (): Promise<PhoneSidebarSnapshot> => {
    try {
      const cInfo = await api.phoneCompanionInfo();
      const prevKey = deviceKeyFor(state.compInfo);
      const nextKey = deviceKeyFor(cInfo);

      if (!cInfo.paired) {
        prewarmEpoch++;
        thumbCache.clear();
        pendingThumbs.clear();
        largeThumbCache.clear();
        pendingLargeThumbs.clear();
        clearStoredCache();
        let pStat = state.adbStatus;
        try {
          pStat = await api.phoneStatus();
        } catch {
          // Игнорируем ошибку ADB при недоступности
        }
        setState({
          compInfo: cInfo,
          live: null,
          adbStatus: pStat,
          media: [],
          statusFetchedAt: 0,
          mediaFetchedAt: 0,
          mediaDirty: true,
        });
        return state;
      }

      if (prevKey && prevKey !== nextKey) {
        prewarmEpoch++;
        thumbCache.clear();
        pendingThumbs.clear();
        largeThumbCache.clear();
        pendingLargeThumbs.clear();
        setState({
          compInfo: cInfo,
          live: null,
          media: [],
          statusFetchedAt: 0,
          mediaFetchedAt: 0,
          mediaDirty: true,
        });
      } else {
        setState({ compInfo: cInfo });
      }

      const needStatus =
        forceStatus || !state.live || now - state.statusFetchedAt >= STATUS_TTL_MS;

      let nextLive = state.live;
      let nextStatusAt = state.statusFetchedAt;
      let statusOnline = Boolean(nextLive);

      if (needStatus) {
        try {
          nextLive = await api.phoneCompanionStatus();
          nextStatusAt = now;
          statusOnline = true;
          setState({ live: nextLive, statusFetchedAt: nextStatusAt });
        } catch {
          nextLive = null;
          statusOnline = false;
          let pStat = state.adbStatus;
          try {
            pStat = await api.phoneStatus();
          } catch {
            // Игнорируем ошибку ADB
          }
          setState({ live: null, adbStatus: pStat, statusFetchedAt: 0 });
        }
      }

      if (statusOnline) {
        const needMedia =
          forceMedia ||
          state.mediaDirty ||
          state.media.length === 0 ||
          now - state.mediaFetchedAt >= MEDIA_TTL_MS;

        if (needMedia) {
          try {
            const items = await api.phoneCompanionMedia(SIDEBAR_MEDIA_FETCH_LIMIT);
            const mediaChanged = !mediaListsEqual(state.media, items);
            setState({
              media: mediaChanged ? items : state.media,
              mediaFetchedAt: now,
              mediaDirty: false,
            });
            prewarmThumbs(items);
          } catch {
            // При временном сбое оставляем кэшированный список медиа
          }
        } else {
          prewarmThumbs(state.media);
        }
      }

      persistMeta();
      return state;
    } catch {
      return state;
    }
  })().finally(() => {
    inFlightRefresh = null;
  });

  inFlightRefresh = task;
  return task;
}

export function resetPhoneSidebarCacheForTests(): void {
  hydrated = false;
  prewarmEpoch++;
  state = {
    compInfo: null,
    live: null,
    adbStatus: null,
    media: [],
    statusFetchedAt: 0,
    mediaFetchedAt: 0,
    mediaDirty: true,
  };
  thumbCache.clear();
  pendingThumbs.clear();
  largeThumbCache.clear();
  pendingLargeThumbs.clear();
  listeners.clear();
  inFlightRefresh = null;
  clearStoredCache();
}
