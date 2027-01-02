import { useCallback, useEffect, useState } from "react";

import { api, desktop } from "@shared/api";
import type { PairedDeviceSummary, PhoneAvStatus } from "@shared/model/types";

export function PhoneAvBridgeCard({
  deviceId,
  deviceName,
  pairedDevices = [],
}: {
  deviceId: string | null;
  deviceName: string;
  pairedDevices?: PairedDeviceSummary[];
}) {
  const [av, setAv] = useState<PhoneAvStatus | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [lens, setLens] = useState<"back" | "front">("back");
  const [torch, setTorch] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const st = await api.phoneAvStatus();
      setAv(st);
    } catch {
      // ignore
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh, deviceId]);

  useEffect(() => {
    if (!desktop()) return;
    const intervalMs = av?.micActive ? 160 : 3000;
    const timer = window.setInterval(() => {
      void api.phoneAvStatus().then(setAv).catch(() => undefined);
    }, intervalMs);
    return () => window.clearInterval(timer);
  }, [av?.micActive]);

  useEffect(() => {
    if (!note) return;
    const id = window.setTimeout(() => setNote(null), 3200);
    return () => window.clearTimeout(id);
  }, [note]);

  const speakerDevices = av?.speakerDevices ?? [];
  const micDevices = av?.micDevices ?? [];
  const cameras = av?.cameras ?? [];

  const speakerOnHere = Boolean(deviceId && speakerDevices.some((d) => d.deviceId === deviceId));
  const micOnHere = Boolean(deviceId && micDevices.some((d) => d.deviceId === deviceId));
  const camHere = deviceId ? cameras.find((c) => c.deviceId === deviceId) ?? null : cameras[0] ?? null;
  const camOnHere = Boolean(camHere);

  const allSpeakersOn =
    pairedDevices.length > 1 &&
    pairedDevices.every((p) => speakerDevices.some((s) => s.deviceId === p.id));
  const allMicsOn =
    pairedDevices.length > 1 &&
    pairedDevices.every((p) => micDevices.some((m) => m.deviceId === p.id));

  const toggleSpeaker = async (targetId?: string) => {
    const id = targetId ?? deviceId ?? undefined;
    const isAll = id === "all";
    const shouldStop = isAll
      ? allSpeakersOn
      : Boolean(id && speakerDevices.some((d) => d.deviceId === id));
    setBusy(`speaker:${id ?? "cur"}`);
    setLocalError(null);
    try {
      const next = shouldStop
        ? await api.phoneAvStopSpeaker(id)
        : await api.phoneAvStartSpeaker(id, av?.speakerSourceId ?? null);
      setAv(next);
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : "Ошибка потока динамика");
    } finally {
      setBusy(null);
    }
  };

  const toggleMic = async (targetId?: string) => {
    const id = targetId ?? deviceId ?? undefined;
    const isAll = id === "all";
    const shouldStop = isAll
      ? allMicsOn
      : Boolean(id && micDevices.some((d) => d.deviceId === id));
    setBusy(`mic:${id ?? "cur"}`);
    setLocalError(null);
    try {
      const next = shouldStop
        ? await api.phoneAvStopMic(id)
        : await api.phoneAvStartMic(
            id,
            av?.virtualCableId ?? av?.micOutputId ?? null,
            av?.micGain ?? 1,
            av?.micMonitor ?? false,
          );
      setAv(next);
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : "Ошибка микрофона телефона");
    } finally {
      setBusy(null);
    }
  };

  const toggleCamera = async (overrideLens?: "back" | "front", overrideTorch?: boolean) => {
    setBusy("camera");
    setLocalError(null);
    const nextLens = overrideLens ?? (camHere?.lens === "front" ? "front" : lens);
    const nextTorch = nextLens === "front" ? false : (overrideTorch ?? (camHere?.torch ?? torch));
    setLens(nextLens);
    setTorch(nextTorch);
    try {
      const next =
        camOnHere && overrideLens === undefined && overrideTorch === undefined
          ? await api.phoneAvStopCamera(deviceId ?? undefined)
          : await api.phoneAvStartCamera(deviceId ?? undefined, nextLens, nextTorch, 15);
      setAv(next);
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : "Ошибка камеры телефона");
    } finally {
      setBusy(null);
    }
  };

  const handleInstallDriver = async (kind: "vbcable" | "hificable") => {
    setBusy(`install:${kind}`);
    setLocalError(null);
    try {
      const next = await api.phoneAvInstallVirtualCable(kind);
      setAv(next);
      setNote(
        kind === "vbcable"
          ? next.virtualMicCaptureId
            ? "VB-Cable установлен — виртуальный микрофон появился в Windows «Запись»"
            : "VB-Cable установлен (если устройство не появилось сразу, перезагрузи ПК)"
          : next.virtualSpeakerDedicated
            ? "Hi-Fi Cable установлен — виртуальный динамик появился в Windows «Воспроизведение»"
            : "Hi-Fi Cable установлен (если устройство не появилось сразу, перезагрузи ПК)",
      );
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : "Не удалось установить драйвер");
    } finally {
      setBusy(null);
    }
  };

  const handleSetWinDefault = async (winDeviceId: string, label: string, alsoSpeakerSource = false) => {
    setBusy(`default:${winDeviceId}`);
    setLocalError(null);
    try {
      let next = await api.phoneAvSetWindowsDefaultAudio(winDeviceId);
      if (alsoSpeakerSource) {
        next = await api.phoneAvSetSpeakerSource(winDeviceId);
      }
      setAv(next);
      setNote(label);
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : "Не удалось сменить устройство Windows");
    } finally {
      setBusy(null);
    }
  };

  const copyObsUrl = async () => {
    if (!camHere?.url) return;
    await api.writeText(camHere.url);
    setNote("MJPEG URL скопирован (для OBS Browser/Media Source)");
  };

  const errorText = localError ?? av?.error ?? null;
  const micPct = Math.round((av?.micLevel ?? 0) * 100);

  return (
    <section className="aw-widget rounded-[18px] border border-line bg-surface p-3">
      <div className="flex flex-wrap items-center justify-between gap-1.5">
        <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
          Камера, микрофон и динамики · {deviceName}
        </span>

        {pairedDevices.length > 1 ? (
          <div className="flex items-center gap-1">
            <button
              type="button"
              disabled={busy !== null}
              onClick={() => void toggleSpeaker("all")}
              title="Вывести звук ПК одновременно на все привязанные телефоны"
              className={`rounded-full border px-2 py-0.5 text-[9.5px] font-medium transition-colors ${
                allSpeakersOn
                  ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-ink"
                  : "border-line bg-panel text-muted hover:text-ink"
              }`}
            >
              {allSpeakersOn ? `🔊 Все (${speakerDevices.length})` : `🔊 На все (${pairedDevices.length})`}
            </button>
            <button
              type="button"
              disabled={busy !== null}
              onClick={() => void toggleMic("all")}
              title="Включить и смикшировать микрофоны всех привязанных телефонов одновременно"
              className={`rounded-full border px-2 py-0.5 text-[9.5px] font-medium transition-colors ${
                allMicsOn
                  ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-ink"
                  : "border-line bg-panel text-muted hover:text-ink"
              }`}
            >
              {allMicsOn ? `🎙 Все (${micDevices.length})` : `🎙 Все микро (${pairedDevices.length})`}
            </button>
          </div>
        ) : null}
      </div>

      {/* 3 главные кнопки выбранного телефона */}
      <div className="mt-2 grid grid-cols-3 gap-1.5">
        <button
          type="button"
          disabled={busy !== null}
          onClick={() => void toggleSpeaker()}
          className={`flex flex-col items-center justify-center gap-1 rounded-xl border px-2 py-2.5 text-[11px] font-medium transition-colors ${
            speakerOnHere
              ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-ink"
              : "border-line bg-raised text-ink hover:bg-[var(--color-hover)]"
          }`}
        >
          <span className="text-[14px]">🔊</span>
          <span>
            {speakerOnHere ? "Динамик вкл" : "Динамики"}
            {speakerDevices.length > 1 ? ` (${speakerDevices.length})` : ""}
          </span>
        </button>

        <button
          type="button"
          disabled={busy !== null}
          onClick={() => void toggleMic()}
          className={`flex flex-col items-center justify-center gap-1 rounded-xl border px-2 py-2.5 text-[11px] font-medium transition-colors ${
            micOnHere
              ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-ink"
              : "border-line bg-raised text-ink hover:bg-[var(--color-hover)]"
          }`}
        >
          <span className="text-[14px]">🎙</span>
          <span>
            {micOnHere ? "Микрофон вкл" : "Микрофон"}
            {micDevices.length > 1 ? ` (${micDevices.length})` : ""}
          </span>
        </button>

        <button
          type="button"
          disabled={busy !== null}
          onClick={() => void toggleCamera()}
          className={`flex flex-col items-center justify-center gap-1 rounded-xl border px-2 py-2.5 text-[11px] font-medium transition-colors ${
            camOnHere
              ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-ink"
              : "border-line bg-raised text-ink hover:bg-[var(--color-hover)]"
          }`}
        >
          <span className="text-[14px]">📷</span>
          <span>{camOnHere ? "Камера вкл" : "Камера"}</span>
        </button>
      </div>

      {/* Активные мульти-потоки по устройствам */}
      {speakerDevices.length > 0 || micDevices.length > 0 ? (
        <div className="mt-2 flex flex-wrap gap-1">
          {speakerDevices.map((d) => (
            <button
              key={`spk:${d.deviceId}`}
              type="button"
              onClick={() => void toggleSpeaker(d.deviceId)}
              title="Нажми, чтобы отключить динамик этого телефона"
              className="inline-flex items-center gap-1 rounded-full border border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_12%,transparent)] px-2 py-0.5 text-[10px] text-ink hover:brightness-110"
            >
              <span>🔊 {d.deviceName}</span>
              <span className="text-muted">×</span>
            </button>
          ))}
          {micDevices.map((d) => (
            <button
              key={`mic:${d.deviceId}`}
              type="button"
              onClick={() => void toggleMic(d.deviceId)}
              title="Нажми, чтобы отключить микрофон этого телефона"
              className="inline-flex items-center gap-1 rounded-full border border-[color-mix(in_srgb,var(--color-signal-2)_40%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal-2)_12%,transparent)] px-2 py-0.5 text-[10px] text-ink hover:brightness-110"
            >
              <span>
                🎙 {d.deviceName} · {Math.round(d.level * 100)}%
              </span>
              <span className="text-muted">×</span>
            </button>
          ))}
        </div>
      ) : null}

      {/* Виртуальные аудиоустройства Windows: Запись (микрофон) и Воспроизведение (динамики) */}
      <div className="mt-2.5 flex flex-col gap-2 rounded-xl border border-line/80 bg-panel p-2.5">
        {/* Блок 1: Устройство записи Windows (микрофон телефона) */}
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[10.5px] font-medium text-ink">
              Устройство записи Windows (микрофон)
            </span>
            {av?.virtualMicCaptureId ? (
              av.virtualMicIsDefault ? (
                <span className="rounded-full bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] px-2 py-px text-[9.5px] font-medium text-signal">
                  ✓ По умолчанию в «Запись»
                </span>
              ) : (
                <button
                  type="button"
                  disabled={busy !== null}
                  onClick={() =>
                    void handleSetWinDefault(
                      av.virtualMicCaptureId!,
                      "Виртуальный микрофон выбран по умолчанию в Windows «Запись»",
                    )
                  }
                  className="rounded-full border border-line bg-surface px-2 py-0.5 text-[9.5px] text-ink hover:bg-raised disabled:opacity-50"
                >
                  Сделать микрофоном Windows
                </button>
              )
            ) : null}
          </div>

          {av?.virtualMicCaptureId ? (
            <p className="m-0 text-[10px] text-muted">
              Звук с микрофонов телефонов идёт в{" "}
              <span className="font-mono text-ink">{av.virtualMicCaptureName}</span> — выбирай его
              в Windows «Запись», Discord, OBS или играх. Эха в наушниках нет.
            </p>
          ) : (
            <div className="flex flex-col gap-1.5">
              <p className="m-0 text-[10px] leading-snug text-muted">
                Windows требует виртуальный аудиодрайвер, чтобы телефон появился во вкладке «Запись»
                как настоящий микрофон (без воспроизведения в наушники ПК).
              </p>
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  disabled={busy !== null}
                  onClick={() => void handleInstallDriver("vbcable")}
                  className="rounded-lg border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1 text-[10.5px] font-semibold text-ink hover:brightness-110 disabled:opacity-50"
                >
                  {busy === "install:vbcable"
                    ? "Устанавливаю VB-Cable…"
                    : "Установить VB-Cable (вирт. микрофон)"}
                </button>
                <button
                  type="button"
                  disabled={busy !== null}
                  onClick={() => void handleInstallDriver("hificable")}
                  className="rounded-lg border border-line bg-surface px-2 py-1 text-[10px] text-muted hover:text-ink disabled:opacity-50"
                >
                  {busy === "install:hificable"
                    ? "Устанавливаю…"
                    : "+ Hi-Fi Cable (вирт. динамики)"}
                </button>
              </div>
            </div>
          )}
        </div>

        {/* Блок 2: Источник звука для динамиков телефонов (Воспроизведение Windows) */}
        <div className="flex flex-col gap-1.5 border-t border-line/60 pt-2">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[10.5px] font-medium text-ink">
              Звук на динамики телефонов
            </span>
            {av?.virtualSpeakerDedicated && av.virtualSpeakerRenderId ? (
              av.virtualSpeakerIsDefault ? (
                <span className="rounded-full bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] px-2 py-px text-[9.5px] font-medium text-signal">
                  ✓ Только на телефоны
                </span>
              ) : (
                <button
                  type="button"
                  disabled={busy !== null}
                  onClick={() =>
                    void handleSetWinDefault(
                      av.virtualSpeakerRenderId!,
                      "Звук Windows переведён на виртуальный выход телефонов (наушники ПК молчат)",
                      true,
                    )
                  }
                  className="rounded-full border border-line bg-surface px-2 py-0.5 text-[9.5px] text-ink hover:bg-raised disabled:opacity-50"
                >
                  Вывод Windows только сюда
                </button>
              )
            ) : av?.virtualMicCaptureId ? (
              <button
                type="button"
                disabled={busy !== null}
                onClick={() => void handleInstallDriver("hificable")}
                className="rounded-full border border-line bg-surface px-2 py-0.5 text-[9.5px] text-muted hover:text-ink disabled:opacity-50"
              >
                {busy === "install:hificable" ? "Ставлю…" : "+ Отдельный вирт. динамик"}
              </button>
            ) : null}
          </div>

          <select
            value={av?.speakerSourceId ?? ""}
            onChange={(e) => {
              const val = e.target.value || null;
              void api.phoneAvSetSpeakerSource(val).then(setAv);
            }}
            className="w-full rounded-lg border border-line bg-surface px-2 py-1 text-[10.5px] text-ink outline-none"
          >
            <option value="">Весь звук ПК (наушники + динамики телефонов)</option>
            {(av?.outputDevices ?? []).map((d) => (
              <option key={d.id} value={d.id}>
                {d.isVirtualCable ? `★ ${d.name} (вирт. выход)` : d.name}
              </option>
            ))}
          </select>
        </div>

        {/* Блок 3: Уровень, усиление и опциональный мониторинг (по умолчанию ВЫКЛ!) */}
        {av?.micActive ? (
          <div className="flex flex-col gap-1.5 border-t border-line/60 pt-2">
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
              <div
                className="h-full rounded-full transition-[width] duration-75"
                style={{ width: `${micPct}%`, background: "var(--color-signal)" }}
              />
            </div>
            <div className="flex items-center gap-2 text-[10px] text-muted">
              <span>Усиление</span>
              <input
                type="range"
                min={20}
                max={200}
                value={Math.round((av.micGain ?? 1) * 100)}
                onChange={(e) => {
                  const g = Number(e.target.value) / 100;
                  void api.phoneAvSetMicGain(g).then(setAv);
                }}
                className="flex-1 accent-[var(--color-signal)]"
              />
              <span className="w-8 text-right font-mono text-ink">
                {Math.round((av.micGain ?? 1) * 100)}%
              </span>
            </div>
            <label className="flex cursor-pointer items-center gap-1.5 text-[10px] text-muted select-none">
              <input
                type="checkbox"
                checked={Boolean(av.micMonitor)}
                onChange={(e) => {
                  void api.phoneAvSetMicMonitor(e.target.checked).then(setAv);
                }}
                className="accent-[var(--color-signal)]"
              />
              <span>Прослушивать микрофон в наушниках ПК (мониторинг)</span>
            </label>
          </div>
        ) : null}
      </div>

      {/* Живое превью камеры телефона */}
      {camOnHere && camHere?.url ? (
        <div className="mt-2.5 overflow-hidden rounded-xl border border-line bg-black">
          <img
            src={camHere.url}
            alt="Камера телефона"
            className="max-h-[240px] w-full object-contain"
          />
          <div className="flex flex-wrap items-center justify-between gap-1.5 border-t border-line bg-panel px-2.5 py-1.5">
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={() => void toggleCamera(camHere.lens === "back" ? "front" : "back", false)}
                className="rounded-lg border border-line bg-surface px-2 py-0.5 text-[10.5px] text-ink hover:bg-raised"
              >
                {camHere.lens === "back" ? "Фронтальная" : "Основная"}
              </button>
              {camHere.lens === "back" ? (
                <button
                  type="button"
                  onClick={() => void toggleCamera("back", !camHere.torch)}
                  className={`rounded-lg border px-2 py-0.5 text-[10.5px] ${
                    camHere.torch
                      ? "border-[color-mix(in_srgb,var(--color-signal)_50%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-ink"
                      : "border-line bg-surface text-muted hover:text-ink"
                  }`}
                >
                  Фонарик
                </button>
              ) : null}
            </div>
            <button
              type="button"
              onClick={() => void copyObsUrl()}
              className="rounded-lg border border-line bg-surface px-2 py-0.5 text-[10.5px] text-muted hover:text-ink"
            >
              URL для OBS
            </button>
          </div>
        </div>
      ) : null}

      {note ? <p className="m-0 mt-2 text-[10.5px] text-signal">{note}</p> : null}
      {errorText ? <p className="m-0 mt-2 text-[10.5px] text-warn-soft">{errorText}</p> : null}
    </section>
  );
}
