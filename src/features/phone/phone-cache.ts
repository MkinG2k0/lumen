import { enqueueThumbLoad } from "./phone-prefs";
import type { MediaFilter } from "./mocks";
import { api, desktop } from "@shared/api";
import type {
  CompanionInfo,
  CompanionLiveStatus,
  CompanionMediaItem,
  DiscoveredCompanion,
  PcReceivedFile,
} from "@shared/model/types";

const INFO_TTL_MS = 10_000;
const STATUS_TTL_MS = 5_000;
const MEDIA_TTL_MS = 30_000;
const PC_FILES_TTL_MS = 15_000;

const THUMB_SIZE = 360;
const LARGE_THUMB_SIZE = 720;
const THUMB_CACHE_MAX = 160;
const LARGE_THUMB_CACHE_MAX = 24;
const PERSISTED_MEDIA_MAX = 120;
const PERSISTED_PC_FILES_MAX = 100;
const PERSISTED_THUMB_MAX = 24;

const META_STORAGE_KEY = "lumen.phone.cache.v1";
const THUMB_STORAGE_KEY = "lumen.phone.thumbs.v1";

export type PhoneCacheSnapshot = {
  compInfo: CompanionInfo | null;
  live: CompanionLiveStatus | null;
  media: CompanionMediaItem[];
  pcFiles: PcReceivedFile[];
  error: string | null;
  mediaFilter: MediaFilter;
  mediaPage: number;
  infoFetchedAt: number;
  statusFetchedAt: number;
  mediaFetchedAt: number;
  pcFilesFetchedAt: number;
  mediaDirty: boolean;
  pcFilesDirty: boolean;
};

type PersistedMeta = {
  deviceKey: string;
  compInfo: CompanionInfo | null;
  live: CompanionLiveStatus | null;
  media: CompanionMediaItem[];
  pcFiles: PcReceivedFile[];
};

type PersistedThumbs = {
  deviceKey: string;
  entries: Array<[string, string]>;
};

const INITIAL_STATE: PhoneCacheSnapshot = {
  compInfo: null,
  live: null,
  media: [],
  pcFiles: [],
  error: null,
  mediaFilter: "all",
  mediaPage: 1,
  infoFetchedAt: 0,
  statusFetchedAt: 0,
  mediaFetchedAt: 0,
  pcFilesFetchedAt: 0,
  mediaDirty: true,
  pcFilesDirty: true,
};

let hydrated = false;
let state: PhoneCacheSnapshot = { ...INITIAL_STATE };

const thumbCache = new Map<string, string>();
const pendingThumbs = new Map<string, Promise<string | null>>();
const largeThumbCache = new Map<string, string>();
const pendingLargeThumbs = new Map<string, Promise<string | null>>();
const listeners = new Set<() => void>();
let inFlightRefresh: Promise<PhoneCacheSnapshot> | null = null;
let inFlightPcFiles: Promise<PcReceivedFile[]> | null = null;
let cacheEpoch = 0;

function deviceKeyFor(info: CompanionInfo | null | undefined): string {
  if (!info?.paired) return "";
  return `${info.activeDeviceId ?? ""}:${info.host ?? ""}:${info.port ?? ""}:${info.deviceName ?? ""}`;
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
      const compInfo = parsed?.compInfo ?? null;
      const pcFiles = Array.isArray(parsed?.pcFiles) ? parsed.pcFiles : [];
      const media = compInfo?.paired && Array.isArray(parsed?.media) ? parsed.media : [];
      const live = compInfo?.paired && parsed?.live ? parsed.live : null;

      if (compInfo || pcFiles.length > 0) {
        state = {
          ...state,
          compInfo,
          live,
          media,
          pcFiles,
          mediaDirty: true,
          pcFilesDirty: true,
        };
      }

      if (compInfo?.paired && parsed?.deviceKey) {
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
    if (!state.compInfo && state.pcFiles.length === 0) {
      storage.removeItem(META_STORAGE_KEY);
      return;
    }
    const payload: PersistedMeta = {
      deviceKey: deviceKeyFor(state.compInfo),
      compInfo: state.compInfo,
      live: state.compInfo?.paired ? state.live : null,
      media: state.compInfo?.paired ? state.media.slice(0, PERSISTED_MEDIA_MAX) : [],
      pcFiles: state.pcFiles.slice(0, PERSISTED_PC_FILES_MAX),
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

function setState(patch: Partial<PhoneCacheSnapshot>): void {
  state = { ...state, ...patch };
  emit();
}

function discoveredEqual(
  a: readonly DiscoveredCompanion[],
  b: readonly DiscoveredCompanion[],
): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (
      a[i].host !== b[i].host ||
      a[i].port !== b[i].port ||
      a[i].deviceName !== b[i].deviceName ||
      a[i].androidVersion !== b[i].androidVersion
    ) {
      return false;
    }
  }
  return true;
}

function pairedDevicesEqual(
  a: CompanionInfo["devices"] | undefined,
  b: CompanionInfo["devices"] | undefined,
): boolean {
  const left = a ?? [];
  const right = b ?? [];
  if (left.length !== right.length) return false;
  for (let i = 0; i < left.length; i++) {
    if (
      left[i].id !== right[i].id ||
      left[i].host !== right[i].host ||
      left[i].port !== right[i].port ||
      left[i].deviceName !== right[i].deviceName ||
      left[i].role !== right[i].role ||
      left[i].active !== right[i].active ||
      left[i].online !== right[i].online
    ) {
      return false;
    }
  }
  return true;
}

function compInfoEqual(a: CompanionInfo | null, b: CompanionInfo | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.paired === b.paired &&
    a.activeDeviceId === b.activeDeviceId &&
    a.host === b.host &&
    a.port === b.port &&
    a.deviceName === b.deviceName &&
    a.apkPath === b.apkPath &&
    a.downloadDir === b.downloadDir &&
    a.customDownloadDir === b.customDownloadDir &&
    a.pairCode === b.pairCode &&
    a.pairPort === b.pairPort &&
    a.qrPayload === b.qrPayload &&
    pairedDevicesEqual(a.devices, b.devices) &&
    discoveredEqual(a.discovered, b.discovered)
  );
}

function mediaListsEqual(
  a: readonly CompanionMediaItem[],
  b: readonly CompanionMediaItem[],
): boolean {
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

function pcFilesEqual(a: readonly PcReceivedFile[], b: readonly PcReceivedFile[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left.path !== right.path ||
      left.name !== right.name ||
      left.sizeBytes !== right.sizeBytes ||
      left.modifiedMs !== right.modifiedMs ||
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

function clearMediaCaches(): void {
  cacheEpoch++;
  thumbCache.clear();
  pendingThumbs.clear();
  largeThumbCache.clear();
  pendingLargeThumbs.clear();
}

export function getPhoneSnapshot(): PhoneCacheSnapshot {
  hydrateOnce();
  return state;
}

export function subscribePhoneCache(listener: () => void): () => void {
  hydrateOnce();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getCachedPhoneThumb(id: string): string | null {
  hydrateOnce();
  return thumbCache.get(id) ?? null;
}

export function loadPhoneThumb(id: string): Promise<string | null> {
  hydrateOnce();
  const cached = thumbCache.get(id);
  if (cached) return Promise.resolve(cached);

  const pending = pendingThumbs.get(id);
  if (pending) return pending;

  const expectedEpoch = cacheEpoch;
  const task = enqueueThumbLoad(() => api.phoneCompanionThumb(id, THUMB_SIZE))
    .then((url) => {
      if (url && expectedEpoch === cacheEpoch) {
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

export function getCachedPhoneLargeThumb(id: string): string | null {
  hydrateOnce();
  return largeThumbCache.get(id) ?? null;
}

export function loadPhoneLargeThumb(id: string): Promise<string | null> {
  hydrateOnce();
  const cached = largeThumbCache.get(id);
  if (cached) return Promise.resolve(cached);

  const pending = pendingLargeThumbs.get(id);
  if (pending) return pending;

  const expectedEpoch = cacheEpoch;
  const task = enqueueThumbLoad(() => api.phoneCompanionThumb(id, LARGE_THUMB_SIZE))
    .then((url) => {
      if (url && expectedEpoch === cacheEpoch) {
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

export function setPhoneViewFilter(mediaFilter: MediaFilter): void {
  hydrateOnce();
  if (state.mediaFilter === mediaFilter) return;
  setState({ mediaFilter, mediaPage: 1 });
}

export function setPhoneViewPage(mediaPage: number): void {
  hydrateOnce();
  if (state.mediaPage === mediaPage) return;
  setState({ mediaPage });
}

export function markPhoneViewMediaDirty(): void {
  hydrateOnce();
  if (!state.mediaDirty) {
    state = { ...state, mediaDirty: true };
  }
}

export function applyPhoneCompInfo(next: CompanionInfo): void {
  hydrateOnce();
  if (compInfoEqual(state.compInfo, next)) return;
  setState({ compInfo: next, infoFetchedAt: Date.now() });
  persistMeta();
}

export function applyPhoneLive(next: CompanionLiveStatus): void {
  hydrateOnce();
  setState({ live: next, error: null, statusFetchedAt: Date.now() });
  persistMeta();
}

export function applyPhoneDiscovered(discovered: DiscoveredCompanion[]): void {
  hydrateOnce();
  if (!state.compInfo) return;
  if (discoveredEqual(state.compInfo.discovered, discovered)) return;
  setState({ compInfo: { ...state.compInfo, discovered } });
}

export function applyPhonePcFiles(next: PcReceivedFile[]): void {
  hydrateOnce();
  const changed = !pcFilesEqual(state.pcFiles, next);
  setState({
    pcFiles: changed ? next : state.pcFiles,
    pcFilesFetchedAt: Date.now(),
    pcFilesDirty: false,
  });
  if (changed) persistMeta();
}

export async function refreshPhonePcFiles(force = false, now = Date.now()): Promise<PcReceivedFile[]> {
  hydrateOnce();
  if (!desktop()) return state.pcFiles;
  if (inFlightPcFiles) return inFlightPcFiles;

  const need = force || state.pcFilesDirty || now - state.pcFilesFetchedAt >= PC_FILES_TTL_MS;
  if (!need) return state.pcFiles;

  const task = (async (): Promise<PcReceivedFile[]> => {
    try {
      const files = await api.phoneCompanionPcFiles();
      const changed = !pcFilesEqual(state.pcFiles, files);
      setState({
        pcFiles: changed ? files : state.pcFiles,
        pcFilesFetchedAt: now,
        pcFilesDirty: false,
      });
      if (changed) persistMeta();
      return state.pcFiles;
    } catch {
      return state.pcFiles;
    }
  })().finally(() => {
    inFlightPcFiles = null;
  });

  inFlightPcFiles = task;
  return task;
}

export async function refreshPhoneStatus(now = Date.now()): Promise<CompanionLiveStatus | null> {
  hydrateOnce();
  if (!desktop() || !state.compInfo?.paired) return null;
  try {
    const st = await api.phoneCompanionStatus();
    setState({ live: st, error: null, statusFetchedAt: now });
    persistMeta();
    return st;
  } catch (err) {
    setState({
      live: null,
      statusFetchedAt: now,
      error: err instanceof Error ? err.message : "Телефон не отвечает",
    });
    persistMeta();
    return null;
  }
}

export async function refreshPhoneMedia(force = false, now = Date.now()): Promise<CompanionMediaItem[]> {
  hydrateOnce();
  if (!desktop() || !state.compInfo?.paired) return state.media;

  const need =
    force ||
    state.mediaDirty ||
    state.media.length === 0 ||
    now - state.mediaFetchedAt >= MEDIA_TTL_MS;
  if (!need) return state.media;

  try {
    const items = await api.phoneCompanionMedia(0);
    const changed = !mediaListsEqual(state.media, items);
    setState({
      media: changed ? items : state.media,
      mediaFetchedAt: now,
      mediaDirty: false,
    });
    if (changed) persistMeta();
  } catch {
    // Оставляем кэшированный список медиа при временном сбое
  }
  return state.media;
}

export function refreshPhoneCache(options?: {
  forceInfo?: boolean;
  forceStatus?: boolean;
  forceMedia?: boolean;
  forcePcFiles?: boolean;
  now?: number;
}): Promise<PhoneCacheSnapshot> {
  hydrateOnce();
  if (!desktop()) return Promise.resolve(state);
  if (inFlightRefresh) return inFlightRefresh;

  const forceInfo = options?.forceInfo ?? false;
  const forceStatus = options?.forceStatus ?? false;
  const forceMedia = options?.forceMedia ?? false;
  const forcePcFiles = options?.forcePcFiles ?? false;
  const now = options?.now ?? Date.now();

  const task = (async (): Promise<PhoneCacheSnapshot> => {
    const pcFilesPromise = refreshPhonePcFiles(forcePcFiles, now);

    try {
      const needInfo =
        forceInfo || !state.compInfo || now - state.infoFetchedAt >= INFO_TTL_MS;

      let cInfo = state.compInfo;
      if (needInfo) {
        cInfo = await api.phoneCompanionInfo();
        const prevKey = deviceKeyFor(state.compInfo);
        const nextKey = deviceKeyFor(cInfo);

        if (!cInfo.paired) {
          clearMediaCaches();
          setState({
            compInfo: cInfo,
            live: null,
            media: [],
            error: null,
            infoFetchedAt: now,
            statusFetchedAt: 0,
            mediaFetchedAt: 0,
            mediaDirty: true,
          });
          await pcFilesPromise;
          persistMeta();
          return state;
        }

        if (prevKey && prevKey !== nextKey) {
          clearMediaCaches();
          setState({
            compInfo: cInfo,
            live: null,
            media: [],
            error: null,
            infoFetchedAt: now,
            statusFetchedAt: 0,
            mediaFetchedAt: 0,
            mediaDirty: true,
          });
        } else if (!compInfoEqual(state.compInfo, cInfo)) {
          setState({ compInfo: cInfo, infoFetchedAt: now });
        } else {
          state = { ...state, infoFetchedAt: now };
        }
      }

      if (!cInfo?.paired) {
        await pcFilesPromise;
        return state;
      }

      const needStatus =
        forceStatus || !state.live || now - state.statusFetchedAt >= STATUS_TTL_MS;

      let statusOnline = Boolean(state.live);
      if (needStatus) {
        try {
          const st = await api.phoneCompanionStatus();
          statusOnline = true;
          setState({ live: st, error: null, statusFetchedAt: now });
        } catch (err) {
          statusOnline = false;
          setState({
            live: null,
            statusFetchedAt: now,
            error: err instanceof Error ? err.message : "Телефон не отвечает",
          });
        }
      }

      if (statusOnline) {
        await refreshPhoneMedia(forceMedia, now);
      }

      await pcFilesPromise;
      persistMeta();
      return state;
    } catch {
      await pcFilesPromise;
      return state;
    }
  })().finally(() => {
    inFlightRefresh = null;
  });

  inFlightRefresh = task;
  return task;
}

export function resetPhoneCacheForTests(): void {
  hydrated = false;
  cacheEpoch++;
  state = { ...INITIAL_STATE };
  thumbCache.clear();
  pendingThumbs.clear();
  largeThumbCache.clear();
  pendingLargeThumbs.clear();
  listeners.clear();
  inFlightRefresh = null;
  inFlightPcFiles = null;
  clearStoredCache();
}
