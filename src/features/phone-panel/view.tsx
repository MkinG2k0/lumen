import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { QrCodeSvg } from "@features/phone/qr-code";
import { api, desktop } from "@shared/api";
import type {
  CompanionInfo,
  PanelMonitorsSnapshot,
  PhonePanelConfig,
  PhonePanelStatus,
  PhonePanelTelemetry,
} from "@shared/model/types";
import {
  activeProfileOf,
  createDefaultPhonePanelConfig,
  ORIENTATION_SPECS,
  samplePhonePanelTelemetry,
} from "./model";
import { PhoneWidgetPreview } from "./widget-preview";

function roleLabel(role: string): string {
  if (role === "panel") return "Панель";
  if (role === "both") return "Телефон + Панель";
  return "Телефон";
}

export function PhonePanelScreen() {
  const [status, setStatus] = useState<PhonePanelStatus | null>(null);
  const [config, setConfig] = useState<PhonePanelConfig>(createDefaultPhonePanelConfig);
  const [telemetry, setTelemetry] = useState<PhonePanelTelemetry>(samplePhonePanelTelemetry);
  const [compInfo, setCompInfo] = useState<CompanionInfo | null>(null);
  const [monitorsSnap, setMonitorsSnap] = useState<PanelMonitorsSnapshot | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadAll = useCallback(async () => {
    try {
      const [st, cfg, tel, comp, mons] = await Promise.all([
        api.phonePanelStatus(),
        api.phonePanelGetConfig(),
        api.phonePanelTelemetry(),
        api.phoneCompanionInfo().catch(() => null),
        api.phonePanelMonitors().catch(() => null),
      ]);
      setStatus(st);
      setConfig(cfg);
      setTelemetry(tel);
      if (comp) setCompInfo(comp);
      if (mons) setMonitorsSnap(mons);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось загрузить состояние панели");
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    if (!desktop()) return;
    let active = true;
    let unlistenClients: (() => void) | null = null;
    let unlistenConfig: (() => void) | null = null;
    let unlistenPaired: (() => void) | null = null;

    void listen("phone-panel:clients-changed", () => {
      if (active) void api.phonePanelStatus().then(setStatus).catch(() => undefined);
    }).then((fn) => {
      if (active) unlistenClients = fn;
      else fn();
    });

    void listen<PhonePanelConfig>("phone-panel:config-changed", (ev) => {
      if (!active) return;
      setConfig(ev.payload);
      void api.phonePanelStatus().then(setStatus).catch(() => undefined);
    }).then((fn) => {
      if (active) unlistenConfig = fn;
      else fn();
    });

    void listen<CompanionInfo>("phone:companion-paired", (ev) => {
      if (active) setCompInfo(ev.payload);
    }).then((fn) => {
      if (active) unlistenPaired = fn;
      else fn();
    });

    const timer = window.setInterval(() => {
      void api.phonePanelTelemetry().then(setTelemetry).catch(() => undefined);
      void api.phonePanelStatus().then(setStatus).catch(() => undefined);
    }, 2500);

    return () => {
      active = false;
      window.clearInterval(timer);
      unlistenClients?.();
      unlistenConfig?.();
      unlistenPaired?.();
    };
  }, []);

  useEffect(() => {
    if (!note) return;
    const id = window.setTimeout(() => setNote(null), 2600);
    return () => window.clearTimeout(id);
  }, [note]);

  const profile = activeProfileOf(config);
  const firstPage = profile.pages[0] ?? { id: "empty", title: "", widgets: [] };
  const orientSpec =
    ORIENTATION_SPECS[profile.orientation as keyof typeof ORIENTATION_SPECS] ??
    ORIENTATION_SPECS.landscape;

  const saveConfig = async (next: PhonePanelConfig) => {
    setConfig(next);
    setError(null);
    try {
      const saved = await api.phonePanelSaveConfig(next);
      setConfig(saved);
      const st = await api.phonePanelStatus();
      setStatus(st);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось сохранить настройки");
    }
  };

  const handleToggleEnabled = () => {
    void saveConfig({ ...config, enabled: !config.enabled });
  };

  const handleToggleUsbPowerSync = () => {
    const next = !(config.usbPowerSync ?? true);
    void saveConfig({ ...config, usbPowerSync: next });
    setNote(
      next
        ? "Сон и автозапуск панели по USB включены"
        : "Синхронизация сна и автозапуска по USB выключена",
    );
  };

  const handleSelectProfile = (id: string) => {
    void saveConfig({ ...config, activeProfileId: id });
    setNote("Профиль отправлен на экран телефона");
  };

  const handleAssignDeviceProfile = (deviceId: string, profileId: string) => {
    const nextMap = { ...(config.deviceProfiles ?? {}) };
    if (!profileId) {
      delete nextMap[deviceId];
    } else {
      nextMap[deviceId] = profileId;
    }
    void saveConfig({ ...config, deviceProfiles: nextMap });
    setNote("Панель устройства обновлена");
  };

  const handleCreateDeviceProfile = (deviceId: string, deviceName: string) => {
    const base = activeProfileOf(config);
    const id = `dev-${deviceId.slice(-6)}-${Date.now().toString(36)}`;
    const clone = {
      ...base,
      id,
      name: `Панель · ${deviceName}`,
      theme: { ...base.theme },
      pages: base.pages.map((pg) => ({
        ...pg,
        id: `${pg.id}-${Date.now().toString(36)}`,
        widgets: pg.widgets.map((w) => ({ ...w, opts: { ...w.opts } })),
      })),
    };
    const nextMap = { ...(config.deviceProfiles ?? {}), [deviceId]: id };
    void saveConfig({
      ...config,
      activeProfileId: id,
      deviceProfiles: nextMap,
      profiles: [...config.profiles, clone],
    });
    setNote(`Создана отдельная панель для ${deviceName}`);
  };

  const handleCopyUrl = async () => {
    if (!status?.url) return;
    try {
      await api.writeText(status.url);
      setNote("Ссылка скопирована");
    } catch {
      setError("Не удалось скопировать ссылку");
    }
  };

  const handleOpenOnDevice = async (deviceId: string) => {
    setBusy(`open:${deviceId}`);
    setError(null);
    try {
      const name = await api.phonePanelOpenOnDevice(deviceId);
      setNote(`Панель открыта на ${name}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Телефон недоступен");
    } finally {
      setBusy(null);
    }
  };

  const handlePushApk = async (deviceId?: string) => {
    setBusy(`apk:${deviceId ?? "all"}`);
    setError(null);
    try {
      const sent = await api.phoneCompanionPushApk(deviceId);
      setNote(`APK отправлен по Wi-Fi: ${sent.join(", ")} — нажми на уведомление на телефоне`);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось отправить APK");
    } finally {
      setBusy(null);
    }
  };

  const handleRefreshMonitors = async () => {
    setBusy("monitors");
    setError(null);
    try {
      const mons = await api.phonePanelMonitors();
      setMonitorsSnap(mons);
      setNote(`Найдено экранов: ${mons.monitors.length}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось обновить список мониторов");
    } finally {
      setBusy(null);
    }
  };

  const handleInstallVdd = async () => {
    setBusy("vdd");
    setError(null);
    try {
      await api.phonePanelInstallVdd();
      setNote("Запущен Virtual Driver Control — нажми Install в открывшемся окне, затем «Обновить»");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось запустить установщик драйвера");
    } finally {
      setBusy(null);
    }
  };

  const handleOpenDisplaySettings = () => {
    void api.phonePanelOpenDisplaySettings().catch(() => undefined);
  };

  const handleSetMonitorScale = async (scalePercent: number) => {
    setBusy(`scale:${scalePercent}`);
    setError(null);
    try {
      const next = await api.phonePanelSetMonitorScale(
        scalePercent,
        monitorsSnap?.effectiveMonitorId ?? undefined,
      );
      setMonitorsSnap(next);
      setNote(`Масштаб 2-го экрана установлен: ${scalePercent}%`);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось изменить масштаб экрана");
    } finally {
      setBusy(null);
    }
  };

  const handleSelectQualityPreset = (preset: "smooth" | "balanced" | "sharp" | "fhd") => {
    const map = {
      smooth: { screenMaxWidth: 854, screenQuality: 54 },
      balanced: { screenMaxWidth: 960, screenQuality: 62 },
      sharp: { screenMaxWidth: 1280, screenQuality: 74 },
      fhd: { screenMaxWidth: 1920, screenQuality: 80 },
    } as const;
    void saveConfig({ ...config, ...map[preset] });
  };

  const handleOpenStudio = () => {
    setError(null);
    if (!desktop()) {
      window.open(`${window.location.pathname}?phonePanelStudio=1`, "_blank");
      return;
    }
    void api.openPhonePanelStudio().catch((err: unknown) => {
      setError(err instanceof Error ? err.message : "Не удалось открыть конструктор");
    });
  };

  const handleRegenToken = async () => {
    setBusy("token");
    setError(null);
    try {
      const next = await api.phonePanelRegenerateToken();
      setStatus(next);
      setNote("Токен обновлён");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Ошибка смены токена");
    } finally {
      setBusy(null);
    }
  };

  const cardSurface = "aw-widget rounded-[18px] border border-line bg-surface p-3";
  const pairedDevices = compInfo?.devices ?? [];
  const connectedClients = status?.clients ?? [];
  const effectiveMonitor =
    monitorsSnap?.monitors.find((m) => m.id === monitorsSnap.effectiveMonitorId) ?? null;
  const currentQualityPreset: "smooth" | "balanced" | "sharp" | "fhd" =
    (config.screenMaxWidth ?? 1280) <= 860
      ? "smooth"
      : (config.screenMaxWidth ?? 1280) <= 1040
        ? "balanced"
        : (config.screenMaxWidth ?? 1280) <= 1400
          ? "sharp"
          : "fhd";

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {/* 1. Статус сервера и быстрые действия */}
      <section className={cardSurface}>
        <div className="flex items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <i
                className="size-2 shrink-0 rounded-full"
                style={{
                  background:
                    status?.running && config.enabled ? "var(--color-signal)" : "var(--color-faint)",
                  boxShadow:
                    status?.running && config.enabled ? "0 0 8px var(--color-signal)" : "none",
                }}
                aria-hidden="true"
              />
              <p className="m-0 truncate text-[14.5px] font-semibold text-ink">
                Экран из телефона
              </p>
            </div>
            <p className="m-0 mt-0.5 truncate font-mono text-[11px] text-muted">
              {status?.running && config.enabled
                ? `Порт ${status.port} · подключено экранов: ${connectedClients.length}`
                : config.enabled
                  ? "Запускаем локальный веб-сервер…"
                  : "Веб-панель приостановлена"}
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={handleToggleEnabled}
              className={`rounded-full px-2.5 py-1 text-[11px] font-medium ${
                config.enabled
                  ? "bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-signal"
                  : "border border-line bg-panel text-muted"
              }`}
            >
              {config.enabled ? "Вкл" : "Выкл"}
            </button>
            <button
              type="button"
              onClick={handleOpenStudio}
              className="rounded-xl border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-1.5 text-[11.5px] font-semibold text-ink hover:brightness-110"
            >
              Конструктор
            </button>
          </div>
        </div>

        {/* QR + ссылка для любого браузера / Companion */}
        {status?.url ? (
          <div className="mt-3 flex items-center gap-3 rounded-2xl border border-line bg-panel p-2.5">
            <QrCodeSvg value={status.url} size={118} />
            <div className="flex min-w-0 flex-1 flex-col gap-1.5">
              <p className="m-0 text-[12px] font-[540] text-ink">
                Открой на втором телефоне
              </p>
              <p className="m-0 text-[10.5px] leading-snug text-muted">
                Наведи камеру телефона на QR-код или открой через Lumen Companion — панель работает в реальном времени по Wi-Fi.
              </p>
              <div className="flex items-center gap-1.5 rounded-lg border border-line bg-surface px-2 py-1">
                <span className="min-w-0 flex-1 truncate font-mono text-[10px] text-ink">
                  {status.url}
                </span>
                <button
                  type="button"
                  onClick={() => void handleCopyUrl()}
                  className="shrink-0 rounded-md border border-line bg-panel px-2 py-0.5 text-[10px] text-muted hover:text-ink"
                >
                  Копировать
                </button>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  disabled={busy === "token"}
                  onClick={() => void handleRegenToken()}
                  className="rounded-lg border border-line bg-surface px-2 py-0.5 text-[10px] text-muted hover:text-ink"
                >
                  {busy === "token" ? "…" : "Сменить токен"}
                </button>
                <button
                  type="button"
                  onClick={() => void saveConfig({ ...config, requireToken: !config.requireToken })}
                  className="rounded-lg border border-line bg-surface px-2 py-0.5 text-[10px] text-muted hover:text-ink"
                >
                  Токен: {config.requireToken ? "да" : "выкл"}
                </button>
                <button
                  type="button"
                  onClick={handleToggleUsbPowerSync}
                  title="Уводить в сон только телефон, подключённый к ПК по USB, когда ПК выключен/спит, и сразу открывать панель при включении ПК"
                  className={`rounded-lg border px-2 py-0.5 text-[10px] ${
                    (config.usbPowerSync ?? true)
                      ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_12%,transparent)] text-signal"
                      : "border-line bg-surface text-muted hover:text-ink"
                  }`}
                >
                  USB сон/старт: {(config.usbPowerSync ?? true) ? "вкл" : "выкл"}
                </button>
              </div>
            </div>
          </div>
        ) : null}

        {connectedClients.length > 0 ? (
          <div className="mt-2.5 flex flex-wrap gap-1.5">
            {connectedClients.map((c) => (
              <span
                key={c.id}
                className="inline-flex items-center gap-1.5 rounded-full border border-line bg-raised px-2.5 py-1 font-mono text-[10px] text-ink"
              >
                <i className="size-1.5 rounded-full bg-signal" aria-hidden="true" />
                {c.label}
                {c.viewport ? <span className="text-muted">· {c.viewport}</span> : null}
                <span className="text-faint">({c.ip})</span>
              </span>
            ))}
          </div>
        ) : null}

        {note ? <p className="m-0 mt-2 text-[11px] text-signal">{note}</p> : null}
        {error ? <p className="m-0 mt-2 text-[11px] text-warn-soft">{error}</p> : null}
      </section>

      {/* 2. Привязанные телефоны Lumen Companion (1 клик — открыть панель) */}
      {pairedDevices.length > 0 ? (
        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
              Подключённые устройства ({pairedDevices.length})
            </span>
            {compInfo?.apkPath ? (
              <button
                type="button"
                disabled={busy !== null}
                onClick={() => void handlePushApk()}
                className="rounded-full border border-line bg-panel px-2.5 py-0.5 text-[10px] text-ink hover:bg-[var(--color-hover)] disabled:opacity-50"
              >
                {busy === "apk:all" ? "Отправляю…" : "Обновить APK по Wi-Fi"}
              </button>
            ) : (
              <span className="text-[10px] text-muted">Запуск панели в 1 клик</span>
            )}
          </div>
          <div className="mt-2 flex flex-col gap-2">
            {pairedDevices.map((dev) => {
              const assignedId = config.deviceProfiles?.[dev.id] ?? "";
              return (
                <div
                  key={dev.id}
                  className="flex flex-col gap-2 rounded-xl border border-line/80 bg-raised px-2.5 py-2"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <i
                          className={`size-1.5 shrink-0 rounded-full ${dev.online ? "bg-signal" : "bg-faint"}`}
                          aria-hidden="true"
                        />
                        <span className="truncate text-[12px] font-medium text-ink">
                          {dev.deviceName}
                        </span>
                        <span className="shrink-0 rounded-full border border-line bg-surface px-1.5 py-px text-[9.5px] text-muted">
                          {roleLabel(dev.role)}
                        </span>
                        {dev.usbToPc ? (
                          <span
                            title="Подключён к ПК по USB — уходит в сон при выключении ПК и сам открывает панель при включении"
                            className="shrink-0 rounded-full border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-1.5 py-px text-[9.5px] font-medium text-signal"
                          >
                            USB
                          </span>
                        ) : null}
                      </div>
                      <p className="m-0 mt-0.5 truncate font-mono text-[10px] text-faint">
                        {dev.host}:{dev.port}
                      </p>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      {compInfo?.apkPath ? (
                        <button
                          type="button"
                          disabled={busy !== null}
                          onClick={() => void handlePushApk(dev.id)}
                          title="Отправить свежий APK на этот телефон по Wi-Fi"
                          className="rounded-lg border border-line bg-panel px-2 py-1 text-[10.5px] text-muted hover:text-ink disabled:opacity-50"
                        >
                          {busy === `apk:${dev.id}` ? "…" : "APK ↗"}
                        </button>
                      ) : null}
                      <button
                        type="button"
                        disabled={busy !== null}
                        onClick={() => void handleOpenOnDevice(dev.id)}
                        className="rounded-lg border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1 text-[11px] font-medium text-ink disabled:opacity-50"
                      >
                        {busy === `open:${dev.id}` ? "…" : "Открыть панель"}
                      </button>
                    </div>
                  </div>

                  {/* Индивидуальный выбор профиля панели для этого телефона */}
                  <div className="flex items-center gap-1.5 border-t border-line/60 pt-1.5">
                    <span className="shrink-0 text-[10px] text-muted">Своя панель:</span>
                    <select
                      value={assignedId}
                      onChange={(e) => handleAssignDeviceProfile(dev.id, e.target.value)}
                      className="min-w-0 flex-1 rounded-lg border border-line bg-panel px-2 py-1 text-[10.5px] text-ink outline-none"
                    >
                      <option value="">Общий профиль ({profile.name})</option>
                      {config.profiles.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.name}
                        </option>
                      ))}
                    </select>
                    <button
                      type="button"
                      onClick={() => handleCreateDeviceProfile(dev.id, dev.deviceName)}
                      title="Создать отдельный профиль для этого телефона"
                      className="shrink-0 rounded-lg border border-line bg-panel px-2 py-1 text-[10px] text-muted hover:text-ink"
                    >
                      + Свой
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        if (assignedId && assignedId !== config.activeProfileId) {
                          void saveConfig({ ...config, activeProfileId: assignedId });
                        }
                        handleOpenStudio();
                      }}
                      title="Открыть конструктор для панели этого телефона"
                      className="shrink-0 rounded-lg border border-line bg-panel px-2 py-1 text-[10px] text-ink hover:bg-[var(--color-hover)]"
                    >
                      Конструктор
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      ) : null}

      {/* 2.5. Виртуальный 2-й монитор (видео и браузер на телефоне) */}
      <section className={cardSurface}>
        <div className="flex items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <i
                className={`size-1.5 shrink-0 rounded-full ${monitorsSnap?.hasSecondary ? "bg-signal" : "bg-faint"}`}
                aria-hidden="true"
              />
              <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
                2-й монитор (браузер и видео)
              </span>
              {monitorsSnap?.h264Available ? (
                <span className="shrink-0 rounded-full border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-1.5 py-px font-mono text-[9.5px] font-medium text-signal">
                  H.264 {monitorsSnap.h264Encoder || "HW"}
                </span>
              ) : null}
            </div>
            <p className="m-0 mt-0.5 truncate text-[11px] text-muted">
              {monitorsSnap?.hasSecondary
                ? `Активен: ${monitorsSnap.effectiveMonitorName ?? "2-й экран"}`
                : "Поставь виртуальный дисплей и перетаскивай туда вкладку браузера"}
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <button
              type="button"
              disabled={busy !== null}
              onClick={() => void handleRefreshMonitors()}
              className="rounded-lg border border-line bg-panel px-2 py-1 text-[10px] text-muted hover:text-ink disabled:opacity-50"
            >
              {busy === "monitors" ? "…" : "Обновить"}
            </button>
            <button
              type="button"
              onClick={handleOpenDisplaySettings}
              className="rounded-lg border border-line bg-panel px-2 py-1 text-[10px] text-muted hover:text-ink"
            >
              Экраны Windows
            </button>
          </div>
        </div>

        <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={busy !== null}
            onClick={() => void handleInstallVdd()}
            className={`rounded-xl border px-2.5 py-1.5 text-[11px] font-medium disabled:opacity-50 ${
              monitorsSnap?.vddInstalled
                ? "border-line bg-panel text-ink hover:bg-[var(--color-hover)]"
                : "border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph text-ink hover:brightness-110"
            }`}
          >
            {busy === "vdd"
              ? "Скачиваю Virtual Display Driver…"
              : monitorsSnap?.vddInstalled
                ? "Настроить Virtual Display Driver ↗"
                : "Установить Virtual Display Driver (1 клик)"}
          </button>

          <button
            type="button"
            onClick={() =>
              void saveConfig({
                ...config,
                screenAutoSwitch: !(config.screenAutoSwitch ?? true),
              })
            }
            className={`rounded-xl border px-2.5 py-1.5 text-[10.5px] font-medium ${
              (config.screenAutoSwitch ?? true)
                ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_12%,transparent)] text-signal"
                : "border-line bg-panel text-muted hover:text-ink"
            }`}
          >
            Авто-экран при окне: {(config.screenAutoSwitch ?? true) ? "вкл" : "выкл"}
          </button>
        </div>

        <div className="mt-2.5 grid grid-cols-3 gap-1.5">
          <label className="col-span-3 flex flex-col gap-1">
            <span className="text-[10px] text-faint">Какой экран показывать</span>
            <select
              value={config.screenMonitorId ?? ""}
              onChange={(e) => void saveConfig({ ...config, screenMonitorId: e.target.value })}
              className="rounded-lg border border-line bg-panel px-2 py-1 text-[10.5px] text-ink outline-none"
            >
              <option value="">Авто (виртуальный / 2-й монитор)</option>
              {(monitorsSnap?.monitors ?? []).map((m) => (
                <option key={m.id} value={m.id}>
                  {m.friendlyName} ({m.width}×{m.height}, {m.scalePercent}%)
                  {m.isPrimary ? " · основной" : ""}
                </option>
              ))}
            </select>
          </label>
          <label className="col-span-2 flex flex-col gap-1">
            <span className="text-[10px] text-faint">Качество и разрешение видео</span>
            <select
              value={currentQualityPreset}
              onChange={(e) =>
                handleSelectQualityPreset(
                  e.target.value as "smooth" | "balanced" | "sharp" | "fhd",
                )
              }
              className="rounded-lg border border-line bg-panel px-2 py-1 text-[10.5px] text-ink outline-none"
            >
              <option value="smooth">480p · Плавно (мин. трафик)</option>
              <option value="balanced">540p · Баланс</option>
              <option value="sharp">720p · Чётко (рекомендуется для H.264)</option>
              <option value="fhd">1080p · Full HD (H.264)</option>
            </select>
          </label>
          <label className="flex flex-col gap-1">
            <span className="text-[10px] text-faint">FPS видео</span>
            <select
              value={config.screenFps ?? 60}
              onChange={(e) => void saveConfig({ ...config, screenFps: Number(e.target.value) })}
              className="rounded-lg border border-line bg-panel px-2 py-1 text-[10.5px] text-ink outline-none"
            >
              <option value={24}>24 FPS</option>
              <option value={30}>30 FPS</option>
              <option value={60}>60 FPS</option>
            </select>
          </label>
        </div>

        {/* Масштаб интерфейса Windows на 2-м мониторе */}
        {effectiveMonitor ? (
          <div className="mt-2.5 rounded-xl border border-line/70 bg-panel px-2.5 py-2">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[10.5px] font-medium text-ink">
                Масштаб интерфейса ({effectiveMonitor.friendlyName})
              </span>
              <span className="font-mono text-[10.5px] text-signal">
                {effectiveMonitor.scalePercent}%
              </span>
            </div>
            <div className="mt-1.5 flex flex-wrap gap-1">
              {(effectiveMonitor.supportedScales?.length
                ? effectiveMonitor.supportedScales
                : [100, 125, 150, 175, 200, 225, 250]
              ).map((pct) => {
                const active = effectiveMonitor.scalePercent === pct;
                return (
                  <button
                    key={pct}
                    type="button"
                    disabled={busy !== null}
                    onClick={() => void handleSetMonitorScale(pct)}
                    className={`rounded-lg border px-2 py-0.5 font-mono text-[10px] transition-colors disabled:opacity-50 ${
                      active
                        ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] font-semibold text-ink"
                        : "border-line bg-surface text-muted hover:text-ink"
                    }`}
                  >
                    {pct}%
                  </button>
                );
              })}
            </div>
          </div>
        ) : null}

        <p className="m-0 mt-2 text-[10.5px] leading-snug text-muted">
          По умолчанию на телефоне показываются виджеты. Перетащи окно браузера на 2-й монитор — телефон сам покажет видео, либо наведи на правый край экрана телефона, чтобы переключить <strong>Виджеты / Экран / Авто</strong>.
        </p>
      </section>

      {/* 3. Профили и живое мини-превью экрана */}
      <section className={cardSurface}>
        <div className="flex items-center justify-between gap-2">
          <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
            Профиль и превью
          </span>
          <button
            type="button"
            onClick={handleOpenStudio}
            className="rounded-full border border-line bg-panel px-2.5 py-0.5 text-[10.5px] text-ink hover:bg-[var(--color-hover)]"
          >
            Настроить макет →
          </button>
        </div>

        <div className="mt-2 flex flex-wrap gap-1.5">
          {config.profiles.map((p) => {
            const active = p.id === config.activeProfileId;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => handleSelectProfile(p.id)}
                className={`rounded-full border px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  active
                    ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-ink"
                    : "border-line bg-panel text-muted hover:text-ink"
                }`}
              >
                {p.name}
              </button>
            );
          })}
        </div>

        {/* Мини-превью экрана телефона */}
        <div className="mt-3 flex justify-center">
          <div
            onClick={handleOpenStudio}
            role="button"
            tabIndex={0}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") handleOpenStudio();
            }}
            title="Нажми, чтобы открыть конструктор"
            className="w-full cursor-pointer overflow-hidden rounded-[22px] border-2 border-white/15 p-2 shadow-lg transition-transform hover:scale-[1.01]"
            style={{
              background: profile.theme.bg,
              aspectRatio: orientSpec.aspect,
              maxWidth: profile.orientation === "portrait" ? "240px" : "100%",
            }}
          >
            <div
              className="grid size-full"
              style={{
                gridTemplateColumns: `repeat(${profile.cols}, minmax(0, 1fr))`,
                gridTemplateRows: `repeat(${profile.rows}, minmax(0, 1fr))`,
                gap: `${Math.max(4, Math.round(profile.theme.gap * 0.6))}px`,
              }}
            >
              {firstPage.widgets.map((w) => (
                <div
                  key={w.id}
                  className="overflow-hidden border border-white/[0.08] p-1.5"
                  style={{
                    gridColumn: `${w.col + 1} / span ${w.w}`,
                    gridRow: `${w.row + 1} / span ${w.h}`,
                    background: profile.theme.card,
                    borderRadius: `${Math.max(8, Math.round(profile.theme.radius * 0.65))}px`,
                  }}
                >
                  <PhoneWidgetPreview
                    widget={w}
                    theme={profile.theme}
                    telemetry={telemetry}
                    compact
                  />
                </div>
              ))}
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}
