import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { useMainState } from "@entities/app";
import { clampStartMenu } from "@features/start-menu/model";
import { api, desktop } from "@shared/api";
import type { CompanionInfo, DiscoveredCompanion } from "@shared/model/types";
import { ExpandIcon } from "@shared/ui";
import { notifyPhoneChanged } from "./phone-prefs";
import { formatPairCode, QrCodeSvg } from "./qr-code";

export function PhoneSettingsFields() {
  const mainState = useMainState();
  const [compInfo, setCompInfo] = useState<CompanionInfo | null>(null);

  const [pairHost, setPairHost] = useState("");
  const [pairCode, setPairCode] = useState("");
  const [compManualOpen, setCompManualOpen] = useState(false);
  const [qrExpanded, setQrExpanded] = useState(false);

  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);

  const refreshAll = useCallback(async () => {
    setBusyAction("refresh");
    try {
      const cInfo = await api.phoneCompanionInfo();
      setCompInfo(cInfo);
      setPairHost((prev) => prev || cInfo.discovered[0]?.host || "");
      setPairCode((prev) => prev || cInfo.pairCode || "");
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
    let unlistenDisc: (() => void) | null = null;
    let unlistenPaired: (() => void) | null = null;

    void listen<DiscoveredCompanion[]>("phone:companion-discovered", (event) => {
      if (!active) return;
      setCompInfo((prev) => (prev ? { ...prev, discovered: event.payload } : prev));
      setPairHost((prev) => prev || event.payload[0]?.host || "");
    }).then((fn) => {
      if (active) unlistenDisc = fn;
      else fn();
    });

    void listen<CompanionInfo>("phone:companion-paired", (event) => {
      if (!active) return;
      setCompInfo(event.payload);
      setPairCode(event.payload.pairCode);
      setQrExpanded(false);
      setError(null);
      setNote(`Телефон подключён: ${event.payload.deviceName ?? "Android"}`);
      notifyPhoneChanged();
    }).then((fn) => {
      if (active) unlistenPaired = fn;
      else fn();
    });

    return () => {
      active = false;
      unlistenDisc?.();
      unlistenPaired?.();
    };
  }, []);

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
      setPairCode(next.pairCode);
      setNote("Lumen Companion привязан");
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Ошибка привязки Companion");
    } finally {
      setBusyAction(null);
    }
  };

  const handleRegenerateCode = async () => {
    setBusyAction("comp-regen");
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneCompanionRegenerateCode();
      setCompInfo(next);
      setPairCode(next.pairCode);
      setNote("Код сопряжения обновлён и сохранён");
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось обновить код");
    } finally {
      setBusyAction(null);
    }
  };

  const handleCompanionUnpair = async (id?: string) => {
    setBusyAction(`comp-unpair:${id ?? "active"}`);
    setError(null);
    setNote(null);
    try {
      const next = await api.phoneCompanionUnpair(id);
      setCompInfo(next);
      setNote("Устройство отвязано");
      notifyPhoneChanged();
    } finally {
      setBusyAction(null);
    }
  };

  const handleSetRole = async (id: string, role: string) => {
    setBusyAction(`role:${id}`);
    setError(null);
    try {
      const next = await api.phoneCompanionSetRole(id, role);
      setCompInfo(next);
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось изменить роль");
    } finally {
      setBusyAction(null);
    }
  };

  const handleSelectDevice = async (id: string) => {
    setBusyAction(`sel:${id}`);
    setError(null);
    try {
      const next = await api.phoneCompanionSelect(id);
      setCompInfo(next);
      notifyPhoneChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось выбрать устройство");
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
          <>
            <div className="flex flex-col gap-1.5">
              {(compInfo.devices ?? []).map((dev) => (
                <div
                  key={dev.id}
                  className="flex flex-col gap-1.5 rounded-lg border border-line bg-panel px-2.5 py-2"
                >
                  <div className="flex items-center justify-between gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleSelectDevice(dev.id)}
                      className="min-w-0 flex-1 border-0 bg-transparent p-0 text-left"
                    >
                      <p className="m-0 flex items-center gap-1.5 truncate text-[12px] font-[500] text-ink">
                        <i
                          className={`size-1.5 shrink-0 rounded-full ${dev.online ? "bg-signal" : "bg-faint"}`}
                          aria-hidden="true"
                        />
                        <span className="truncate">{dev.deviceName}</span>
                        {dev.active ? (
                          <span className="shrink-0 rounded-full bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] px-1.5 py-px text-[9.5px] text-signal">
                            активный
                          </span>
                        ) : null}
                      </p>
                      <p className="m-0 font-mono text-[10.5px] text-muted">
                        {dev.host}:{dev.port}
                      </p>
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleCompanionUnpair(dev.id)}
                      className="shrink-0 rounded-lg border border-line bg-surface px-2.5 py-1 text-[11px] text-warn-soft"
                    >
                      Отвязать
                    </button>
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[10.5px] text-muted">Назначение:</span>
                    <div className="flex items-center gap-1">
                      {(
                        [
                          ["phone", "Телефон"],
                          ["panel", "Экран-панель"],
                          ["both", "Оба"],
                        ] as const
                      ).map(([roleId, label]) => (
                        <button
                          key={roleId}
                          type="button"
                          disabled={busy}
                          onClick={() => void handleSetRole(dev.id, roleId)}
                          className={`rounded-md border px-2 py-0.5 text-[10px] ${
                            dev.role === roleId
                              ? "border-[color-mix(in_srgb,var(--color-signal)_50%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_15%,transparent)] text-ink"
                              : "border-line bg-surface text-muted hover:text-ink"
                          }`}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              ))}
            </div>

            <button
              type="button"
              aria-expanded={qrExpanded}
              onClick={() => setQrExpanded((v) => !v)}
              className="flex w-full items-center justify-between border-0 bg-transparent p-0 text-left text-[11px] text-muted hover:text-ink"
            >
              <span>Добавить ещё телефон (QR-код и код сопряжения)</span>
              <ExpandIcon open={qrExpanded} />
            </button>
            {qrExpanded ? (
              <div className="flex items-center gap-3 rounded-xl border border-line bg-panel p-2.5">
                <QrCodeSvg value={compInfo.qrPayload} size={116} />
                <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                  <span className="text-[10px] uppercase tracking-[0.06em] text-faint">
                    Запомненный код
                  </span>
                  <span className="font-mono text-[16px] font-semibold tracking-[0.14em] text-ink tabular-nums">
                    {formatPairCode(compInfo.pairCode)}
                  </span>
                  <p className="m-0 text-[10.5px] leading-snug text-muted">
                    Отсканируй QR-код, чтобы переподключить этот или другой телефон.
                  </p>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleRegenerateCode()}
                    className="mt-0.5 self-start rounded-lg border border-line bg-surface px-2.5 py-1 text-[10.5px] text-muted enabled:hover:text-ink"
                  >
                    {busyAction === "comp-regen" ? "…" : "Сменить код"}
                  </button>
                </div>
              </div>
            ) : null}
          </>
        ) : (
          <>
            {compInfo?.qrPayload ? (
              <div className="flex items-center gap-3 rounded-xl border border-line bg-panel p-2.5">
                <QrCodeSvg value={compInfo.qrPayload} size={120} />
                <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                  <span className="text-[11.5px] font-[520] text-ink">
                    Отсканируй в Lumen Companion
                  </span>
                  <div className="flex items-center justify-between gap-2 rounded-lg border border-line bg-surface px-2 py-1">
                    <div>
                      <span className="block text-[9.5px] uppercase tracking-[0.06em] text-faint">
                        Запомненный код
                      </span>
                      <span className="font-mono text-[14px] font-semibold tracking-[0.14em] text-ink tabular-nums">
                        {formatPairCode(compInfo.pairCode)}
                      </span>
                    </div>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleRegenerateCode()}
                      className="rounded-md border border-line bg-panel px-2 py-0.5 text-[10.5px] text-muted enabled:hover:text-ink"
                    >
                      {busyAction === "comp-regen" ? "…" : "Новый"}
                    </button>
                  </div>
                  {compInfo.pcHosts[0] ? (
                    <span className="truncate font-mono text-[10px] text-faint">
                      ПК: {compInfo.pcHosts[0]}:{compInfo.pairPort}
                    </span>
                  ) : null}
                </div>
              </div>
            ) : null}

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
    </div>
  );
}
