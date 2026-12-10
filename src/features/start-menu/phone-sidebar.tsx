import { type CSSProperties, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { listen } from "@tauri-apps/api/event";

import { PhoneEmbeddedScreen } from "@features/phone/embedded-screen";
import { loadMirrorPrefs } from "@features/phone/phone-prefs";
import { api, desktop } from "@shared/api";
import { formatBytes } from "@shared/lib/format";
import type {
  CompanionMediaItem,
  DiscoveredCompanion,
  DockPrefs,
  PhoneDevice,
  PhoneStatus,
  PhoneStreamMeta,
  StartMenuPrefs,
} from "@shared/model/types";
import {
  applyPhoneSidebarAdb,
  applyPhoneSidebarDiscovered,
  getCachedSidebarLargeThumb,
  getCachedSidebarThumb,
  getPhoneSidebarSnapshot,
  loadSidebarLargeThumb,
  loadSidebarThumb,
  refreshPhoneSidebarCache,
  SIDEBAR_MEDIA_DISPLAY_LIMIT,
  subscribePhoneSidebar,
} from "./phone-sidebar-cache";
import { deriveStartMenuThemeVars } from "./themes";

type MediaFilter = "all" | "photo" | "video" | "screenshot";

const MEDIA_FILTERS: ReadonlyArray<{ id: MediaFilter; label: string }> = [
  { id: "all", label: "Все" },
  { id: "photo", label: "Фото" },
  { id: "video", label: "Видео" },
  { id: "screenshot", label: "Скрины" },
];

function readyAdbDevice(devices: PhoneDevice[]): PhoneDevice | null {
  return devices.find((d) => d.state === "device") ?? null;
}

function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "0:00";
  const whole = Math.floor(seconds);
  const mins = Math.floor(whole / 60);
  const secs = whole % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

function formatTakenAt(ms: number): string {
  if (!ms) return "";
  const diffMin = Math.floor((Date.now() - ms) / 60_000);
  if (diffMin < 1) return "только что";
  if (diffMin < 60) return `${diffMin} мин назад`;
  const d = new Date(ms);
  const hh = d.getHours().toString().padStart(2, "0");
  const mm = d.getMinutes().toString().padStart(2, "0");
  return `${hh}:${mm}`;
}

function mediaKindBadge(kind: string): string {
  if (kind === "video") return "Видео";
  if (kind === "screenshot") return "Скрин";
  return "Фото";
}

function SidebarThumb({
  id,
  alt,
  className = "sm-phone-thumb-img",
}: {
  id: string;
  alt: string;
  className?: string;
}) {
  const holderRef = useRef<HTMLDivElement | null>(null);
  const [src, setSrc] = useState<string | null>(() => getCachedSidebarThumb(id));
  const [visible, setVisible] = useState(() => getCachedSidebarThumb(id) !== null);

  useEffect(() => {
    const cached = getCachedSidebarThumb(id);
    if (cached) {
      setSrc(cached);
      setVisible(true);
      return;
    }
    setSrc(null);
    const el = holderRef.current;
    if (!el || typeof IntersectionObserver === "undefined") {
      setVisible(true);
      return;
    }
    let stopped = false;
    const obs = new IntersectionObserver(
      (entries) => {
        if (stopped) return;
        if (entries.some((e) => e.isIntersecting)) {
          setVisible(true);
          obs.disconnect();
        }
      },
      { rootMargin: "160px" },
    );
    obs.observe(el);
    return () => {
      stopped = true;
      obs.disconnect();
    };
  }, [id]);

  useEffect(() => {
    if (!visible || src) return;
    let active = true;
    void loadSidebarThumb(id).then((url) => {
      if (active && url) setSrc(url);
    });
    return () => {
      active = false;
    };
  }, [id, visible, src]);

  return (
    <div ref={holderRef} className="size-full">
      {!src ? (
        <div className="sm-phone-thumb-skel" aria-hidden="true" />
      ) : (
        <img src={src} alt={alt} className={className} decoding="async" />
      )}
    </div>
  );
}

export function StartMenuPhoneSidebar({
  prefs,
  dockPrefs,
  open,
  onCloseMenu,
}: {
  prefs: StartMenuPrefs;
  dockPrefs: DockPrefs;
  open: boolean;
  onCloseMenu: () => void;
}) {
  const [snapshot, setSnapshot] = useState(getPhoneSidebarSnapshot);
  const { compInfo, live, adbStatus, media } = snapshot;

  const [filter, setFilter] = useState<MediaFilter>("all");
  const [previewId, setPreviewId] = useState<string | null>(null);
  const [largeSrc, setLargeSrc] = useState<string | null>(null);
  const [previewVideoUrl, setPreviewVideoUrl] = useState<string | null>(null);
  const [previewVideoErr, setPreviewVideoErr] = useState<string | null>(null);
  const [savedIds, setSavedIds] = useState<Record<string, boolean>>({});
  const [feedback, setFeedback] = useState("");
  const [pairCode, setPairCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [downloading, setDownloading] = useState<{
    id: string;
    openAfter: boolean;
    downloadedBytes: number;
    totalBytes: number;
    percent: number;
  } | null>(null);

  const [streamMeta, setStreamMeta] = useState<PhoneStreamMeta | null>(null);
  const [streamScreenOff, setStreamScreenOff] = useState(false);
  const packetHandlerRef = useRef<((raw: ArrayBuffer) => void) | null>(null);
  const pendingPacketsRef = useRef<ArrayBuffer[]>([]);

  const registerPacketHandler = useCallback((handler: ((raw: ArrayBuffer) => void) | null) => {
    packetHandlerRef.current = handler;
    if (handler && pendingPacketsRef.current.length > 0) {
      const queued = pendingPacketsRef.current.splice(0, pendingPacketsRef.current.length);
      for (const raw of queued) {
        handler(raw);
      }
    }
  }, []);

  const themeVars = useMemo(
    () => deriveStartMenuThemeVars(prefs, dockPrefs, "#e6e6e6"),
    [prefs, dockPrefs],
  );
  const sidebarStyle = useMemo(
    () =>
      ({
        ...themeVars,
        "--sm-h": `${prefs.height}px`,
      }) as CSSProperties,
    [themeVars, prefs.height],
  );

  const filteredMedia = useMemo(
    () =>
      (filter === "all" ? media : media.filter((m) => m.kind === filter)).slice(
        0,
        SIDEBAR_MEDIA_DISPLAY_LIMIT,
      ),
    [filter, media],
  );

  const previewIndex = previewId ? filteredMedia.findIndex((item) => item.id === previewId) : -1;
  const previewItem = previewIndex >= 0 ? filteredMedia[previewIndex] : null;

  const stepPreview = useCallback(
    (delta: -1 | 1) => {
      if (filteredMedia.length === 0 || previewIndex < 0) return;
      const nextIdx = (previewIndex + delta + filteredMedia.length) % filteredMedia.length;
      const next = filteredMedia[nextIdx];
      if (!next) return;
      setPreviewId(next.id);
      setFeedback("");
    },
    [filteredMedia, previewIndex],
  );

  useEffect(() => {
    setSnapshot(getPhoneSidebarSnapshot());
    return subscribePhoneSidebar(() => {
      setSnapshot(getPhoneSidebarSnapshot());
    });
  }, []);

  useEffect(() => {
    if (!open) return;
    void refreshPhoneSidebarCache();
  }, [open]);

  useEffect(() => {
    if (open) return;
    setPreviewId(null);
    if (desktop() && streamMeta) {
      void api.phoneStreamStop();
    }
    setStreamMeta(null);
    pendingPacketsRef.current = [];
  }, [open, streamMeta]);

  useEffect(() => {
    if (!previewItem) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        setPreviewId(null);
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        event.stopPropagation();
        stepPreview(-1);
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        event.stopPropagation();
        stepPreview(1);
      }
    };
    window.addEventListener("keydown", onKey, { capture: true });
    return () => window.removeEventListener("keydown", onKey, { capture: true });
  }, [previewItem, stepPreview]);

  useEffect(() => {
    if (!previewItem) {
      setLargeSrc(null);
      return;
    }
    const cached = getCachedSidebarLargeThumb(previewItem.id);
    setLargeSrc(cached);
    if (cached || !desktop()) return;
    let active = true;
    void loadSidebarLargeThumb(previewItem.id).then((url) => {
      if (active && url) setLargeSrc(url);
    });
    return () => {
      active = false;
    };
  }, [previewItem]);

  useEffect(() => {
    setPreviewVideoUrl(null);
    setPreviewVideoErr(null);
    if (!previewItem || previewItem.kind !== "video" || !desktop()) return;
    let active = true;
    void api
      .phoneCompanionMediaUrl(previewItem.id)
      .then((url) => {
        if (active) setPreviewVideoUrl(url);
      })
      .catch((err) => {
        if (active) {
          setPreviewVideoErr(err instanceof Error ? err.message : "Не удалось открыть видео");
        }
      });
    return () => {
      active = false;
    };
  }, [previewItem]);

  useEffect(() => {
    if (!desktop()) return;
    let active = true;
    let unStatus: (() => void) | null = null;
    let unDisc: (() => void) | null = null;
    let unEnded: (() => void) | null = null;
    let unDl: (() => void) | null = null;

    void listen<PhoneStatus>("phone:status", (e) => {
      if (active) applyPhoneSidebarAdb(e.payload);
    }).then((fn) => {
      if (active) unStatus = fn;
      else fn();
    });

    void listen<DiscoveredCompanion[]>("phone:companion-discovered", (e) => {
      if (active) applyPhoneSidebarDiscovered(e.payload);
    }).then((fn) => {
      if (active) unDisc = fn;
      else fn();
    });

    void listen<{ reason: string | null }>("phone:stream-ended", (e) => {
      if (!active) return;
      setStreamMeta(null);
      pendingPacketsRef.current = [];
      if (e.payload.reason) setFeedback(e.payload.reason);
    }).then((fn) => {
      if (active) unEnded = fn;
      else fn();
    });

    void listen<{
      id: string;
      downloadedBytes?: number;
      totalBytes?: number;
      percent: number;
      done: boolean;
    }>("phone:download-progress", (e) => {
      if (!active) return;
      const p = e.payload;
      if (p.done) {
        setDownloading((prev) => (prev && prev.id === p.id ? null : prev));
        return;
      }
      setDownloading((prev) => ({
        id: p.id,
        openAfter: prev?.id === p.id ? prev.openAfter : false,
        downloadedBytes: p.downloadedBytes ?? 0,
        totalBytes: p.totalBytes ?? 0,
        percent: p.percent,
      }));
    }).then((fn) => {
      if (active) unDl = fn;
      else fn();
    });

    return () => {
      active = false;
      unStatus?.();
      unDisc?.();
      unEnded?.();
      unDl?.();
    };
  }, []);

  useEffect(() => {
    return () => {
      if (desktop()) {
        void api.phoneStreamStop();
      }
    };
  }, []);

  useEffect(() => {
    if (!feedback) return;
    const id = window.setTimeout(() => setFeedback(""), 2400);
    return () => window.clearTimeout(id);
  }, [feedback]);

  const handleToggleScreen = async () => {
    if (adbStatus?.running) {
      setBusy(true);
      try {
        const next = await api.phoneMirrorStop();
        applyPhoneSidebarAdb(next);
      } finally {
        setBusy(false);
      }
      return;
    }
    if (streamMeta) {
      setBusy(true);
      try {
        await api.phoneStreamStop();
      } finally {
        setStreamMeta(null);
        pendingPacketsRef.current = [];
        setBusy(false);
      }
      return;
    }

    const mirrorPrefs = loadMirrorPrefs();
    const adbDev = readyAdbDevice(adbStatus?.devices ?? []);
    if (!adbStatus?.scrcpyFound || !adbDev) {
      setFeedback("Подключи ADB в настройках телефона");
      return;
    }
    setBusy(true);
    setFeedback("");
    pendingPacketsRef.current = [];
    setStreamScreenOff(mirrorPrefs.turnScreenOff);
    try {
      const meta = await api.phoneStreamStart(
        {
          serial: adbDev.serial,
          turnScreenOff: mirrorPrefs.turnScreenOff,
          maxSize: mirrorPrefs.maxSize,
        },
        (raw) => {
          if (packetHandlerRef.current) {
            packetHandlerRef.current(raw);
          } else if (pendingPacketsRef.current.length < 32) {
            pendingPacketsRef.current.push(raw);
          }
        },
      );
      setStreamMeta(meta);
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Не удалось открыть экран");
    } finally {
      setBusy(false);
    }
  };

  const handlePopOut = async () => {
    const mirrorPrefs = loadMirrorPrefs();
    const adbDev = readyAdbDevice(adbStatus?.devices ?? []);
    setBusy(true);
    try {
      if (streamMeta) {
        await api.phoneStreamStop();
        setStreamMeta(null);
      }
      const next = await api.phoneMirrorStart({
        serial: adbDev?.serial ?? null,
        alwaysOnTop: mirrorPrefs.alwaysOnTop,
        turnScreenOff: mirrorPrefs.turnScreenOff,
        audio: mirrorPrefs.audio,
        borderless: mirrorPrefs.borderless,
        maxSize: mirrorPrefs.maxSize,
      });
      applyPhoneSidebarAdb(next);
      onCloseMenu();
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Ошибка запуска окна");
    } finally {
      setBusy(false);
    }
  };

  const handleQuickPair = async (dev: DiscoveredCompanion) => {
    setBusy(true);
    try {
      await api.phoneCompanionPair(dev.host, pairCode, dev.port);
      setPairCode("");
      await refreshPhoneSidebarCache({ forceStatus: true, forceMedia: true });
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Неверный код");
    } finally {
      setBusy(false);
    }
  };

  const handleRetry = async () => {
    setBusy(true);
    try {
      await refreshPhoneSidebarCache({ forceStatus: true, forceMedia: true });
    } finally {
      setBusy(false);
    }
  };

  const handleCopyPhoto = async (item: CompanionMediaItem) => {
    setFeedback("Копирую…");
    try {
      await api.phoneCompanionCopyPhoto(item.id);
      setFeedback("Скопировано в буфер");
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Ошибка копирования");
    }
  };

  const handleDownload = async (item: CompanionMediaItem, openAfter: boolean) => {
    if (downloading) return;
    setDownloading({
      id: item.id,
      openAfter,
      downloadedBytes: 0,
      totalBytes: item.sizeBytes,
      percent: 0,
    });
    setFeedback("");
    try {
      await api.phoneCompanionDownload(item.id, item.filename, openAfter);
      setSavedIds((prev) => ({ ...prev, [item.id]: true }));
      setFeedback(openAfter ? "Открыто на ПК" : "Сохранено в Загрузки/Lumen");
      if (openAfter) {
        setPreviewId(null);
        onCloseMenu();
      }
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Ошибка скачивания");
    } finally {
      setDownloading((prev) => (prev?.id === item.id ? null : prev));
    }
  };

  const adbReady = readyAdbDevice(adbStatus?.devices ?? []);
  const screenActive = streamMeta !== null || Boolean(adbStatus?.running);

  const batLeft = live
    ? live.charging
      ? live.fastCharging
        ? "Быстрая зарядка"
        : "Зарядка"
      : "От батареи"
    : "";
  const batRight =
    live?.batteryEstimate && live.batteryEstimate !== batLeft ? live.batteryEstimate : "";

  const modal =
    previewItem && typeof document !== "undefined"
      ? createPortal(
          <div
            className="fixed inset-0 z-50 flex items-center justify-center p-6 font-[Segoe_UI_Variable_Text,Segoe_UI,sans-serif] select-none"
            style={themeVars as CSSProperties}
          >
            <button
              type="button"
              className="absolute inset-0 cursor-default border-0 bg-transparent p-0"
              aria-label="Закрыть предпросмотр"
              onClick={() => setPreviewId(null)}
            />
            <div
              className="relative z-[1] flex max-h-[min(88vh,500px)] w-full max-w-[440px] flex-col overflow-hidden rounded-[20px] border border-[var(--sm-border)] bg-[rgba(var(--sm-bg-rgb,20,23,22),0.96)] text-[var(--sm-ink)] shadow-[0_24px_64px_rgba(0,0,0,0.75)] backdrop-blur-2xl"
              role="dialog"
              aria-modal="true"
              aria-label={previewItem.filename}
            >
              <div className="flex items-center justify-between gap-2 border-b border-[var(--sm-border-soft)] px-3.5 py-2.5">
                <div className="flex min-w-0 items-center gap-2">
                  <span className="inline-flex shrink-0 items-center rounded-full bg-[var(--sm-surface-strong)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--sm-accent)]">
                    {mediaKindBadge(previewItem.kind)}
                  </span>
                  <span className="truncate font-mono text-[11.5px] text-[var(--sm-ink)]">
                    {previewItem.filename}
                  </span>
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  <button
                    type="button"
                    aria-label="Предыдущий"
                    disabled={filteredMedia.length <= 1}
                    onClick={() => stepPreview(-1)}
                    className="inline-flex size-7 items-center justify-center rounded-lg border-0 bg-transparent p-0 text-[15px] text-[var(--sm-muted)] enabled:hover:bg-[var(--sm-hover)] enabled:hover:text-[var(--sm-ink)] disabled:opacity-40"
                  >
                    ‹
                  </button>
                  <button
                    type="button"
                    aria-label="Следующий"
                    disabled={filteredMedia.length <= 1}
                    onClick={() => stepPreview(1)}
                    className="inline-flex size-7 items-center justify-center rounded-lg border-0 bg-transparent p-0 text-[15px] text-[var(--sm-muted)] enabled:hover:bg-[var(--sm-hover)] enabled:hover:text-[var(--sm-ink)] disabled:opacity-40"
                  >
                    ›
                  </button>
                  <button
                    type="button"
                    aria-label="Закрыть"
                    onClick={() => setPreviewId(null)}
                    className="inline-flex size-7 items-center justify-center rounded-lg border-0 bg-transparent p-0 text-[15px] text-[var(--sm-muted)] hover:bg-[var(--sm-hover)] hover:text-[var(--sm-ink)]"
                  >
                    ×
                  </button>
                </div>
              </div>

              <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3.5">
                <div className="relative aspect-[4/3] w-full shrink-0 overflow-hidden rounded-xl border border-[var(--sm-border-soft)] bg-black">
                  {previewItem.kind === "video" ? (
                    previewVideoUrl ? (
                      <video
                        key={previewItem.id}
                        src={previewVideoUrl}
                        poster={largeSrc ?? getCachedSidebarThumb(previewItem.id) ?? undefined}
                        controls
                        autoPlay
                        playsInline
                        className="size-full object-contain"
                      />
                    ) : (
                      <>
                        {largeSrc ? (
                          <img
                            src={largeSrc}
                            alt={previewItem.filename}
                            className="size-full object-contain"
                          />
                        ) : (
                          <SidebarThumb
                            id={previewItem.id}
                            alt={previewItem.filename}
                            className="size-full object-contain"
                          />
                        )}
                        <div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-black/45 text-[11.5px] text-white/85">
                          {previewVideoErr ?? "Подключаю видео…"}
                        </div>
                      </>
                    )
                  ) : largeSrc ? (
                    <img
                      src={largeSrc}
                      alt={previewItem.filename}
                      className="size-full object-contain"
                    />
                  ) : (
                    <SidebarThumb
                      id={previewItem.id}
                      alt={previewItem.filename}
                      className="size-full object-contain"
                    />
                  )}
                </div>

                <p className="m-0 font-mono text-[11px] text-[var(--sm-muted)] tabular-nums">
                  {previewItem.width}×{previewItem.height} · {formatBytes(previewItem.sizeBytes)}
                  {previewItem.takenAtMs ? ` · ${formatTakenAt(previewItem.takenAtMs)}` : ""}
                </p>

                <div
                  className={
                    previewItem.kind === "video"
                      ? "grid grid-cols-2 gap-2"
                      : "grid grid-cols-3 gap-2"
                  }
                >
                  {previewItem.kind !== "video" ? (
                    <button
                      type="button"
                      disabled={downloading !== null}
                      onClick={() => void handleCopyPhoto(previewItem)}
                      className="rounded-[10px] border border-[var(--sm-border)] bg-[var(--sm-surface-strong)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--sm-ink)] transition-colors enabled:hover:bg-[var(--sm-hover)] disabled:opacity-45"
                    >
                      Копировать
                    </button>
                  ) : null}
                  <button
                    type="button"
                    disabled={downloading !== null}
                    onClick={() => void handleDownload(previewItem, false)}
                    className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-[var(--sm-border)] bg-[var(--sm-surface-strong)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--sm-ink)] transition-colors enabled:hover:bg-[var(--sm-hover)] disabled:opacity-45"
                  >
                    {downloading?.id === previewItem.id && !downloading.openAfter
                      ? downloading.percent > 0
                        ? `${downloading.percent}%`
                        : "Скачивание…"
                      : savedIds[previewItem.id]
                        ? "Скачано"
                        : "На ПК"}
                  </button>
                  <button
                    type="button"
                    disabled={downloading !== null}
                    onClick={() => void handleDownload(previewItem, true)}
                    className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-[var(--sm-border)] bg-[var(--sm-surface)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--sm-ink)] transition-colors enabled:hover:bg-[var(--sm-hover)] disabled:opacity-45"
                  >
                    {downloading?.id === previewItem.id && downloading.openAfter
                      ? downloading.percent > 0
                        ? `${downloading.percent}%`
                        : "Скачивание…"
                      : "Открыть"}
                  </button>
                </div>

                {downloading?.id === previewItem.id ? (
                  <div className="flex flex-col gap-1.5 rounded-xl border border-[var(--sm-border-soft)] bg-[var(--sm-surface)] px-2.5 py-2">
                    <div className="flex items-center justify-between gap-2 text-[11px]">
                      <span className="text-[var(--sm-ink)]">Скачивание файла…</span>
                      <span className="font-mono text-[var(--sm-muted)] tabular-nums">
                        {formatBytes(downloading.downloadedBytes)} /{" "}
                        {formatBytes(downloading.totalBytes || previewItem.sizeBytes)} ·{" "}
                        {downloading.percent}%
                      </span>
                    </div>
                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--sm-surface-strong)]">
                      <div
                        className="h-full rounded-full bg-[var(--sm-accent)] transition-[width] duration-100"
                        style={{ width: `${Math.max(6, downloading.percent)}%` }}
                      />
                    </div>
                  </div>
                ) : null}

                {feedback ? (
                  <p className="m-0 text-center text-[11px] text-[var(--sm-accent)]">{feedback}</p>
                ) : null}
              </div>
            </div>
          </div>,
          document.body,
        )
      : null;

  return (
    <>
      <aside
        className={`sm-phone-shell${prefs.blur ? " is-blur" : ""}`}
        style={sidebarStyle}
        aria-label="Смартфон"
      >
        {streamMeta ? (
          <div className="sm-phone-stream-wrap">
            <PhoneEmbeddedScreen
              meta={streamMeta}
              initialScreenOff={streamScreenOff}
              registerPacketHandler={registerPacketHandler}
              onStop={() => void handleToggleScreen()}
              onPopOut={() => void handlePopOut()}
              onError={(msg) => setFeedback(msg)}
            />
          </div>
        ) : !compInfo?.paired || !live ? (
          <div className="sm-phone-body">
            <div className="sm-phone-head">
              <div className="sm-phone-title">
                <b>{compInfo?.paired ? (compInfo.deviceName ?? "Смартфон") : "Смартфон"}</b>
                <small>
                  {compInfo?.paired
                    ? "Lumen Companion не в сети"
                    : "Подключи Lumen Companion"}
                </small>
              </div>
              <span className="sm-phone-dot" />
            </div>

            {!compInfo?.paired && compInfo?.discovered && compInfo.discovered.length > 0 ? (
              <div className="sm-phone-card">
                <div className="sm-phone-disc-name">
                  {compInfo.discovered[0].deviceName} · {compInfo.discovered[0].host}
                </div>
                <div className="sm-phone-pair-row">
                  <input
                    type="text"
                    value={pairCode}
                    onChange={(e) => setPairCode(e.target.value)}
                    placeholder="Код"
                    maxLength={7}
                    className="sm-phone-input"
                  />
                  <button
                    type="button"
                    disabled={busy || pairCode.replace(/\D/g, "").length !== 6}
                    onClick={() => void handleQuickPair(compInfo.discovered[0])}
                    className="sm-phone-btn"
                  >
                    Связать
                  </button>
                </div>
              </div>
            ) : (
              <div className="sm-phone-card">
                <p className="sm-phone-hint">
                  {compInfo?.paired
                    ? "Проверь, что на телефоне запущен Lumen Companion и включён Wi-Fi."
                    : "Открой Lumen Companion на телефоне и свяжи устройства в настройках телефона."}
                </p>
                {compInfo?.paired ? (
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleRetry()}
                    className="sm-phone-btn"
                  >
                    Повторить
                  </button>
                ) : null}
              </div>
            )}

            {adbReady && adbStatus?.scrcpyFound ? (
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleToggleScreen()}
                className="sm-phone-btn is-primary"
              >
                {screenActive ? "Закрыть экран" : `Открыть экран (${adbReady.model})`}
              </button>
            ) : null}

            {feedback ? <p className="sm-phone-feedback">{feedback}</p> : null}
          </div>
        ) : (
          <div className="sm-phone-body">
            {/* Шапка и заряд */}
            <div className="sm-phone-head">
              <div className="sm-phone-title">
                <b>{live.deviceName}</b>
                <small>Android {live.androidVersion}</small>
              </div>
              <div className="sm-phone-bat-pill">
                <span className="sm-phone-dot is-online" />
                <b>{live.batteryPercent}%</b>
              </div>
            </div>

            <div className="sm-phone-meter">
              <i
                style={{
                  width: `${Math.max(6, live.batteryPercent)}%`,
                  background: live.charging ? "#3c9a62" : "var(--sm-accent)",
                }}
              />
            </div>
            <div className="sm-phone-bat-meta">
              <span>{batLeft}</span>
              {batRight ? <span>{batRight}</span> : null}
            </div>

            {/* Последние медиа */}
            <div className="sm-phone-media-head">
              <span>Медиа</span>
              <div className="sm-phone-filters">
                {MEDIA_FILTERS.map((f) => (
                  <button
                    key={f.id}
                    type="button"
                    aria-pressed={filter === f.id}
                    onClick={() => {
                      setFilter(f.id);
                      setPreviewId(null);
                    }}
                    className="sm-phone-filter"
                  >
                    {f.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto overflow-x-hidden pr-0.5 [scrollbar-width:thin] [scrollbar-color:rgba(255,255,255,0.16)_transparent]">
              {filteredMedia.length === 0 ? (
                <div className="sm-phone-empty">Нет медиа в этом фильтре</div>
              ) : (
                <div className="sm-phone-grid">
                  {filteredMedia.map((item) => {
                    const selected = previewItem?.id === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        aria-pressed={selected}
                        aria-label={item.filename}
                        onClick={() => {
                          setFeedback("");
                          setPreviewId(item.id);
                        }}
                        className="sm-phone-thumb"
                      >
                        <SidebarThumb id={item.id} alt={item.filename} />
                        {item.kind === "video" && item.durationSec != null ? (
                          <span className="sm-phone-thumb-badge">
                            {formatDuration(item.durationSec)}
                          </span>
                        ) : null}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        )}
      </aside>
      {modal}
    </>
  );
}
