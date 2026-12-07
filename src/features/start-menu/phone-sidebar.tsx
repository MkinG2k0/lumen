import { type CSSProperties, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { PhoneEmbeddedScreen } from "@features/phone/embedded-screen";
import { enqueueThumbLoad, loadMirrorPrefs } from "@features/phone/phone-prefs";
import { api, desktop } from "@shared/api";
import type {
  CompanionInfo,
  CompanionLiveStatus,
  CompanionMediaItem,
  DiscoveredCompanion,
  DockPrefs,
  PhoneDevice,
  PhoneStatus,
  PhoneStreamMeta,
  StartMenuPrefs,
} from "@shared/model/types";
import { deriveStartMenuThemeVars } from "./themes";

type MediaFilter = "all" | "photo" | "video" | "screenshot";
type RingerMode = "sound" | "vibrate" | "silent";

const MEDIA_FILTERS: ReadonlyArray<{ id: MediaFilter; label: string }> = [
  { id: "all", label: "Все" },
  { id: "photo", label: "Фото" },
  { id: "video", label: "Видео" },
  { id: "screenshot", label: "Скрины" },
];

const RINGER_LABELS: Record<RingerMode, string> = {
  sound: "Звук",
  vibrate: "Вибро",
  silent: "Тихо",
};

function nextRinger(current: string): RingerMode {
  if (current === "sound") return "vibrate";
  if (current === "vibrate") return "silent";
  return "sound";
}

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

function SidebarThumb({ id, alt }: { id: string; alt: string }) {
  const [src, setSrc] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void enqueueThumbLoad(() => api.phoneCompanionThumb(id, 240))
      .then((url) => {
        if (active) setSrc(url);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [id]);

  if (!src) {
    return <div className="sm-phone-thumb-skel" aria-hidden="true" />;
  }
  return <img src={src} alt={alt} className="sm-phone-thumb-img" loading="lazy" />;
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
  const [compInfo, setCompInfo] = useState<CompanionInfo | null>(null);
  const [live, setLive] = useState<CompanionLiveStatus | null>(null);
  const [adbStatus, setAdbStatus] = useState<PhoneStatus | null>(null);
  const [media, setMedia] = useState<CompanionMediaItem[]>([]);
  const [filter, setFilter] = useState<MediaFilter>("all");
  const [selectedItem, setSelectedItem] = useState<CompanionMediaItem | null>(null);
  const [feedback, setFeedback] = useState("");
  const [pairCode, setPairCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [downloading, setDownloading] = useState<{
    id: string;
    openAfter: boolean;
    percent: number;
  } | null>(null);

  const [streamMeta, setStreamMeta] = useState<PhoneStreamMeta | null>(null);
  const [streamScreenOff, setStreamScreenOff] = useState(false);
  const openRef = useRef(open);
  openRef.current = open;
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

  const pullData = useCallback(async () => {
    if (!desktop()) return;
    try {
      const [cInfo, pStat] = await Promise.all([api.phoneCompanionInfo(), api.phoneStatus()]);
      setCompInfo(cInfo);
      setAdbStatus(pStat);
      if (cInfo.paired) {
        const [st, items] = await Promise.all([
          api.phoneCompanionStatus(),
          api.phoneCompanionMedia(12),
        ]);
        setLive(st);
        setMedia(items);
      } else {
        setLive(null);
        setMedia([]);
      }
    } catch {
      setLive(null);
    }
  }, []);

  useEffect(() => {
    if (!open) {
      if (desktop() && streamMeta) {
        void api.phoneStreamStop();
      }
      setStreamMeta(null);
      pendingPacketsRef.current = [];
      return;
    }
    void pullData();
  }, [open, pullData, streamMeta]);

  useEffect(() => {
    if (!desktop()) return;
    let active = true;
    let unStatus: (() => void) | null = null;
    let unDisc: (() => void) | null = null;
    let unEnded: (() => void) | null = null;
    let unMediaChanged: (() => void) | null = null;
    let unDl: (() => void) | null = null;

    void listen<PhoneStatus>("phone:status", (e) => {
      if (active) setAdbStatus(e.payload);
    }).then((fn) => {
      if (active) unStatus = fn;
      else fn();
    });

    void listen<DiscoveredCompanion[]>("phone:companion-discovered", (e) => {
      if (active) {
        setCompInfo((prev) => (prev ? { ...prev, discovered: e.payload } : prev));
      }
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

    void listen("phone:media-changed", () => {
      if (!active || !openRef.current) return;
      void api
        .phoneCompanionMedia(12)
        .then((items) => {
          if (active) setMedia(items);
        })
        .catch(() => {});
    }).then((fn) => {
      if (active) unMediaChanged = fn;
      else fn();
    });

    void listen<{ id: string; percent: number; done: boolean }>(
      "phone:download-progress",
      (e) => {
        if (!active) return;
        const p = e.payload;
        if (p.done) {
          setDownloading((prev) => (prev && prev.id === p.id ? null : prev));
          return;
        }
        setDownloading((prev) => ({
          id: p.id,
          openAfter: prev?.id === p.id ? prev.openAfter : false,
          percent: p.percent,
        }));
      },
    ).then((fn) => {
      if (active) unDl = fn;
      else fn();
    });

    return () => {
      active = false;
      unStatus?.();
      unDisc?.();
      unEnded?.();
      unMediaChanged?.();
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
        setAdbStatus(next);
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
      setAdbStatus(next);
      onCloseMenu();
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Ошибка запуска окна");
    } finally {
      setBusy(false);
    }
  };

  const handleAction = async (action: string, value?: string) => {
    setBusy(true);
    try {
      const next = await api.phoneCompanionAction(action, value);
      setLive(next);
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Ошибка команды");
    } finally {
      setBusy(false);
    }
  };

  const handleQuickPair = async (dev: DiscoveredCompanion) => {
    setBusy(true);
    try {
      await api.phoneCompanionPair(dev.host, pairCode, dev.port);
      setPairCode("");
      await pullData();
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Неверный код");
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
    setDownloading({ id: item.id, openAfter, percent: 0 });
    setFeedback("");
    try {
      await api.phoneCompanionDownload(item.id, item.filename, openAfter);
      setFeedback(openAfter ? "Открыто на ПК" : "Сохранено в Загрузки/Lumen");
      if (openAfter) {
        onCloseMenu();
      }
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Ошибка скачивания");
    } finally {
      setDownloading((prev) => (prev?.id === item.id ? null : prev));
    }
  };

  const filteredMedia = (
    filter === "all" ? media : media.filter((m) => m.kind === filter)
  ).slice(0, 9);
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

  return (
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
                  onClick={() => void pullData()}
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
              <small>
                Android {live.androidVersion} · {live.latencyMs} мс
              </small>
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

          {/* 4 быстрые кнопки */}
          <div className="sm-phone-actions">
            <button
              type="button"
              disabled={busy}
              aria-pressed={screenActive}
              onClick={() => void handleToggleScreen()}
              className="sm-phone-act"
            >
              {adbStatus?.running ? "Окно" : "Экран"}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void handleAction(
                  "ringer",
                  nextRinger(
                    live.ringer === "vibrate" || live.ringer === "silent" ? live.ringer : "sound",
                  ),
                )
              }
              className="sm-phone-act"
            >
              {RINGER_LABELS[
                live.ringer === "vibrate" || live.ringer === "silent" ? live.ringer : "sound"
              ]}
            </button>
            <button
              type="button"
              disabled={busy}
              aria-pressed={live.dnd}
              onClick={() => void handleAction("dnd", live.dnd ? "false" : "true")}
              className="sm-phone-act"
            >
              Тишина
            </button>
            <button
              type="button"
              disabled={busy}
              aria-pressed={live.finding}
              onClick={() => void handleAction(live.finding ? "find_stop" : "find_start")}
              className="sm-phone-act"
            >
              {live.finding ? "Стоп" : "Найти"}
            </button>
          </div>

          {/* Последние медиа 3x3 */}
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
                    setSelectedItem(null);
                  }}
                  className="sm-phone-filter"
                >
                  {f.label}
                </button>
              ))}
            </div>
          </div>

          {filteredMedia.length === 0 ? (
            <div className="sm-phone-empty">Нет медиа в этом фильтре</div>
          ) : (
            <div className="sm-phone-grid">
              {filteredMedia.map((item) => {
                const selected = selectedItem?.id === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    aria-pressed={selected}
                    onClick={() => setSelectedItem(selected ? null : item)}
                    className="sm-phone-thumb"
                    title={item.filename}
                  >
                    <SidebarThumb id={item.id} alt={item.filename} />
                    {item.kind === "video" && item.durationSec != null ? (
                      <span className="sm-phone-thumb-badge">{formatDuration(item.durationSec)}</span>
                    ) : null}
                  </button>
                );
              })}
            </div>
          )}

          {selectedItem ? (
            <>
              <div className="sm-phone-selected-bar">
                {selectedItem.kind !== "video" ? (
                  <button
                    type="button"
                    disabled={downloading !== null}
                    onClick={() => void handleCopyPhoto(selectedItem)}
                    className="sm-phone-btn"
                  >
                    Копировать
                  </button>
                ) : null}
                <button
                  type="button"
                  disabled={downloading !== null}
                  onClick={() => void handleDownload(selectedItem, false)}
                  className="sm-phone-btn"
                >
                  {downloading?.id === selectedItem.id && !downloading.openAfter
                    ? `${downloading.percent}%`
                    : "На ПК"}
                </button>
                <button
                  type="button"
                  disabled={downloading !== null}
                  onClick={() => void handleDownload(selectedItem, true)}
                  className="sm-phone-btn"
                >
                  {downloading?.id === selectedItem.id && downloading.openAfter
                    ? `${downloading.percent}%`
                    : "Открыть"}
                </button>
              </div>
              {downloading?.id === selectedItem.id ? (
                <div className="sm-phone-meter" aria-label={`Загрузка ${downloading.percent}%`}>
                  <i
                    style={{
                      width: `${Math.max(8, downloading.percent)}%`,
                      background: "var(--sm-accent)",
                    }}
                  />
                </div>
              ) : null}
            </>
          ) : null}

          {feedback ? <p className="sm-phone-feedback">{feedback}</p> : null}

          {/* Нижние статусы 2x2 */}
          <div className="sm-phone-stats">
            <div className="sm-phone-stat">
              <small>Wi-Fi</small>
              <span>{live.wifiEnabled ? live.wifiSsid : "Выкл"}</span>
            </div>
            <div className="sm-phone-stat">
              <small>Сеть</small>
              <span>
                {live.cellularCarrier} · {live.cellularType}
              </span>
            </div>
            <div className="sm-phone-stat">
              <small>Bluetooth</small>
              <span>{live.bluetoothEnabled ? (live.bluetoothDevice ?? "Вкл") : "Выкл"}</span>
            </div>
            <div className="sm-phone-stat">
              <small>АКБ / Экран</small>
              <span>
                {live.batteryTempC ?? "—"}°C · {live.screenOn ? "Вкл" : "Блок"}
              </span>
            </div>
          </div>
        </div>
      )}
    </aside>
  );
}
