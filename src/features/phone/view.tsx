import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { useMainState } from "@entities/app";
import { api, desktop } from "@shared/api";
import type {
  CompanionInfo,
  CompanionLiveStatus,
  CompanionMediaItem,
  DiscoveredCompanion,
  PcReceivedFile,
  PhoneDevice,
  PhoneStatus,
  PhoneStreamMeta,
} from "@shared/model/types";
import { PhoneEmbeddedScreen } from "./embedded-screen";
import {
  MEDIA_PAGE_SIZE,
  buildPaginationTokens,
  clampPage,
  sliceMediaPage,
} from "./media-pagination";
import { formatDuration, type MediaFilter, type RingerMode } from "./mocks";
import { enqueueThumbLoad, loadMirrorPrefs, onPhoneChanged } from "./phone-prefs";

const RINGER_LABELS: Record<RingerMode, string> = {
  sound: "Звук",
  vibrate: "Вибро",
  silent: "Без звука",
};

const MEDIA_FILTERS: ReadonlyArray<{ id: MediaFilter; label: string }> = [
  { id: "all", label: "Все" },
  { id: "photo", label: "Фото" },
  { id: "video", label: "Видео" },
  { id: "screenshot", label: "Скрины" },
];

function nextRinger(current: string): RingerMode {
  if (current === "sound") return "vibrate";
  if (current === "vibrate") return "silent";
  return "sound";
}

function clampBars(val: number): 0 | 1 | 2 | 3 | 4 {
  if (val <= 0) return 0;
  if (val === 1) return 1;
  if (val === 2) return 2;
  if (val === 3) return 3;
  return 4;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} Б`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} КБ`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} МБ`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} ГБ`;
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

function bufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  const chunk = 8192;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

function batteryFill(percent: number, charging: boolean, connected: boolean): string {
  if (!connected) {
    return "color-mix(in srgb, var(--color-faint) 55%, var(--color-meter))";
  }
  if (charging) return "#3c9a62";
  if (percent <= 15) return "var(--color-warn)";
  if (percent <= 30) return "var(--color-mid)";
  return "linear-gradient(90deg, color-mix(in srgb, var(--color-meter-fill) 72%, var(--color-muted)), var(--color-meter-fill))";
}

function signalQuality(bars: number, enabled: boolean): string {
  if (!enabled || bars <= 0) return "нет сигнала";
  if (bars >= 4) return "отличный сигнал";
  if (bars === 3) return "хороший сигнал";
  if (bars === 2) return "средний сигнал";
  return "слабый сигнал";
}

function mediaKindBadge(kind: string): string {
  if (kind === "video") return "Видео";
  if (kind === "screenshot") return "Скрин";
  return "Фото";
}

function pcFileKindBadge(kind: string): string {
  if (kind === "image") return "Фото";
  if (kind === "video") return "Видео";
  if (kind === "audio") return "Аудио";
  if (kind === "doc") return "Док";
  if (kind === "archive") return "Архив";
  return "Файл";
}

function readyAdbDevice(devices: PhoneDevice[]): PhoneDevice | null {
  return devices.find((d) => d.state === "device") ?? null;
}

function MediaThumb({ id, alt }: { id: string; alt: string }) {
  const holderRef = useRef<HTMLDivElement | null>(null);
  const [visible, setVisible] = useState(false);
  const [src, setSrc] = useState<string | null>(null);

  useEffect(() => {
    setSrc(null);
    setVisible(false);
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
      { rootMargin: "240px" },
    );
    obs.observe(el);
    return () => {
      stopped = true;
      obs.disconnect();
    };
  }, [id]);

  useEffect(() => {
    if (!visible) return;
    const controller = new AbortController();
    void enqueueThumbLoad(() => api.phoneCompanionThumb(id, 360), controller.signal)
      .then((url) => {
        if (!controller.signal.aborted && url) setSrc(url);
      })
      .catch(() => {});
    return () => {
      controller.abort();
    };
  }, [id, visible]);

  return (
    <div ref={holderRef} className="size-full">
      {!src ? (
        <div className="size-full animate-pulse bg-surface" aria-hidden="true" />
      ) : (
        <img src={src} alt={alt} className="size-full object-cover" loading="lazy" />
      )}
    </div>
  );
}

export function PhoneView() {
  const mainState = useMainState();

  const [compInfo, setCompInfo] = useState<CompanionInfo | null>(null);
  const [live, setLive] = useState<CompanionLiveStatus | null>(null);
  const [adbStatus, setAdbStatus] = useState<PhoneStatus | null>(null);

  const [media, setMedia] = useState<CompanionMediaItem[]>([]);
  const [mediaPage, setMediaPage] = useState(1);
  const [mediaFilter, setMediaFilter] = useState<MediaFilter>("all");
  const [thumbsLarge, setThumbsLarge] = useState<Record<string, string>>({});
  const [savedPaths, setSavedPaths] = useState<Record<string, string>>({});
  const [pcFiles, setPcFiles] = useState<PcReceivedFile[]>([]);
  const mediaSectionRef = useRef<HTMLElement | null>(null);

  const [streamMeta, setStreamMeta] = useState<PhoneStreamMeta | null>(null);
  const [streamScreenOff, setStreamScreenOff] = useState(false);
  const packetHandlerRef = useRef<((raw: ArrayBuffer) => void) | null>(null);
  const pendingPacketsRef = useRef<ArrayBuffer[]>([]);

  const [pairCode, setPairCode] = useState("");
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [syncNote, setSyncNote] = useState("");
  const [previewId, setPreviewId] = useState<string | null>(null);
  const [previewFeedback, setPreviewFeedback] = useState("");
  const [previewVideoUrl, setPreviewVideoUrl] = useState<string | null>(null);
  const [previewVideoErr, setPreviewVideoErr] = useState<string | null>(null);
  const [downloadState, setDownloadState] = useState<{
    id: string;
    openAfter: boolean;
    downloadedBytes: number;
    totalBytes: number;
    percent: number;
  } | null>(null);

  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const registerPacketHandler = useCallback((handler: ((raw: ArrayBuffer) => void) | null) => {
    packetHandlerRef.current = handler;
    if (handler && pendingPacketsRef.current.length > 0) {
      const queued = pendingPacketsRef.current.splice(0, pendingPacketsRef.current.length);
      for (const raw of queued) {
        handler(raw);
      }
    }
  }, []);

  const loadPcFiles = useCallback(async () => {
    if (!desktop()) return;
    try {
      const files = await api.phoneCompanionPcFiles();
      setPcFiles(files);
    } catch {
      // Игнорируем временную ошибку чтения папки
    }
  }, []);

  const loadLiveAndMedia = useCallback(async () => {
    if (!desktop()) return;
    try {
      const st = await api.phoneCompanionStatus();
      setLive(st);
      setError(null);
      const items = await api.phoneCompanionMedia(0);
      setMedia(items);
    } catch (err) {
      setLive(null);
      setError(err instanceof Error ? err.message : "Телефон не отвечает");
    }
  }, []);

  const loadAll = useCallback(async () => {
    try {
      void loadPcFiles();
      const [cInfo, pStat] = await Promise.all([api.phoneCompanionInfo(), api.phoneStatus()]);
      setCompInfo(cInfo);
      setAdbStatus(pStat);
      if (cInfo.paired) {
        await loadLiveAndMedia();
      } else {
        setLive(null);
        setMedia([]);
      }
    } catch {
      // Оставляем прежнее состояние
    }
  }, [loadLiveAndMedia, loadPcFiles]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    return onPhoneChanged(() => {
      void loadAll();
    });
  }, [loadAll]);

  useEffect(() => {
    if (!desktop()) return;
    let active = true;
    let unlistenStatus: (() => void) | null = null;
    let unlistenDisc: (() => void) | null = null;
    let unlistenEnded: (() => void) | null = null;
    let unlistenPcFiles: (() => void) | null = null;
    let unlistenMediaChanged: (() => void) | null = null;
    let unlistenDlProgress: (() => void) | null = null;

    void listen<PhoneStatus>("phone:status", (event) => {
      if (!active) return;
      setAdbStatus(event.payload);
      if (event.payload.lastError && !event.payload.running) {
        setError(event.payload.lastError);
      }
    }).then((fn) => {
      if (active) unlistenStatus = fn;
      else fn();
    });

    void listen<DiscoveredCompanion[]>("phone:companion-discovered", (event) => {
      if (!active) return;
      setCompInfo((prev) => (prev ? { ...prev, discovered: event.payload } : prev));
    }).then((fn) => {
      if (active) unlistenDisc = fn;
      else fn();
    });

    void listen<{ reason: string | null }>("phone:stream-ended", (event) => {
      if (!active) return;
      setStreamMeta(null);
      pendingPacketsRef.current = [];
      if (event.payload.reason) {
        setError(event.payload.reason);
      }
    }).then((fn) => {
      if (active) unlistenEnded = fn;
      else fn();
    });

    void listen("phone:pc-files-changed", () => {
      if (active) void loadPcFiles();
    }).then((fn) => {
      if (active) unlistenPcFiles = fn;
      else fn();
    });

    void listen("phone:media-changed", () => {
      if (!active) return;
      void api
        .phoneCompanionMedia(0)
        .then((items) => {
          if (active) setMedia(items);
        })
        .catch(() => {});
    }).then((fn) => {
      if (active) unlistenMediaChanged = fn;
      else fn();
    });

    void listen<{
      id: string;
      downloadedBytes: number;
      totalBytes: number;
      percent: number;
      done: boolean;
    }>("phone:download-progress", (event) => {
      if (!active) return;
      const p = event.payload;
      if (p.done) {
        setDownloadState((prev) => (prev && prev.id === p.id ? null : prev));
        return;
      }
      setDownloadState((prev) => ({
        id: p.id,
        openAfter: prev?.id === p.id ? prev.openAfter : false,
        downloadedBytes: p.downloadedBytes,
        totalBytes: p.totalBytes || (prev?.id === p.id ? prev.totalBytes : 0),
        percent: p.percent,
      }));
    }).then((fn) => {
      if (active) unlistenDlProgress = fn;
      else fn();
    });

    return () => {
      active = false;
      unlistenStatus?.();
      unlistenDisc?.();
      unlistenEnded?.();
      unlistenPcFiles?.();
      unlistenMediaChanged?.();
      unlistenDlProgress?.();
    };
  }, [loadPcFiles]);

  // Фоновый опрос живой телеметрии каждые 5 секунд + дозагрузка медиа при возврате в окно
  useEffect(() => {
    if (!desktop() || !compInfo?.paired) return;
    let lastFocusPull = 0;
    const pullOnFocus = () => {
      if (document.visibilityState === "hidden") return;
      const now = Date.now();
      if (now - lastFocusPull < 3000) return;
      lastFocusPull = now;
      void api
        .phoneCompanionMedia(0)
        .then((items) => setMedia(items))
        .catch(() => {});
    };
    window.addEventListener("focus", pullOnFocus);
    document.addEventListener("visibilitychange", pullOnFocus);

    const id = window.setInterval(() => {
      void api
        .phoneCompanionStatus()
        .then((st) => {
          setLive(st);
          setError(null);
        })
        .catch(() => {
          setLive(null);
        });
    }, 5000);
    return () => {
      window.clearInterval(id);
      window.removeEventListener("focus", pullOnFocus);
      document.removeEventListener("visibilitychange", pullOnFocus);
    };
  }, [compInfo?.paired]);

  // Автоматическое закрытие встроенного экрана при уходе со вкладки
  useEffect(() => {
    return () => {
      if (desktop()) {
        void api.phoneStreamStop();
      }
    };
  }, []);

  useEffect(() => {
    if (!syncNote) return;
    const id = window.setTimeout(() => setSyncNote(""), 2500);
    return () => window.clearTimeout(id);
  }, [syncNote]);

  const filteredMedia =
    mediaFilter === "all" ? media : media.filter((item) => item.kind === mediaFilter);
  const pageData = sliceMediaPage(filteredMedia, mediaPage, MEDIA_PAGE_SIZE);
  const previewIndex = previewId ? filteredMedia.findIndex((item) => item.id === previewId) : -1;
  const previewItem = previewIndex >= 0 ? filteredMedia[previewIndex] : null;

  const stepPreview = useCallback(
    (delta: -1 | 1) => {
      if (filteredMedia.length === 0 || previewIndex < 0) return;
      const nextIdx = (previewIndex + delta + filteredMedia.length) % filteredMedia.length;
      const next = filteredMedia[nextIdx];
      if (!next) return;
      setPreviewId(next.id);
      setMediaPage(Math.floor(nextIdx / MEDIA_PAGE_SIZE) + 1);
      setPreviewFeedback("");
    },
    [filteredMedia, previewIndex],
  );

  useEffect(() => {
    if (!previewItem) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        setPreviewId(null);
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        stepPreview(-1);
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        stepPreview(1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [previewItem, stepPreview]);

  useEffect(() => {
    if (!previewItem || !desktop() || thumbsLarge[previewItem.id]) return;
    void enqueueThumbLoad(() => api.phoneCompanionThumb(previewItem.id, 720))
      .then((url) => {
        setThumbsLarge((prev) => ({ ...prev, [previewItem.id]: url }));
      })
      .catch(() => {});
  }, [previewItem, thumbsLarge]);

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
    if (mediaPage > pageData.totalPages) {
      setMediaPage(pageData.totalPages);
    }
  }, [mediaPage, pageData.totalPages]);

  const goToPage = useCallback(
    (target: number) => {
      setMediaPage(clampPage(target, pageData.totalPages));
      const section = mediaSectionRef.current;
      if (section && section.getBoundingClientRect().top < 0) {
        section.scrollIntoView({ behavior: "smooth", block: "start" });
      }
    },
    [pageData.totalPages],
  );

  const handleQuickPair = async (dev: DiscoveredCompanion) => {
    setBusyAction("pair");
    setError(null);
    try {
      const next = await api.phoneCompanionPair(dev.host, pairCode, dev.port);
      setCompInfo(next);
      setPairCode("");
      await loadLiveAndMedia();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось привязать телефон");
    } finally {
      setBusyAction(null);
    }
  };

  const handleToggleScreen = async () => {
    if (adbStatus?.running) {
      setBusyAction("stop-ext");
      try {
        const next = await api.phoneMirrorStop();
        setAdbStatus(next);
      } finally {
        setBusyAction(null);
      }
      return;
    }

    if (streamMeta) {
      setBusyAction("stream-stop");
      try {
        await api.phoneStreamStop();
      } finally {
        setStreamMeta(null);
        pendingPacketsRef.current = [];
        setBusyAction(null);
      }
      return;
    }

    const prefs = loadMirrorPrefs();
    const adbDev = readyAdbDevice(adbStatus?.devices ?? []);
    if (!adbStatus?.scrcpyFound || !adbDev) {
      mainState.setFeatureSettings("phone");
      return;
    }

    setBusyAction("stream-start");
    setError(null);
    pendingPacketsRef.current = [];
    setStreamScreenOff(prefs.turnScreenOff);
    try {
      const meta = await api.phoneStreamStart(
        {
          serial: adbDev.serial,
          turnScreenOff: prefs.turnScreenOff,
          maxSize: prefs.maxSize,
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
      setError(err instanceof Error ? err.message : "Не удалось открыть экран");
    } finally {
      setBusyAction(null);
    }
  };

  const handlePopOutWindow = async () => {
    const prefs = loadMirrorPrefs();
    const adbDev = readyAdbDevice(adbStatus?.devices ?? []);
    setBusyAction("popout");
    setError(null);
    try {
      if (streamMeta) {
        await api.phoneStreamStop();
        setStreamMeta(null);
      }
      const next = await api.phoneMirrorStart({
        serial: adbDev?.serial ?? null,
        alwaysOnTop: prefs.alwaysOnTop,
        turnScreenOff: prefs.turnScreenOff,
        audio: prefs.audio,
        borderless: prefs.borderless,
        maxSize: prefs.maxSize,
      });
      setAdbStatus(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось открыть окно scrcpy");
    } finally {
      setBusyAction(null);
    }
  };

  const handleAction = async (action: string, value?: string) => {
    setBusyAction(`act:${action}`);
    setError(null);
    try {
      const next = await api.phoneCompanionAction(action, value);
      setLive(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Ошибка команды");
    } finally {
      setBusyAction(null);
    }
  };

  const handleUploadFiles = async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    setBusyAction("upload");
    setError(null);
    try {
      let count = 0;
      for (const file of Array.from(files)) {
        const buf = await file.arrayBuffer();
        await api.phoneCompanionUpload(
          file.name,
          file.type || "application/octet-stream",
          bufferToBase64(buf),
        );
        count++;
      }
      setSyncNote(`Отправлено на телефон: ${count}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось отправить файл");
    } finally {
      setBusyAction(null);
      if (fileInputRef.current) fileInputRef.current.value = "";
    }
  };

  const handleDownload = async (item: CompanionMediaItem, openAfter: boolean) => {
    if (downloadState) return;
    setDownloadState({
      id: item.id,
      openAfter,
      downloadedBytes: 0,
      totalBytes: item.sizeBytes,
      percent: 0,
    });
    setPreviewFeedback("");
    try {
      const path = await api.phoneCompanionDownload(item.id, item.filename, openAfter);
      setSavedPaths((prev) => ({ ...prev, [item.id]: path }));
      setPreviewFeedback(`Сохранено: ${path}`);
      void loadPcFiles();
    } catch (err) {
      setPreviewFeedback(err instanceof Error ? err.message : "Ошибка скачивания");
    } finally {
      setDownloadState((prev) => (prev?.id === item.id ? null : prev));
    }
  };

  const handleCopyPhoto = async (item: CompanionMediaItem) => {
    setPreviewFeedback("Копирую в буфер…");
    try {
      await api.phoneCompanionCopyPhoto(item.id);
      setPreviewFeedback("Скопировано в буфер Windows");
    } catch (err) {
      setPreviewFeedback(err instanceof Error ? err.message : "Ошибка копирования");
    }
  };

  const handleOpenPcFile = async (path: string, reveal: boolean) => {
    try {
      await api.phoneCompanionOpenPcFile(path, reveal);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось открыть файл");
    }
  };

  const handleDeletePcFile = async (path: string) => {
    try {
      const next = await api.phoneCompanionDeletePcFile(path);
      setPcFiles(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось удалить файл");
    }
  };

  const cardSurface =
    "rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3";
  const busy = busyAction !== null;
  const adbReady = readyAdbDevice(adbStatus?.devices ?? []);
  const screenActive = streamMeta !== null || Boolean(adbStatus?.running);

  const renderPcFilesSection = () => (
    <section className={cardSurface}>
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <span className="text-[11px] text-faint">Данные на ПК</span>
          <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-[7px] py-px font-mono text-[10px] text-signal tabular-nums">
            {pcFiles.length}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={() => void api.phoneCompanionOpenDownloadDir()}
            className="rounded-full border border-line bg-panel px-2 py-0.5 text-[10.5px] text-muted hover:text-ink"
          >
            Папка ↗
          </button>
          <button
            type="button"
            onClick={() => void loadPcFiles()}
            className="inline-flex items-center gap-1 rounded-full border border-line bg-panel px-2 py-0.5 text-[10.5px] text-muted hover:text-ink"
          >
            <RefreshGlyph />
            <span>Обновить</span>
          </button>
        </div>
      </div>

      {pcFiles.length === 0 ? (
        <p className="m-0 mt-2 rounded-xl border border-line bg-panel px-3 py-2 text-[11px] leading-relaxed text-muted">
          Здесь появятся фото, видео и любые файлы, отправленные с телефона через «Поделиться → Lumen» или скачанные кнопкой «На ПК».
        </p>
      ) : (
        <div className="mt-2 flex max-h-[220px] flex-col gap-1.5 overflow-y-auto pr-0.5">
          {pcFiles.map((file) => (
            <div
              key={file.path}
              className="flex items-center justify-between gap-2 rounded-xl border border-line bg-panel px-2.5 py-1.5"
            >
              <div className="flex min-w-0 items-center gap-2">
                <span className="shrink-0 rounded-md border border-line bg-surface px-1.5 py-0.5 text-[9.5px] font-[500] text-signal">
                  {pcFileKindBadge(file.kind)}
                </span>
                <div className="min-w-0">
                  <p className="m-0 truncate text-[11.5px] font-[500] text-ink" title={file.name}>
                    {file.name}
                  </p>
                  <p className="m-0 truncate font-mono text-[10px] text-muted tabular-nums">
                    {formatBytes(file.sizeBytes)}
                    {file.modifiedMs ? ` · ${formatTakenAt(file.modifiedMs)}` : ""}
                  </p>
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  onClick={() => void handleOpenPcFile(file.path, false)}
                  className="rounded-md border border-line bg-surface px-2 py-0.5 text-[10.5px] text-ink hover:bg-[var(--color-hover)]"
                >
                  Открыть
                </button>
                <button
                  type="button"
                  title="Показать в папке"
                  onClick={() => void handleOpenPcFile(file.path, true)}
                  className="rounded-md border border-line bg-surface px-1.5 py-0.5 text-[10.5px] text-muted hover:text-ink"
                >
                  В папке
                </button>
                <button
                  type="button"
                  title="Удалить файл с ПК"
                  aria-label={`Удалить ${file.name}`}
                  onClick={() => void handleDeletePcFile(file.path)}
                  className="inline-flex size-5 items-center justify-center rounded-md border-0 bg-transparent p-0 text-[13px] text-muted hover:bg-[var(--color-hover)] hover:text-warn-soft"
                >
                  ×
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  );

  // Режим без привязанного/доступного Companion — максимально компактный экран входа
  if (!compInfo?.paired || !live) {
    const discovered = compInfo?.discovered ?? [];
    return (
      <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-2.5">
              <div className="inline-flex size-9 shrink-0 items-center justify-center rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph text-muted">
                <PhoneGlyph />
              </div>
              <div className="min-w-0">
                <p className="m-0 truncate text-[14px] font-[540] text-ink">
                  {compInfo?.paired ? (compInfo.deviceName ?? "Телефон") : "Подключение телефона"}
                </p>
                <p className="m-0 mt-0.5 truncate text-[11.5px] text-muted">
                  {compInfo?.paired
                    ? "Lumen Companion не в сети · проверь Wi-Fi или USB"
                    : "Свяжи Lumen Companion для медиа, заряда и уведомлений"}
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={() => mainState.setFeatureSettings("phone")}
              className="shrink-0 rounded-[10px] border border-line bg-panel px-2.5 py-1.5 text-[11.5px] text-ink hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))]"
            >
              Настройки
            </button>
          </div>

          {!compInfo?.paired && discovered.length > 0 ? (
            <div className="mt-2.5 flex flex-col gap-1.5">
              {discovered.map((dev) => (
                <div
                  key={dev.host}
                  className="flex items-center justify-between gap-2 rounded-xl border border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_10%,var(--color-panel))] px-2.5 py-2"
                >
                  <div className="min-w-0">
                    <p className="m-0 truncate text-[12px] font-[520] text-ink">
                      {dev.deviceName}{" "}
                      <span className="font-normal text-muted">· Android {dev.androidVersion}</span>
                    </p>
                    <p className="m-0 font-mono text-[10.5px] text-muted">{dev.host}</p>
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <input
                      type="text"
                      value={pairCode}
                      onChange={(e) => setPairCode(e.target.value)}
                      placeholder="Код"
                      maxLength={7}
                      className="w-[74px] rounded-lg border border-line bg-surface px-2 py-1 text-center font-mono text-[11.5px] text-ink outline-none placeholder:text-faint"
                    />
                    <button
                      type="button"
                      disabled={busy || pairCode.replace(/\D/g, "").length !== 6}
                      onClick={() => void handleQuickPair(dev)}
                      className="rounded-lg border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1 text-[11.5px] font-[500] text-ink disabled:opacity-50"
                    >
                      {busyAction === "pair" ? "…" : "Связать"}
                    </button>
                  </div>
                </div>
              ))}
            </div>
          ) : null}

          <div className="mt-2.5 flex items-center justify-between gap-2 rounded-xl border border-line bg-panel px-2.5 py-2">
            <div className="min-w-0">
              <p className="m-0 truncate text-[12px] font-[500] text-ink">
                {adbReady ? adbReady.model : "Экран телефона"}
              </p>
              <p className="m-0 truncate text-[11px] text-muted">
                {adbReady
                  ? `ADB готов (${adbReady.transport === "wifi" ? "Wi-Fi" : "USB"})`
                  : "Подключение экрана и QR-код — в настройках ⚙"}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              {compInfo?.paired ? (
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void loadAll()}
                  className="rounded-lg border border-line bg-surface px-2.5 py-1.5 text-[11.5px] text-muted hover:text-ink"
                >
                  Повторить
                </button>
              ) : null}
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleToggleScreen()}
                className="rounded-lg border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1.5 text-[11.5px] font-[500] text-ink disabled:opacity-50"
              >
                {screenActive
                  ? "Закрыть экран"
                  : adbReady && adbStatus?.scrcpyFound
                    ? "Открыть экран"
                    : "Настроить"}
              </button>
            </div>
          </div>

          {error ? <p className="m-0 mt-2 text-[11.5px] text-warn-soft">{error}</p> : null}
        </section>

        {streamMeta ? (
          <PhoneEmbeddedScreen
            meta={streamMeta}
            initialScreenOff={streamScreenOff}
            registerPacketHandler={registerPacketHandler}
            onStop={() => void handleToggleScreen()}
            onPopOut={() => void handlePopOutWindow()}
            onError={(msg) => setError(msg)}
          />
        ) : null}

        {pcFiles.length > 0 ? renderPcFilesSection() : null}
      </div>
    );
  }

  // Основной рабочий экран при подключённом Companion
  const lowBattery = !live.charging && live.batteryPercent <= 15;
  const midBattery = !live.charging && live.batteryPercent <= 30;
  const batteryToneClass = lowBattery ? "text-warn" : midBattery ? "text-mid" : "text-ink";
  const ringerMode: RingerMode =
    live.ringer === "vibrate" || live.ringer === "silent" ? live.ringer : "sound";

  const filterCount = (filterId: MediaFilter) =>
    filterId === "all" ? media.length : media.filter((item) => item.kind === filterId).length;

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {/* 1. Карточка устройства, батареи и 4 быстрых действий */}
      <section className={cardSurface}>
        <div className="flex items-start justify-between gap-2.5">
          <div className="flex min-w-0 items-center gap-2.5">
            <div
              className={[
                "inline-flex size-9 shrink-0 items-center justify-center rounded-[10px] border bg-gradient-to-b from-soft-btn to-glyph shadow-[inset_0_1px_0_var(--color-sheen)]",
                lowBattery
                  ? "border-[color-mix(in_srgb,var(--color-warn)_35%,transparent)] text-warn-soft"
                  : "border-glyph-edge text-ink",
              ].join(" ")}
              aria-hidden="true"
            >
              <PhoneGlyph />
            </div>
            <div className="min-w-0">
              <p className="m-0 truncate text-[14.5px] leading-[1.2] font-[560] tracking-[-0.02em] text-ink">
                {live.deviceName}
              </p>
              <p className="m-0 mt-1 truncate text-[11.5px] text-muted">
                Android {live.androidVersion} · {compInfo.host === "127.0.0.1" ? "USB" : "Wi-Fi LAN"}{" "}
                · {live.latencyMs} мс
              </p>
            </div>
          </div>

          <span className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-line bg-panel px-2.5 py-1 text-[11px] font-[500] text-ink">
            <span className="size-2 shrink-0 rounded-full bg-[#3c9a62]" aria-hidden="true" />
            Подключён
          </span>
        </div>

        <div className="mt-3">
          <div className="flex flex-wrap items-baseline justify-between gap-2">
            <div className="flex flex-wrap items-baseline gap-2">
              <span
                className={`font-mono text-[24px] leading-none font-[460] tracking-[-0.04em] tabular-nums ${batteryToneClass}`}
              >
                {live.batteryPercent}
                <span className="ml-[0.35em] text-[12px] font-[450] tracking-normal text-faint">
                  %
                </span>
              </span>
              {live.charging ? (
                <span className="inline-flex items-center gap-1 rounded-full bg-[color-mix(in_srgb,#3c9a62_16%,transparent)] px-2 py-0.5 text-[10px] font-[500] text-[#52b87b]">
                  <BoltGlyph />
                  {live.fastCharging ? "Быстрая зарядка" : "Зарядка"}
                </span>
              ) : null}
              {live.powerSave ? (
                <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-mid)_16%,transparent)] px-2 py-0.5 text-[10px] font-[500] text-mid">
                  Энергосбережение
                </span>
              ) : null}
              {lowBattery ? (
                <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-warn)_14%,transparent)] px-2 py-0.5 text-[10px] font-[500] text-warn-soft">
                  Низкий заряд
                </span>
              ) : null}
            </div>
            <span className="font-mono text-[11px] text-faint tabular-nums">
              {live.batteryEstimate}
            </span>
          </div>

          <div className="meter mt-2">
            <i
              style={{
                width: `max(6px, ${live.batteryPercent}%)`,
                background: batteryFill(live.batteryPercent, live.charging, true),
              }}
            />
          </div>
        </div>

        <div className="mt-3 grid grid-cols-4 gap-1.5">
          <button
            type="button"
            aria-pressed={screenActive}
            disabled={busy}
            onClick={() => void handleToggleScreen()}
            className={
              screenActive
                ? "flex items-center justify-center gap-1 rounded-[10px] border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-1.5 py-1.5 text-[11.5px] font-[500] text-signal"
                : "flex items-center justify-center gap-1 rounded-[10px] border border-line bg-panel px-1.5 py-1.5 text-[11.5px] text-ink hover:bg-[var(--color-hover)]"
            }
          >
            <ScreenGlyph />
            <span className="truncate">
              {busyAction === "stream-start"
                ? "…"
                : adbStatus?.running
                  ? "Окно"
                  : streamMeta
                    ? "Скрыть"
                    : "Экран"}
            </span>
          </button>

          <button
            type="button"
            disabled={busy}
            onClick={() => void handleAction("ringer", nextRinger(ringerMode))}
            className="flex items-center justify-center gap-1 rounded-[10px] border border-line bg-panel px-1.5 py-1.5 text-[11.5px] text-ink hover:bg-[var(--color-hover)]"
          >
            <RingerGlyph mode={ringerMode} />
            <span className="truncate">{RINGER_LABELS[ringerMode]}</span>
          </button>

          <button
            type="button"
            aria-pressed={live.dnd}
            disabled={busy}
            onClick={() => void handleAction("dnd", live.dnd ? "false" : "true")}
            className={
              live.dnd
                ? "flex items-center justify-center gap-1 rounded-[10px] border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-1.5 py-1.5 text-[11.5px] font-[500] text-signal"
                : "flex items-center justify-center gap-1 rounded-[10px] border border-line bg-panel px-1.5 py-1.5 text-[11.5px] text-muted hover:text-ink"
            }
          >
            <MoonGlyph />
            <span className="truncate">Тишина</span>
          </button>

          <button
            type="button"
            aria-pressed={live.finding}
            disabled={busy}
            onClick={() => void handleAction(live.finding ? "find_stop" : "find_start")}
            className={
              live.finding
                ? "flex items-center justify-center gap-1 rounded-[10px] border border-[color-mix(in_srgb,var(--color-mid)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-mid)_16%,var(--color-panel))] px-1.5 py-1.5 text-[11.5px] font-[500] text-mid"
                : "flex items-center justify-center gap-1 rounded-[10px] border border-line bg-panel px-1.5 py-1.5 text-[11.5px] text-muted hover:text-ink"
            }
          >
            <RingSearchGlyph />
            <span className="truncate">{live.finding ? "Звонит" : "Найти"}</span>
          </button>
        </div>

        {live.finding ? (
          <div className="mt-2 flex items-center justify-between gap-2 rounded-[10px] border border-[color-mix(in_srgb,var(--color-mid)_35%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-mid)_12%,var(--color-panel))] px-2.5 py-1.5">
            <span className="text-[11.5px] text-ink">
              Телефон подаёт звуковой сигнал на макс. громкости
            </span>
            <button
              type="button"
              onClick={() => void handleAction("find_stop")}
              className="shrink-0 rounded-md border border-line bg-panel px-2 py-0.5 text-[11px] text-ink hover:bg-[var(--color-hover)]"
            >
              Остановить
            </button>
          </div>
        ) : null}

        {error ? <p className="m-0 mt-2 text-[11.5px] text-warn-soft">{error}</p> : null}
      </section>

      {/* 2. Встроенный экран телефона (появляется только при запуске) */}
      {streamMeta ? (
        <PhoneEmbeddedScreen
          meta={streamMeta}
          initialScreenOff={streamScreenOff}
          registerPacketHandler={registerPacketHandler}
          onStop={() => void handleToggleScreen()}
          onPopOut={() => void handlePopOutWindow()}
          onError={(msg) => setError(msg)}
        />
      ) : null}

      {/* 3. Галерея медиа и отправка файлов на телефон */}
      <section ref={mediaSectionRef} className={cardSurface}>
        <div className="flex items-center justify-between gap-2">
          <div className="flex min-w-0 items-center gap-2">
            <span className="text-[11px] text-faint">Медиа с телефона</span>
            <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-[7px] py-px font-mono text-[10px] text-signal tabular-nums">
              {media.length}
            </span>
            {syncNote ? (
              <span className="truncate text-[10.5px] text-muted">{syncNote}</span>
            ) : null}
          </div>

          <div className="flex shrink-0 items-center gap-1">
            <input
              ref={fileInputRef}
              type="file"
              multiple
              className="hidden"
              onChange={(e) => void handleUploadFiles(e.target.files)}
            />
            <button
              type="button"
              disabled={busy}
              onClick={() => fileInputRef.current?.click()}
              className="rounded-full border border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_12%,var(--color-panel))] px-2.5 py-0.5 text-[10.5px] text-signal hover:bg-[color-mix(in_srgb,var(--color-signal)_20%,var(--color-panel))]"
            >
              {busyAction === "upload" ? "Отправка…" : "На телефон ↑"}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void loadLiveAndMedia().then(() => setSyncNote("Обновлено"))}
              className="inline-flex items-center gap-1 rounded-full border border-line bg-panel px-2 py-0.5 text-[10.5px] text-muted hover:text-ink"
            >
              <RefreshGlyph />
              <span>Обновить</span>
            </button>
          </div>
        </div>

        <div className="mt-2 grid grid-cols-4 gap-1">
          {MEDIA_FILTERS.map((tab) => {
            const active = mediaFilter === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                aria-pressed={active}
                onClick={() => {
                  setMediaFilter(tab.id);
                  setMediaPage(1);
                }}
                className={
                  active
                    ? "flex items-center justify-center gap-1.5 rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-2 py-1 text-[11px] font-[500] text-signal"
                    : "flex items-center justify-center gap-1.5 rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-muted hover:text-ink"
                }
              >
                <span>{tab.label}</span>
                <span className="font-mono text-[10px] opacity-75 tabular-nums">
                  {filterCount(tab.id)}
                </span>
              </button>
            );
          })}
        </div>

        {filteredMedia.length === 0 ? (
          <p className="m-0 mt-2.5 rounded-xl border border-line bg-panel px-3 py-2.5 text-[11.5px] text-muted">
            В этом фильтре нет фото или видео.
          </p>
        ) : (
          <>
            <div className="mt-2.5 grid grid-cols-3 gap-1.5">
              {pageData.items.map((item) => {
                const saved = Boolean(savedPaths[item.id]);
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => {
                      setPreviewId(item.id);
                      setPreviewFeedback("");
                    }}
                    aria-label={`${mediaKindBadge(item.kind)}: ${item.filename}`}
                    className="group relative aspect-[4/3] overflow-hidden rounded-[10px] border border-line bg-panel p-0 text-left hover:border-[color-mix(in_srgb,var(--color-ink)_28%,var(--color-line))]"
                  >
                    <MediaThumb id={item.id} alt={item.filename} />
                    <div
                      className="pointer-events-none absolute inset-0 bg-gradient-to-t from-black/75 via-transparent to-black/20"
                      aria-hidden="true"
                    />
                    <div className="pointer-events-none absolute top-1.5 right-1.5 left-1.5 flex items-center justify-between gap-1">
                      {item.kind === "video" && item.durationSec != null ? (
                        <span className="inline-flex items-center gap-1 rounded-md bg-black/65 px-1.5 py-0.5 font-mono text-[10px] leading-none text-white tabular-nums">
                          <SmallPlayGlyph />
                          {formatDuration(item.durationSec)}
                        </span>
                      ) : item.kind === "screenshot" ? (
                        <span className="rounded-md bg-black/65 px-1.5 py-0.5 text-[9.5px] leading-none text-white/90">
                          Скрин
                        </span>
                      ) : (
                        <span />
                      )}
                      {downloadState?.id === item.id ? (
                        <span className="inline-flex items-center gap-1 rounded-md bg-black/75 px-1.5 py-0.5 font-mono text-[9.5px] leading-none font-[500] text-signal tabular-nums">
                          {downloadState.percent > 0 ? `${downloadState.percent}%` : "…"}
                        </span>
                      ) : saved ? (
                        <span className="rounded-md bg-[#3c9a62]/90 px-1.5 py-0.5 text-[9.5px] leading-none font-[500] text-white">
                          На ПК
                        </span>
                      ) : null}
                    </div>
                    <div className="pointer-events-none absolute right-1.5 bottom-1 left-1.5">
                      <span className="block truncate text-[10px] leading-tight font-[500] text-white/95">
                        {item.filename}
                      </span>
                    </div>
                  </button>
                );
              })}
            </div>
            {pageData.totalPages > 1 ? (
              <div className="mt-2.5">
                <div className="flex items-center justify-between gap-2 text-[10.5px] text-muted">
                  <span className="font-mono tabular-nums">
                    {pageData.start}–{pageData.end} из {filteredMedia.length}
                  </span>
                  <span className="font-mono text-faint tabular-nums">
                    Стр. {pageData.page} / {pageData.totalPages}
                  </span>
                </div>
                <nav
                  aria-label="Пагинация медиа"
                  className="mt-1.5 flex items-center justify-center gap-1"
                >
                  <button
                    type="button"
                    aria-label="Предыдущая страница"
                    disabled={pageData.page <= 1}
                    onClick={() => goToPage(pageData.page - 1)}
                    className="inline-flex h-7 w-7 items-center justify-center rounded-lg border border-line bg-panel text-[13px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                  >
                    ‹
                  </button>
                  {buildPaginationTokens(pageData.page, pageData.totalPages).map((token) =>
                    typeof token === "number" ? (
                      <button
                        key={token}
                        type="button"
                        aria-current={token === pageData.page ? "page" : undefined}
                        onClick={() => goToPage(token)}
                        className={
                          token === pageData.page
                            ? "inline-flex h-7 min-w-7 items-center justify-center rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-2 font-mono text-[11px] font-[500] text-signal tabular-nums"
                            : "inline-flex h-7 min-w-7 items-center justify-center rounded-lg border border-line bg-panel px-2 font-mono text-[11px] text-muted tabular-nums enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                        }
                      >
                        {token}
                      </button>
                    ) : (
                      <span
                        key={token}
                        aria-hidden="true"
                        className="inline-flex h-7 w-4 items-center justify-center font-mono text-[11px] text-faint select-none"
                      >
                        …
                      </span>
                    ),
                  )}
                  <button
                    type="button"
                    aria-label="Следующая страница"
                    disabled={pageData.page >= pageData.totalPages}
                    onClick={() => goToPage(pageData.page + 1)}
                    className="inline-flex h-7 w-7 items-center justify-center rounded-lg border border-line bg-panel text-[13px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                  >
                    ›
                  </button>
                </nav>
              </div>
            ) : null}
          </>
        )}
      </section>

      {/* 4. Данные на ПК (получено с телефона через Поделиться или сохранено) */}
      {renderPcFilesSection()}

      {/* 5. Сетка состояния телефона 2x2 */}
      <div className="grid grid-cols-2 gap-2">
        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] text-faint">Wi-Fi</span>
            <span className={live.wifiEnabled ? "text-signal" : "text-faint"}>
              <WifiGlyph bars={clampBars(live.wifiEnabled ? live.wifiBars : 0)} />
            </span>
          </div>
          <p className="m-0 mt-1.5 truncate text-[14px] leading-[1.2] font-[520] text-ink">
            {live.wifiEnabled ? live.wifiSsid : "Не подключён"}
          </p>
          <p className="m-0 mt-1 truncate font-mono text-[11px] text-muted tabular-nums">
            {live.wifiEnabled
              ? `${live.wifiBand} · ${live.wifiSpeedMbps ?? "—"} Мбит/с`
              : signalQuality(live.wifiBars, live.wifiEnabled)}
          </p>
        </section>

        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] text-faint">Сотовая сеть</span>
            <span className={live.cellularBars > 0 ? "text-signal" : "text-faint"}>
              <CellGlyph bars={clampBars(live.cellularBars)} />
            </span>
          </div>
          <p className="m-0 mt-1.5 truncate text-[14px] leading-[1.2] font-[520] text-ink">
            {live.cellularCarrier} · {live.cellularType}
          </p>
          <p className="m-0 mt-1 truncate font-mono text-[11px] text-muted">
            {signalQuality(live.cellularBars, live.cellularBars > 0)}
          </p>
        </section>

        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] text-faint">Bluetooth</span>
            <span className={live.bluetoothEnabled ? "text-signal" : "text-faint"}>
              <BluetoothGlyph />
            </span>
          </div>
          <p className="m-0 mt-1.5 truncate text-[14px] leading-[1.2] font-[520] text-ink">
            {!live.bluetoothEnabled ? "Выключен" : (live.bluetoothDevice ?? "Вкл · нет устр.")}
          </p>
          <p className="m-0 mt-1 truncate font-mono text-[11px] text-muted">
            {live.bluetoothEnabled ? "готов к работе" : "радиомодуль неактивен"}
          </p>
        </section>

        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] text-faint">Система</span>
            <span className="text-muted">
              <DeviceStateGlyph screenOn={live.screenOn} />
            </span>
          </div>
          <p className="m-0 mt-1.5 truncate text-[14px] leading-[1.2] font-[520] text-ink">
            {live.screenOn ? "Экран активен" : "Экран заблокирован"}
          </p>
          <p className="m-0 mt-1 truncate font-mono text-[11px] text-muted tabular-nums">
            АКБ {live.batteryTempC ?? "—"}°C
          </p>
        </section>
      </div>

      {/* Модальное окно просмотра, копирования и скачивания оригинала */}
      {previewItem ? (
        <div
          className="fixed inset-0 z-40 flex items-center justify-center p-[18px]"
          role="presentation"
        >
          <button
            type="button"
            className="absolute inset-0 cursor-default border-0 bg-void/70"
            aria-label="Закрыть предпросмотр"
            onClick={() => setPreviewId(null)}
          />
          <div
            className="relative z-[1] flex max-h-[min(84vh,660px)] w-full max-w-[440px] flex-col overflow-hidden rounded-2xl border-2 border-line bg-panel shadow-[0_18px_48px_rgba(0,0,0,0.45)]"
            role="dialog"
            aria-modal="true"
            aria-label={previewItem.filename}
          >
            <div className="flex items-center justify-between gap-2 border-b border-line px-3 py-2.5">
              <div className="flex min-w-0 items-center gap-2">
                <span className="inline-flex shrink-0 items-center rounded-full bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-2 py-0.5 text-[10.5px] font-[500] text-signal">
                  {mediaKindBadge(previewItem.kind)}
                </span>
                <span className="truncate font-mono text-[11.5px] text-ink">
                  {previewItem.filename}
                </span>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  title="Предыдущий"
                  aria-label="Предыдущий"
                  disabled={filteredMedia.length <= 1}
                  onClick={() => stepPreview(-1)}
                  className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                >
                  ‹
                </button>
                <button
                  type="button"
                  title="Следующий"
                  aria-label="Следующий"
                  disabled={filteredMedia.length <= 1}
                  onClick={() => stepPreview(1)}
                  className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                >
                  ›
                </button>
                <button
                  type="button"
                  title="Закрыть"
                  aria-label="Закрыть"
                  onClick={() => setPreviewId(null)}
                  className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                >
                  ×
                </button>
              </div>
            </div>

            <div className="flex flex-col gap-3 overflow-auto p-3">
              <div className="relative aspect-[4/3] w-full overflow-hidden rounded-xl border border-line bg-black">
                {previewItem.kind === "video" ? (
                  previewVideoUrl ? (
                    <video
                      key={previewItem.id}
                      src={previewVideoUrl}
                      poster={thumbsLarge[previewItem.id]}
                      controls
                      autoPlay
                      playsInline
                      className="size-full object-contain"
                    />
                  ) : (
                    <>
                      {thumbsLarge[previewItem.id] ? (
                        <img
                          src={thumbsLarge[previewItem.id]}
                          alt={previewItem.filename}
                          className="size-full object-contain"
                        />
                      ) : (
                        <MediaThumb id={previewItem.id} alt={previewItem.filename} />
                      )}
                      <div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-black/45 text-[11.5px] text-white/85">
                        {previewVideoErr ?? "Подключаю видео…"}
                      </div>
                    </>
                  )
                ) : thumbsLarge[previewItem.id] ? (
                  <img
                    src={thumbsLarge[previewItem.id]}
                    alt={previewItem.filename}
                    className="size-full object-contain"
                  />
                ) : (
                  <MediaThumb id={previewItem.id} alt={previewItem.filename} />
                )}
              </div>

              <p className="m-0 font-mono text-[11px] text-muted tabular-nums">
                {previewItem.width}×{previewItem.height} · {formatBytes(previewItem.sizeBytes)} ·{" "}
                {formatTakenAt(previewItem.takenAtMs)}
              </p>

              <div className={previewItem.kind === "video" ? "grid grid-cols-2 gap-1.5" : "grid grid-cols-3 gap-1.5"}>
                {previewItem.kind !== "video" ? (
                  <button
                    type="button"
                    disabled={downloadState !== null}
                    onClick={() => void handleCopyPhoto(previewItem)}
                    className="rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2 py-1.5 text-[12px] text-ink disabled:opacity-50"
                  >
                    Копировать
                  </button>
                ) : null}
                <button
                  type="button"
                  disabled={downloadState !== null}
                  onClick={() => void handleDownload(previewItem, false)}
                  className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2 py-1.5 text-[12px] text-ink disabled:opacity-60"
                >
                  {downloadState?.id === previewItem.id && !downloadState.openAfter ? (
                    <>
                      <span
                        className="size-3 shrink-0 animate-spin rounded-full border-2 border-signal/35 border-t-signal"
                        aria-hidden="true"
                      />
                      <span className="font-mono text-[11px] tabular-nums">
                        {downloadState.percent > 0 ? `${downloadState.percent}%` : "Скачивание…"}
                      </span>
                    </>
                  ) : (
                    <span>{savedPaths[previewItem.id] ? "Скачано" : "На ПК"}</span>
                  )}
                </button>
                <button
                  type="button"
                  disabled={downloadState !== null}
                  onClick={() => void handleDownload(previewItem, true)}
                  className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-line bg-surface px-2 py-1.5 text-[12px] text-muted hover:text-ink disabled:opacity-60"
                >
                  {downloadState?.id === previewItem.id && downloadState.openAfter ? (
                    <>
                      <span
                        className="size-3 shrink-0 animate-spin rounded-full border-2 border-signal/35 border-t-signal"
                        aria-hidden="true"
                      />
                      <span className="font-mono text-[11px] tabular-nums">
                        {downloadState.percent > 0 ? `${downloadState.percent}%` : "Скачивание…"}
                      </span>
                    </>
                  ) : (
                    <span>Открыть на ПК</span>
                  )}
                </button>
              </div>

              {downloadState?.id === previewItem.id ? (
                <div className="flex flex-col gap-1.5 rounded-xl border border-line bg-surface px-2.5 py-2">
                  <div className="flex items-center justify-between gap-2 text-[11px]">
                    <span className="text-ink">Скачивание файла…</span>
                    <span className="font-mono text-muted tabular-nums">
                      {formatBytes(downloadState.downloadedBytes)} /{" "}
                      {formatBytes(downloadState.totalBytes || previewItem.sizeBytes)} ·{" "}
                      {downloadState.percent}%
                    </span>
                  </div>
                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-panel">
                    <div
                      className={`h-full rounded-full bg-signal transition-[width] duration-100${
                        downloadState.percent === 0 ? " animate-pulse" : ""
                      }`}
                      style={{ width: `${Math.max(6, downloadState.percent)}%` }}
                    />
                  </div>
                </div>
              ) : null}

              {previewFeedback ? (
                <p className="m-0 break-all text-center text-[11px] text-signal">
                  {previewFeedback}
                </p>
              ) : null}
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}

function PhoneGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round">
      <rect x="6" y="2" width="12" height="20" rx="2.5" />
      <path d="M10.5 18h3" />
    </svg>
  );
}

function ScreenGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="7" y="2" width="10" height="20" rx="2" />
      <path d="M10 18h4" />
    </svg>
  );
}

function BoltGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M13 2 4 14h7l-1 8 9-12h-7l1-8z" />
    </svg>
  );
}

function RingerGlyph({ mode }: { mode: RingerMode }) {
  if (mode === "silent") {
    return (
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d="M10.3 5A6 6 0 0 1 18 10.7v3.8l1.6 2a.5.5 0 0 1-.4.8H8" />
        <path d="M6 10.7V14l-1.6 2.5a.5.5 0 0 0 .4.8h5" />
        <path d="M10 20a2 2 0 0 0 4 0" />
        <path d="m3 3 18 18" />
      </svg>
    );
  }
  if (mode === "vibrate") {
    return (
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <rect x="8" y="4" width="8" height="16" rx="1.5" />
        <path d="M4 8v8" />
        <path d="M20 8v8" />
      </svg>
    );
  }
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9" />
      <path d="M10.3 21a1.94 1.94 0 0 0 3.4 0" />
    </svg>
  );
}

function MoonGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z" />
    </svg>
  );
}

function RingSearchGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M6.5 8.5a7.5 7.5 0 0 1 11 0" />
      <path d="M9 11a4 4 0 0 1 6 0" />
      <circle cx="12" cy="14" r="1.5" fill="currentColor" />
      <path d="M12 18v2" />
    </svg>
  );
}

function RefreshGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M21 12a9 9 0 0 1-15.4 6.4" />
      <path d="M3 12a9 9 0 0 1 15.4-6.4" />
      <path d="M18 2.5V8h-5.5" />
      <path d="M6 21.5V16h5.5" />
    </svg>
  );
}

function SmallPlayGlyph() {
  return (
    <svg width="9" height="9" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M7 5.2v13.6a.8.8 0 0 0 1.22.68l10.6-6.8a.8.8 0 0 0 0-1.36L8.22 4.52A.8.8 0 0 0 7 5.2Z" />
    </svg>
  );
}

function WifiGlyph({ bars }: { bars: 0 | 1 | 2 | 3 | 4 }) {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M3 8.5a15 15 0 0 1 18 0" opacity={bars >= 4 ? 1 : 0.25} />
      <path d="M6.5 12a10 10 0 0 1 11 0" opacity={bars >= 3 ? 1 : 0.25} />
      <path d="M10 15.5a5 5 0 0 1 4 0" opacity={bars >= 2 ? 1 : 0.25} />
      <circle cx="12" cy="19" r="1" fill="currentColor" opacity={bars >= 1 ? 1 : 0.25} />
    </svg>
  );
}

function CellGlyph({ bars }: { bars: 0 | 1 | 2 | 3 | 4 }) {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <rect x="4" y="15" width="3" height="5" rx="0.8" opacity={bars >= 1 ? 1 : 0.25} />
      <rect x="9" y="12" width="3" height="8" rx="0.8" opacity={bars >= 2 ? 1 : 0.25} />
      <rect x="14" y="8" width="3" height="12" rx="0.8" opacity={bars >= 3 ? 1 : 0.25} />
      <rect x="19" y="4" width="3" height="16" rx="0.8" opacity={bars >= 4 ? 1 : 0.25} />
    </svg>
  );
}

function BluetoothGlyph() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m7 7 10 10-5 5V2l5 5L7 17" />
    </svg>
  );
}

function DeviceStateGlyph({ screenOn }: { screenOn: boolean }) {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="6" y="2" width="12" height="20" rx="2.5" />
      {screenOn ? <path d="M10 9h4M10 13h2" /> : <path d="M10 11h4v3h-4z" />}
    </svg>
  );
}
