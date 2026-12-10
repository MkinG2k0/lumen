import { api, desktop } from "@shared/api";
import {
  clampNotificationPrefs,
  DEFAULT_NOTIFICATION_PREFS,
  type NotificationPrefs,
} from "@shared/model/types";
import { MAX_STACK_ITEMS } from "./notice-stack";
import type { NoticeInput, NoticeOptions, NoticePayload, NoticeTone } from "./types";

type BrowserNoticeListener = (notice: NoticePayload | null) => void;
type BrowserStackListener = (notices: NoticePayload[]) => void;

const listeners = new Set<BrowserNoticeListener>();
const stackListeners = new Set<BrowserStackListener>();
let browserSeq = 0;
let browserPrefs: NotificationPrefs = { ...DEFAULT_NOTIFICATION_PREFS };
let currentBrowserStack: NoticePayload[] = [];

function emitBrowser(nextStack: NoticePayload[]) {
  currentBrowserStack = nextStack;
  const front = nextStack[0] ?? null;
  for (const listener of listeners) {
    listener(front);
  }
  for (const listener of stackListeners) {
    listener(nextStack);
  }
}

export function extractErrorMessage(reason: unknown, fallback = ""): string {
  if (reason instanceof Error) {
    const msg = reason.message.trim();
    return msg || fallback;
  }
  if (typeof reason === "string") {
    const msg = reason.trim();
    return msg || fallback;
  }
  return fallback;
}

function normalizeInput(input: NoticeInput): {
  title: string;
  body: string;
  tone: NoticeTone;
  source?: string;
  durationMs?: number;
  priority?: boolean;
} | null {
  const title = input.title.trim();
  const body = (input.body ?? "").trim();
  if (!title && !body) return null;
  const source = input.source?.trim() || undefined;
  const priority = input.priority ? true : undefined;
  const maxDuration = priority ? 30000 : 15000;
  const durationMs =
    typeof input.durationMs === "number" && Number.isFinite(input.durationMs)
      ? Math.round(Math.min(maxDuration, Math.max(1000, input.durationMs)))
      : undefined;
  return {
    title: title || body,
    body: title ? body : "",
    tone: input.tone ?? "info",
    source,
    durationMs,
    priority,
  };
}

function dispatch(input: NoticeInput): void {
  const clean = normalizeInput(input);
  if (!clean) return;

  if (desktop()) {
    void api.notifyShow(clean).catch(() => undefined);
    return;
  }

  if (!browserPrefs.enabled) return;
  browserSeq += 1;
  const isPriority = Boolean(clean.priority);
  const next: NoticePayload = {
    id: browserSeq,
    title: clean.title,
    body: clean.body,
    tone: clean.tone,
    source: clean.source ?? null,
    priority: isPriority,
    durationMs: clean.durationMs ?? (isPriority ? Math.max(browserPrefs.durationMs, 12000) : browserPrefs.durationMs),
    position: browserPrefs.position,
    showProgress: browserPrefs.showProgress,
    compact: browserPrefs.compact,
    sound: browserPrefs.sound || isPriority,
  };
  if (isPriority) {
    emitBrowser([next, ...currentBrowserStack].slice(0, MAX_STACK_ITEMS));
  } else {
    const firstNormalIdx = currentBrowserStack.findIndex((item) => !item.priority);
    const insertAt = firstNormalIdx === -1 ? currentBrowserStack.length : firstNormalIdx;
    const merged = [
      ...currentBrowserStack.slice(0, insertAt),
      next,
      ...currentBrowserStack.slice(insertAt),
    ];
    emitBrowser(merged.slice(0, MAX_STACK_ITEMS));
  }
}

function dismiss(id?: number): void {
  if (desktop()) {
    void api.notifyDismiss(id).catch(() => undefined);
    return;
  }
  if (typeof id === "number") {
    emitBrowser(currentBrowserStack.filter((item) => item.id !== id));
    return;
  }
  emitBrowser([]);
}

/**
 * Централизованный API уведомлений Lumen.
 *
 * В desktop-режиме показывает системное оверлей-уведомление в позиции из настроек;
 * в браузерном превью — аккуратный fallback-стек с теми же настройками.
 */
export const notify = {
  show: (input: NoticeInput) => dispatch(input),

  info: (title: string, body?: string, options?: NoticeOptions) =>
    dispatch({ ...options, title, body, tone: "info" }),

  success: (title: string, body?: string, options?: NoticeOptions) =>
    dispatch({ ...options, title, body, tone: "success" }),

  warn: (title: string, body?: string, options?: NoticeOptions) =>
    dispatch({ ...options, title, body, tone: "warning" }),

  error: (title: string, bodyOrReason?: unknown, options?: NoticeOptions) => {
    const body = bodyOrReason === undefined ? "" : extractErrorMessage(bodyOrReason);
    dispatch({ ...options, title, body, tone: "error" });
  },

  /** Удобный хелпер для `.catch((err) => notify.fromError(err, "Не сохранилось"))`. */
  fromError: (reason: unknown, fallback: string, options?: NoticeOptions) => {
    const message = extractErrorMessage(reason);
    if (message && message !== fallback) {
      dispatch({ ...options, title: fallback, body: message, tone: "error" });
    } else {
      dispatch({ ...options, title: fallback, tone: "error" });
    }
  },

  dismiss,

  /** Синхронизирует локальные настройки для браузерного превью. */
  setBrowserPrefs: (prefs: Partial<NotificationPrefs>) => {
    browserPrefs = clampNotificationPrefs(prefs);
    if (!browserPrefs.enabled && currentBrowserStack.length > 0) {
      emitBrowser([]);
      return;
    }
    if (currentBrowserStack.length > 0) {
      emitBrowser(
        currentBrowserStack.map((item) => ({
          ...item,
          position: browserPrefs.position,
          showProgress: browserPrefs.showProgress,
          compact: browserPrefs.compact,
          sound: browserPrefs.sound,
        })),
      );
    }
  },

  subscribeBrowser: (listener: BrowserNoticeListener) => {
    listeners.add(listener);
    listener(currentBrowserStack[0] ?? null);
    return () => {
      listeners.delete(listener);
    };
  },

  subscribeBrowserStack: (listener: BrowserStackListener) => {
    stackListeners.add(listener);
    listener(currentBrowserStack);
    return () => {
      stackListeners.delete(listener);
    };
  },
};
