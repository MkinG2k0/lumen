import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { useMainState } from "@entities/app";
import { clampStartMenu } from "@features/start-menu/model";
import { api, desktop } from "@shared/api";
import type { CompanionInfo, DiscoveredCompanion, PhoneStatus } from "@shared/model/types";
import { ExpandIcon } from "@shared/ui";
import {
  loadMirrorPrefs,
  notifyPhoneChanged,
  saveMirrorPrefs,
  type PhoneMaxSize,
  type PhoneMirrorPrefs,
} from "./phone-prefs";
import { encodeQrVersion4M, qrToSvgPath } from "./qr-code";

const MAX_SIZES: ReadonlyArray<{ value: PhoneMaxSize; label: string }> = [
  { value: 720, label: "720p" },
  { value: 1080, label: "1080p" },
  { value: 1440, label: "1440p" },
];

function deviceStateLabel(state: string): string {
  if (state === "device") return "готов";
  if (state === "unauthorized") return "подтверди на телефоне";
  if (state === "offline") return "офлайн";
  return state;
}

function QrCodeSvg({ payload }: { payload: string }) {
  const rendered = useMemo(() => {
    try {
      const qr = encodeQrVersion4M(payload);
      const quiet = 4;
      const total = qr.size + quiet * 2;
      return { total, path: qrToSvgPath(qr.modules, quiet) };
    } catch {
      return null;
    }
  }, [payload]);

  if (!rendered) return null;

  return (
    <svg
      width="136"
      height="136"
      viewBox={`0 0 ${rendered.total} ${rendered.total}`}
      shapeRendering="crispEdges"
      role="img"
      aria-label="QR-код для беспроводного подключения Android"
      className="size-[136px] shrink-0 rounded-xl border border-line bg-white"
    >
      <rect width={rendered.total} height={rendered.total} fill="#ffffff" />
      <path d={rendered.path} fill="#000000" />
    </svg>
  );
}

export function PhoneSettingsFields() {
  const mainState = useMainState();
  const [compInfo, setCompInfo] = useState<CompanionInfo | null>(null);
  const [adbStatus, setAdbStatus] = useState<PhoneStatus | null>(null);
  const [prefs, setPrefs] = useState<PhoneMirrorPrefs>(() => loadMirrorPrefs());

  const [pairHost, setPairHost] = useState("");
  const [pairCode, setPairCode] = useState("");
  const [compManualOpen, setCompManualOpen] = useState(false);

  const [adbManualOpen, setAdbManualOpen] = useState(false);
  const [wifiAddr, setWifiAddr] = useState("");
  const [adbPairAddr, setAdbPairAddr] = useState("");
  const [adbPairCode, setAdbPairCode] = useState("");

  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);

  const refreshAll = useCallback(async () => {
    setBusyAction("refresh");
    try {
      const [cInfo, pStat] = await Promise.all([api.phoneCompanionInfo(), api.phoneStatus()]);
      setCompInfo(cInfo);
      setAdbStatus(pStat);
      setPairHost((prev) => prev || cInfo.discovered[0]?.host || "");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось обновить статус");
    } finally {
      setBusyAction(null);
    }
  }, []);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  useEffect(() => {
    if (!desktop()) return;
    let active = true;
    let unlistenStatus: (() => void) | null = null;
    let unlistenDisc: (() => void) | null = null;

    void listen<PhoneStatus>("phone:status", (event) => {
      if (active) setAdbStatus(event.payload);
    }).then((fn) => {
      if (active) unlistenStatus = fn;
      else fn();
    });

    void listen<DiscoveredCompanion[]>("phone:companion-discovered", (event) => {
      if (!active) return;
      setCompInfo((prev) => (prev ? { ...prev, discovered: event.payload } : prev));
      setPairHost((prev) => prev || event.payload[0]?.host || "");
    }).then((fn) => {
      if (active) unlistenDisc = fn;
      else fn();
    });

    return () => {
      active = false;
      unlistenStatus?.();
      unlistenDisc?.();
    };
  }, []);

  // Автоматически прячем QR через 2 секунды после успешного сопряжения
  useEffect(() => {
    if (adbStatus?.qr?.state !== "paired") return;
    const id = window.setTimeout(() => {
      if (desktop()) {
        void api.phoneQrCancel();
      }
    }, 2000);
    return () => window.clearTimeout(id);
  }, [adbStatus?.qr?.state]);

  const updatePrefs = (patch: Partial<PhoneMirrorPrefs>) => {
    setPrefs((prev) => saveMirrorPrefs({ ...prev, ...patch }));
  };

  const handleCompanionPair = async (hostOverride?: string, portOverride?: number) => {
    setBusyAction("comp-pair");
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneCompanionPair(
        (hostOverride ?? pairHost).trim(),
        pairCode,
        portOverride,
      );
      setCompInfo(next);
      setPairCode("");
      setNote("Lumen Companion привязан");
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Ошибка привязки Companion");
    } finally {
      setBusyAction(null);
    }
  };

  const handleCompanionUnpair = async () => {
    setBusyAction("comp-unpair");
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneCompanionUnpair();
      setCompInfo(next);
      setNote("Телефон отвязан");
      notifyPhoneChanged();
    } finally {
      setBusyAction(null);
    }
  };

  const handleInstallApk = async () => {
    setBusyAction("apk");
    setError(null);
    setNote(null);
    try {
      const msg = await api.phoneCompanionInstallApk();
      setNote(msg);
      await refreshAll();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Ошибка установки APK");
    } finally {
      setBusyAction(null);
    }
  };

  const handleUsbTunnel = async () => {
    setBusyAction("tunnel");
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneCompanionUsbTunnel();
      setCompInfo(next);
      setPairHost("127.0.0.1");
      setNote("USB-туннель (127.0.0.1:18765) активен");
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Ошибка USB-туннеля");
    } finally {
      setBusyAction(null);
    }
  };

  const handlePickDownloadDir = async () => {
    setBusyAction("dl-dir");
    setError(null);
    setNote(null);
    try {
      const picked = await api.phoneCompanionPickDownloadDir();
      if (!picked) return;
      const next = await api.phoneCompanionSetDownloadDir(picked);
      setCompInfo(next);
      setNote(`Папка сохранений: ${next.downloadDir}`);
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось выбрать папку");
    } finally {
      setBusyAction(null);
    }
  };

  const handleResetDownloadDir = async () => {
    setBusyAction("dl-dir");
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneCompanionSetDownloadDir(null);
      setCompInfo(next);
      setNote("Возвращена папка загрузок по умолчанию (Downloads\\Lumen)");
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось сбросить папку");
    } finally {
      setBusyAction(null);
    }
  };

  const handleInstallScrcpy = async () => {
    setBusyAction("install-scrcpy");
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneInstallScrcpy();
      setAdbStatus(next);
      setNote("scrcpy установлен");
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось скачать scrcpy");
    } finally {
      setBusyAction(null);
    }
  };

  const handleQrStart = async () => {
    setBusyAction("qr-start");
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneQrStart();
      setAdbStatus(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось создать QR-код");
    } finally {
      setBusyAction(null);
    }
  };

  const handleQrCancel = async () => {
    setBusyAction("qr-cancel");
    try {
      const next = await api.phoneQrCancel();
      setAdbStatus(next);
    } finally {
      setBusyAction(null);
    }
  };

  const handleSwitchTcpip = async (serial: string) => {
    setBusyAction(`tcpip:${serial}`);
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneSwitchTcpip(serial);
      setAdbStatus(next);
      setNote("ADB переключён на Wi-Fi — можно отключать кабель");
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось переключить на Wi-Fi");
    } finally {
      setBusyAction(null);
    }
  };

  const handleWifiConnect = async () => {
    setBusyAction("adb-connect");
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneWifiConnect(wifiAddr);
      setAdbStatus(next);
      setNote("ADB подключён по Wi-Fi");
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось подключиться по Wi-Fi");
    } finally {
      setBusyAction(null);
    }
  };

  const handleWifiPair = async () => {
    setBusyAction("adb-pair");
    setError(null);
    setNote(null);
    try {
      const msg = await api.phoneWifiPair(adbPairAddr, adbPairCode);
      setNote(msg);
      setAdbPairCode("");
      await refreshAll();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Ошибка сопряжения ADB");
    } finally {
      setBusyAction(null);
    }
  };

  const customStartEnabled = mainState.features.taskbar && !mainState.winMenu;
  const showInStartMenu = Boolean(mainState.startMenu.showPhone);

  const toggleShowInStartMenu = () => {
    if (!customStartEnabled) return;
    const next = clampStartMenu({
      ...mainState.startMenu,
      showPhone: !showInStartMenu,
    });
    mainState.setStartMenu(next);
    if (desktop()) {
      void api.setStartMenu(next).catch((err: unknown) => {
        setError(err instanceof Error ? err.message : "Не удалось сохранить настройку меню «Пуск»");
      });
    }
  };

  const busy = busyAction !== null;
  const installingScrcpy = Boolean(adbStatus?.installing) || busyAction === "install-scrcpy";
  const qr = adbStatus?.qr ?? null;
  const qrToneClass =
    qr?.state === "paired"
      ? "text-[#52b87b]"
      : qr?.state === "error"
        ? "text-warn-soft"
        : "text-signal";

  return (
    <div className="flex flex-col gap-3">
      {error ? <p className="m-0 text-[11.5px] text-warn-soft">{error}</p> : null}
      {note ? <p className="m-0 text-[11.5px] text-signal">{note}</p> : null}

      {/* Показывать в меню Пуск */}
      <button
        type="button"
        disabled={!customStartEnabled}
        aria-pressed={customStartEnabled && showInStartMenu}
        onClick={toggleShowInStartMenu}
        className={
          customStartEnabled
            ? "flex w-full items-center justify-between gap-3 rounded-xl border border-line bg-surface px-3 py-2.5 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:bg-[var(--color-hover)]"
            : "flex w-full cursor-not-allowed items-center justify-between gap-3 rounded-xl border border-line bg-surface px-3 py-2.5 text-left opacity-50"
        }
      >
        <span className="min-w-0">
          <span className="block text-[12.5px] font-[520] text-ink">
            Показывать в меню «Пуск»
          </span>
          <span className="mt-0.5 block text-[11px] leading-snug text-muted">
            {customStartEnabled
              ? "Справа от кастомного меню «Пуск» будет карточка телефона с быстрыми действиями и медиа."
              : "Недоступно — сначала включи кастомное меню «Пуск» в разделе «Тулбар»."}
          </span>
        </span>
        <span
          className={`inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[10px] tracking-[0.01em] ${
            customStartEnabled && showInStartMenu
              ? "bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-signal"
              : "bg-[var(--color-hover)] text-muted"
          }`}
        >
          {customStartEnabled && showInStartMenu ? "вкл" : "выкл"}
        </span>
      </button>

      {/* 1. Lumen Companion (медиа, батарея, команды) */}
      <div className="flex flex-col gap-2 rounded-xl border border-line bg-surface p-2.5">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[12.5px] font-[520] text-ink">
            Lumen Companion (медиа и статус)
          </span>
          <button
            type="button"
            disabled={busy}
            onClick={() => void refreshAll()}
            className="rounded-full border border-line bg-panel px-2 py-0.5 text-[10.5px] text-muted hover:text-ink"
          >
            {busyAction === "refresh" ? "…" : "Обновить"}
          </button>
        </div>

        {compInfo?.paired ? (
          <div className="flex items-center justify-between gap-2 rounded-lg border border-line bg-panel px-2.5 py-2">
            <div className="min-w-0">
              <p className="m-0 truncate text-[12px] font-[500] text-ink">
                {compInfo.deviceName ?? "Телефон"}
              </p>
              <p className="m-0 font-mono text-[10.5px] text-muted">
                {compInfo.host}:{compInfo.port}
              </p>
            </div>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleCompanionUnpair()}
              className="shrink-0 rounded-lg border border-line bg-surface px-2.5 py-1 text-[11px] text-warn-soft"
            >
              Отвязать
            </button>
          </div>
        ) : (
          <>
            {compInfo?.discovered && compInfo.discovered.length > 0 ? (
              <div className="flex flex-col gap-1.5">
                {compInfo.discovered.map((dev) => (
                  <div
                    key={dev.host}
                    className="flex items-center justify-between gap-2 rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))] bg-panel px-2.5 py-1.5"
                  >
                    <div className="min-w-0">
                      <p className="m-0 truncate text-[12px] text-ink">{dev.deviceName}</p>
                      <p className="m-0 font-mono text-[10px] text-muted">
                        {dev.host}:{dev.port}
                      </p>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      <input
                        type="text"
                        value={pairCode}
                        onChange={(e) => setPairCode(e.target.value)}
                        placeholder="Код"
                        maxLength={7}
                        className="w-[68px] rounded-md border border-line bg-surface px-2 py-1 text-center font-mono text-[11px] text-ink outline-none"
                      />
                      <button
                        type="button"
                        disabled={busy || pairCode.replace(/\D/g, "").length !== 6}
                        onClick={() => void handleCompanionPair(dev.host, dev.port)}
                        className="rounded-md border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2 py-1 text-[11px] text-ink disabled:opacity-50"
                      >
                        Связать
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <p className="m-0 text-[11px] text-faint">
                Телефон с запущенным Lumen Companion появится здесь автоматически по Wi-Fi.
              </p>
            )}

            <button
              type="button"
              aria-expanded={compManualOpen}
              onClick={() => setCompManualOpen((v) => !v)}
              className="flex w-full items-center justify-between border-0 bg-transparent p-0 text-left text-[11px] text-muted hover:text-ink"
            >
              <span>Подключить по IP вручную</span>
              <ExpandIcon open={compManualOpen} />
            </button>
            {compManualOpen ? (
              <div className="flex items-center gap-1.5">
                <input
                  type="text"
                  value={pairHost}
                  onChange={(e) => setPairHost(e.target.value)}
                  placeholder="192.168.1.50"
                  className="min-w-0 flex-1 rounded-lg border border-line bg-panel px-2 py-1 font-mono text-[11px] text-ink outline-none"
                />
                <input
                  type="text"
                  value={pairCode}
                  onChange={(e) => setPairCode(e.target.value)}
                  placeholder="Код"
                  maxLength={7}
                  className="w-[68px] shrink-0 rounded-lg border border-line bg-panel px-2 py-1 text-center font-mono text-[11px] text-ink outline-none"
                />
                <button
                  type="button"
                  disabled={busy || !pairHost.trim() || pairCode.replace(/\D/g, "").length !== 6}
                  onClick={() => void handleCompanionPair()}
                  className="shrink-0 rounded-lg border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1 text-[11px] text-ink disabled:opacity-50"
                >
                  Связать
                </button>
              </div>
            ) : null}
          </>
        )}

        <div className="flex flex-wrap gap-1.5 pt-0.5">
          {compInfo?.apkPath ? (
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleInstallApk()}
              className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-ink hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] disabled:opacity-50"
            >
              {busyAction === "apk" ? "Устанавливаю…" : "Установить / обновить APK"}
            </button>
          ) : null}
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleUsbTunnel()}
            className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-muted hover:text-ink disabled:opacity-50"
          >
            {busyAction === "tunnel" ? "Проброс…" : "USB-туннель (127.0.0.1)"}
          </button>
        </div>

        <div className="border-t border-line pt-2">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11.5px] font-[500] text-ink">Папка загрузок на ПК</span>
            <span className="text-[10px] text-muted">
              {compInfo?.customDownloadDir ? "своя папка" : "по умолчанию"}
            </span>
          </div>
          <p className="m-0 mt-1 truncate font-mono text-[10.5px] text-muted" title={compInfo?.downloadDir}>
            {compInfo?.downloadDir ?? "Downloads\\Lumen"}
          </p>
          <div className="mt-1.5 flex flex-wrap gap-1.5">
            <button
              type="button"
              disabled={busy}
              onClick={() => void handlePickDownloadDir()}
              className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-ink hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] disabled:opacity-50"
            >
              Выбрать…
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void api.phoneCompanionOpenDownloadDir()}
              className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-muted hover:text-ink disabled:opacity-50"
            >
              Открыть
            </button>
            {compInfo?.customDownloadDir ? (
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleResetDownloadDir()}
                className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-muted hover:text-ink disabled:opacity-50"
              >
                По умолчанию
              </button>
            ) : null}
          </div>
        </div>
      </div>

      {/* 2. Экран (scrcpy) и отладка ADB */}
      <div className="flex flex-col gap-2 rounded-xl border border-line bg-surface p-2.5">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[12.5px] font-[520] text-ink">Экран и отладка ADB (scrcpy)</span>
          <button
            type="button"
            disabled={!adbStatus?.adbFound || busy}
            onClick={() => void handleQrStart()}
            className="rounded-full border border-line bg-panel px-2.5 py-0.5 text-[10.5px] text-signal hover:border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] disabled:opacity-50"
          >
            {busyAction === "qr-start" ? "…" : "По QR"}
          </button>
        </div>

        {adbStatus && !adbStatus.scrcpyFound ? (
          <div className="flex items-center justify-between gap-2 rounded-lg border border-line bg-panel p-2">
            <span className="text-[11px] text-muted">
              Нужен scrcpy для трансляции экрана (~10 МБ).
            </span>
            <button
              type="button"
              disabled={installingScrcpy}
              onClick={() => void handleInstallScrcpy()}
              className="shrink-0 rounded-lg border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1 text-[11px] text-ink disabled:opacity-60"
            >
              {installingScrcpy ? "Скачиваю…" : "Скачать scrcpy"}
            </button>
          </div>
        ) : null}

        {adbStatus && adbStatus.devices.length > 0 ? (
          <div className="flex flex-col gap-1">
            {adbStatus.devices.map((dev) => {
              const ready = dev.state === "device";
              const isUsb = dev.transport === "usb";
              return (
                <div
                  key={dev.serial}
                  className="flex items-center justify-between gap-2 rounded-lg border border-line bg-panel px-2.5 py-1.5"
                >
                  <div className="flex min-w-0 items-center gap-2">
                    <span className="rounded border border-line bg-surface px-1.5 py-0.5 font-mono text-[9.5px] uppercase text-muted">
                      {isUsb ? "USB" : "Wi-Fi"}
                    </span>
                    <div className="min-w-0">
                      <p className="m-0 truncate text-[11.5px] text-ink">{dev.model}</p>
                      <p className="m-0 truncate font-mono text-[10px] text-muted">
                        {dev.serial} ·{" "}
                        <span className={ready ? "text-[#52b87b]" : "text-warn-soft"}>
                          {deviceStateLabel(dev.state)}
                        </span>
                      </p>
                    </div>
                  </div>
                  {isUsb && ready ? (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleSwitchTcpip(dev.serial)}
                      className="shrink-0 rounded-md border border-line bg-surface px-2 py-0.5 text-[10.5px] text-muted hover:text-ink"
                    >
                      По Wi-Fi
                    </button>
                  ) : null}
                </div>
              );
            })}
          </div>
        ) : (
          <p className="m-0 text-[11px] text-faint">
            Устройства ADB не подключены. Нажми «По QR» или подключи кабель USB.
          </p>
        )}

        {qr ? (
          <div className="flex items-start gap-2.5 rounded-xl border border-[color-mix(in_srgb,var(--color-signal)_35%,var(--color-line))] bg-panel p-2">
            <QrCodeSvg payload={qr.payload} />
            <div className="flex min-w-0 flex-1 flex-col gap-1">
              <span className="text-[11.5px] font-[520] text-ink">Подключение ADB по QR</span>
              <p className="m-0 text-[10.5px] leading-snug text-muted">
                Для разработчиков → Отладка по Wi-Fi → Подключить устройство по QR-коду.
              </p>
              <p className={`m-0 text-[10.5px] font-[500] ${qrToneClass}`}>{qr.message}</p>
              <div className="flex items-center gap-1.5 pt-0.5">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handleQrStart()}
                  className="rounded-md border border-line bg-surface px-2 py-0.5 text-[10.5px] text-ink"
                >
                  Новый QR
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handleQrCancel()}
                  className="rounded-md border border-line bg-transparent px-2 py-0.5 text-[10.5px] text-muted hover:text-ink"
                >
                  Скрыть
                </button>
              </div>
            </div>
          </div>
        ) : null}

        {/* Настройки качества и поведения экрана */}
        <div className="border-t border-line pt-2">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11.5px] text-muted">Разрешение потока</span>
            <div className="flex gap-1 rounded-lg bg-panel p-0.5">
              {MAX_SIZES.map((item) => (
                <button
                  key={item.value}
                  type="button"
                  aria-pressed={prefs.maxSize === item.value}
                  onClick={() => updatePrefs({ maxSize: item.value })}
                  className="rounded-md border-0 bg-transparent px-2 py-0.5 font-mono text-[10.5px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                >
                  {item.label}
                </button>
              ))}
            </div>
          </div>

          <div className="mt-2 grid grid-cols-2 gap-1.5">
            {(
              [
                { key: "turnScreenOff", label: "Гасить экран" },
                { key: "alwaysOnTop", label: "Поверх (в окне)" },
                { key: "audio", label: "Звук (в окне)" },
                { key: "borderless", label: "Без рамки (в окне)" },
              ] as const
            ).map((item) => {
              const checked = prefs[item.key];
              return (
                <button
                  key={item.key}
                  type="button"
                  aria-pressed={checked}
                  onClick={() => updatePrefs({ [item.key]: !checked })}
                  className={
                    checked
                      ? "flex items-center justify-between rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_42%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,var(--color-panel))] px-2 py-1 text-[11px] text-signal"
                      : "flex items-center justify-between rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-muted hover:text-ink"
                  }
                >
                  <span>{item.label}</span>
                  <span className="font-mono text-[10px]">{checked ? "вкл" : "выкл"}</span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Ручной ввод ADB */}
        <div className="border-t border-line pt-2">
          <button
            type="button"
            aria-expanded={adbManualOpen}
            onClick={() => setAdbManualOpen((v) => !v)}
            className="flex w-full items-center justify-between border-0 bg-transparent p-0 text-left text-[11px] text-muted hover:text-ink"
          >
            <span>Ввести ADB вручную (IP / код)</span>
            <ExpandIcon open={adbManualOpen} />
          </button>
          {adbManualOpen ? (
            <div className="mt-2 flex flex-col gap-1.5">
              <div className="flex items-center gap-1.5">
                <input
                  type="text"
                  value={wifiAddr}
                  onChange={(e) => setWifiAddr(e.target.value)}
                  placeholder="192.168.1.50:5555"
                  className="min-w-0 flex-1 rounded-lg border border-line bg-panel px-2 py-1 font-mono text-[11px] text-ink outline-none"
                />
                <button
                  type="button"
                  disabled={busy || !wifiAddr.trim()}
                  onClick={() => void handleWifiConnect()}
                  className="shrink-0 rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-ink disabled:opacity-50"
                >
                  Подключить
                </button>
              </div>
              <div className="flex items-center gap-1.5">
                <input
                  type="text"
                  value={adbPairAddr}
                  onChange={(e) => setAdbPairAddr(e.target.value)}
                  placeholder="IP:порт сопряжения"
                  className="min-w-0 flex-1 rounded-lg border border-line bg-panel px-2 py-1 font-mono text-[11px] text-ink outline-none"
                />
                <input
                  type="text"
                  value={adbPairCode}
                  onChange={(e) => setAdbPairCode(e.target.value)}
                  placeholder="Код"
                  className="w-[68px] shrink-0 rounded-lg border border-line bg-panel px-2 py-1 font-mono text-[11px] text-ink outline-none"
                />
                <button
                  type="button"
                  disabled={busy || !adbPairAddr.trim() || !adbPairCode.trim()}
                  onClick={() => void handleWifiPair()}
                  className="shrink-0 rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-ink disabled:opacity-50"
                >
                  Связать
                </button>
              </div>
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}
