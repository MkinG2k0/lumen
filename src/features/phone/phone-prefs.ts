export type PhoneMaxSize = 720 | 1080 | 1440;

export type PhoneMirrorPrefs = {
  turnScreenOff: boolean;
  maxSize: PhoneMaxSize;
  alwaysOnTop: boolean;
  audio: boolean;
  borderless: boolean;
};

export const DEFAULT_MIRROR_PREFS: PhoneMirrorPrefs = {
  turnScreenOff: false,
  maxSize: 1080,
  alwaysOnTop: true,
  audio: false,
  borderless: false,
};

const STORAGE_KEY = "lumen.phone.mirrorPrefs";
const CHANGE_EVENT = "lumen:phone-changed";

export function normalizeMirrorPrefs(raw: Partial<PhoneMirrorPrefs> | null | undefined): PhoneMirrorPrefs {
  const size = raw?.maxSize;
  const maxSize: PhoneMaxSize = size === 720 || size === 1080 || size === 1440 ? size : 1080;
  return {
    turnScreenOff: typeof raw?.turnScreenOff === "boolean" ? raw.turnScreenOff : DEFAULT_MIRROR_PREFS.turnScreenOff,
    maxSize,
    alwaysOnTop: typeof raw?.alwaysOnTop === "boolean" ? raw.alwaysOnTop : DEFAULT_MIRROR_PREFS.alwaysOnTop,
    audio: typeof raw?.audio === "boolean" ? raw.audio : DEFAULT_MIRROR_PREFS.audio,
    borderless: typeof raw?.borderless === "boolean" ? raw.borderless : DEFAULT_MIRROR_PREFS.borderless,
  };
}

export function loadMirrorPrefs(): PhoneMirrorPrefs {
  if (typeof window === "undefined" || !window.localStorage) {
    return DEFAULT_MIRROR_PREFS;
  }
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_MIRROR_PREFS;
    return normalizeMirrorPrefs(JSON.parse(raw) as Partial<PhoneMirrorPrefs>);
  } catch {
    return DEFAULT_MIRROR_PREFS;
  }
}

export function saveMirrorPrefs(next: PhoneMirrorPrefs): PhoneMirrorPrefs {
  const clean = normalizeMirrorPrefs(next);
  if (typeof window !== "undefined" && window.localStorage) {
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(clean));
    } catch {
      // Игнорируем ошибку квоты хранилища
    }
  }
  notifyPhoneChanged();
  return clean;
}

export function notifyPhoneChanged(): void {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(CHANGE_EVENT));
  }
}

export function onPhoneChanged(handler: () => void): () => void {
  if (typeof window === "undefined") return () => {};
  window.addEventListener(CHANGE_EVENT, handler);
  return () => window.removeEventListener(CHANGE_EVENT, handler);
}

export type EnqueueFn = {
  <T>(task: () => Promise<T>): Promise<T>;
  <T>(task: () => Promise<T>, signal: AbortSignal): Promise<T | null>;
};

export function createConcurrencyQueue(maxConcurrent = 4): EnqueueFn {
  let active = 0;
  const pending: Array<{
    run: () => void;
    signal?: AbortSignal;
    aborted: () => boolean;
  }> = [];

  const next = () => {
    while (active < maxConcurrent && pending.length > 0) {
      const entry = pending.shift();
      if (!entry) break;
      if (entry.signal?.aborted || entry.aborted()) continue;
      active++;
      entry.run();
    }
  };

  function enqueue<T>(task: () => Promise<T>): Promise<T>;
  function enqueue<T>(task: () => Promise<T>, signal: AbortSignal): Promise<T | null>;
  function enqueue<T>(task: () => Promise<T>, signal?: AbortSignal): Promise<T | null> {
    if (signal?.aborted) {
      return Promise.resolve(null);
    }

    return new Promise<T | null>((resolve, reject) => {
      let settled = false;

      const onAbort = () => {
        if (settled) return;
        settled = true;
        resolve(null);
      };

      if (signal) {
        signal.addEventListener("abort", onAbort, { once: true });
      }

      pending.push({
        signal,
        aborted: () => settled,
        run: () => {
          signal?.removeEventListener("abort", onAbort);
          if (settled || signal?.aborted) {
            settled = true;
            resolve(null);
            active--;
            next();
            return;
          }
          settled = true;
          Promise.resolve()
            .then(task)
            .then(resolve, reject)
            .finally(() => {
              active--;
              next();
            });
        },
      });
      next();
    });
  }

  return enqueue;
}

export const enqueueThumbLoad = createConcurrencyQueue(4);
