import { useState, type CSSProperties } from "react";

function rangeFill(value: number, min: number, max: number): CSSProperties {
  const pct = max > min ? Math.max(0, Math.min(100, ((value - min) / (max - min)) * 100)) : 0;
  return { "--fill": `${pct}%` } as CSSProperties;
}

import type {
  RgbConfig,
  RgbEffectKind,
  RgbEffectParams,
  RgbFrameEvent,
  RgbLiveSnapshot,
  RgbPlacement,
  RgbTempSource,
  WledEndpoint,
} from "@shared/model/types";
import { RgbCanvasStage } from "./canvas-stage";
import {
  EFFECT_CATALOG,
  PALETTE_PRESETS,
  SOLID_COLOR_PRESETS,
  hexToRgb,
  rgbToHex,
} from "./model";

type Props = {
  live: RgbLiveSnapshot;
  frame: RgbFrameEvent | null;
  installingOpenRgb: boolean;
  onSaveConfig: (next: RgbConfig, immediate?: boolean) => void;
  onSetMaster: (enabled: boolean) => void;
  onRescan: () => void;
  onLaunchOpenRgb: () => void;
  onInstallOpenRgb: () => void;
};

type TabId = "effects" | "devices";

export function RgbView({
  live,
  frame,
  installingOpenRgb,
  onSaveConfig,
  onSetMaster,
  onRescan,
  onLaunchOpenRgb,
  onInstallOpenRgb,
}: Props) {
  const [tab, setTab] = useState<TabId>("effects");
  const [selectedDeviceId, setSelectedDeviceId] = useState<string | null>(null);
  const [wledName, setWledName] = useState("Лента за монитором");
  const [wledHost, setWledHost] = useState("");
  const [wledPort, setWledPort] = useState("21324");
  const [wledCount, setWledCount] = useState("60");

  const cfg = live.config;
  const fx = cfg.activeEffect;

  const patchConfig = (patch: Partial<RgbConfig>, immediate = false) => {
    onSaveConfig({ ...cfg, ...patch }, immediate);
  };

  const patchEffect = (patch: Partial<RgbEffectParams>, immediate = false) => {
    patchConfig({ activeEffect: { ...fx, ...patch } }, immediate);
  };

  const updatePlacement = (deviceId: string, patch: Partial<RgbPlacement>) => {
    const prev = cfg.placements[deviceId];
    if (!prev) return;
    patchConfig({
      placements: {
        ...cfg.placements,
        [deviceId]: { ...prev, ...patch },
      },
    });
  };

  const addWled = () => {
    const host = wledHost.trim();
    if (!host) return;
    const ep: WledEndpoint = {
      id: `wled-${Date.now().toString(36)}`,
      name: wledName.trim() || `WLED ${host}`,
      host,
      port: Math.max(1, Math.min(65535, Number.parseInt(wledPort, 10) || 21324)),
      ledCount: Math.max(1, Math.min(1500, Number.parseInt(wledCount, 10) || 60)),
      enabled: true,
    };
    patchConfig({ wled: [...cfg.wled, ep] }, true);
    setWledHost("");
  };

  const removeWled = (id: string) => {
    patchConfig({ wled: cfg.wled.filter((w) => w.id !== id) }, true);
  };

  const openRgbCount = live.devices.filter((d) => d.transport === "openrgb").length;
  const totalLeds = live.devices.reduce((sum, d) => sum + d.leds.length, 0);

  return (
    <div className="flex h-full min-h-0 flex-col gap-2.5 overflow-y-auto px-0.5 pt-0.5 pb-1 text-ink">
      {/* Шапка управления */}
      <div className="aw-widget flex flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => onSetMaster(!cfg.masterEnabled)}
              aria-pressed={cfg.masterEnabled}
              className="inline-flex items-center gap-2 rounded-full border px-3 py-1 text-[11px] font-medium transition-colors"
              style={
                cfg.masterEnabled
                  ? {
                      borderColor: "color-mix(in srgb, var(--color-signal) 45%, var(--color-line))",
                      background: "color-mix(in srgb, var(--color-signal) 14%, var(--color-raised))",
                      color: "var(--color-ink)",
                    }
                  : {
                      borderColor: "var(--color-line)",
                      background: "var(--color-panel)",
                      color: "var(--color-muted)",
                    }
              }
            >
              <span
                className="size-1.5 rounded-full"
                style={
                  cfg.masterEnabled
                    ? {
                        background: "var(--color-signal)",
                        boxShadow: "0 0 6px var(--color-signal)",
                      }
                    : { background: "var(--color-faint)" }
                }
              />
              {cfg.masterEnabled ? "Подсветка вкл" : "Выключено"}
            </button>

            <span className="rounded-full border border-line bg-raised px-2.5 py-0.5 font-mono text-[10px] text-muted tabular-nums">
              {live.openrgbConnected
                ? `OpenRGB · ${openRgbCount} устр.`
                : live.openrgbStarting
                  ? "Подключение OpenRGB…"
                  : cfg.virtualRig
                    ? `Стенд · ${live.devices.length} устр.`
                    : "Нет контроллеров"}
              {totalLeds > 0 ? ` · ${totalLeds} LED` : ""}
            </span>
          </div>

          <div className="flex items-center gap-1.5">
            {!live.openrgbConnected && !live.openrgbExeFound ? (
              <button
                type="button"
                disabled={installingOpenRgb}
                onClick={onInstallOpenRgb}
                className="rounded-xl border px-2.5 py-1 text-[11px] font-medium transition-colors"
                style={{
                  borderColor: "color-mix(in srgb, var(--color-signal-2) 45%, var(--color-line))",
                  background: "color-mix(in srgb, var(--color-signal-2) 14%, var(--color-raised))",
                  color: "var(--color-signal-2)",
                }}
              >
                {installingOpenRgb ? "Установка OpenRGB…" : "Установить OpenRGB"}
              </button>
            ) : null}
            {!live.openrgbConnected && live.openrgbExeFound ? (
              <button
                type="button"
                disabled={Boolean(live.openrgbStarting)}
                onClick={onLaunchOpenRgb}
                className="flex items-center gap-1.5 rounded-xl border px-2.5 py-1 text-[11px] font-medium transition-colors"
                style={{
                  borderColor: "color-mix(in srgb, var(--color-signal-2) 45%, var(--color-line))",
                  background: "color-mix(in srgb, var(--color-signal-2) 14%, var(--color-raised))",
                  color: "var(--color-signal-2)",
                }}
              >
                {live.openrgbStarting ? (
                  <span
                    className="inline-block size-2.5 animate-spin rounded-full border-2 border-t-transparent"
                    style={{ borderColor: "var(--color-signal-2)", borderTopColor: "transparent" }}
                  />
                ) : null}
                {live.openrgbStarting ? "Запуск OpenRGB…" : "Запустить OpenRGB"}
              </button>
            ) : null}
            <button
              type="button"
              onClick={onRescan}
              className="rounded-xl border border-line bg-raised px-2.5 py-1 text-[11px] text-muted transition-colors enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
            >
              Сканировать
            </button>
          </div>
        </div>

        <label className="aw-subcard flex w-full items-center gap-2.5 rounded-xl border border-line/70 bg-raised px-2.5 py-1.5">
          <span className="shrink-0 text-[10px] font-semibold uppercase tracking-[0.06em] text-faint">
            Яркость
          </span>
          <input
            type="range"
            min={0}
            max={100}
            step={1}
            value={cfg.masterBrightness}
            style={rangeFill(cfg.masterBrightness, 0, 100)}
            onChange={(e) => patchConfig({ masterBrightness: Number(e.target.value) })}
            className="flex-1"
          />
          <span className="w-9 text-right font-mono text-[11.5px] font-semibold tabular-nums text-ink">
            {cfg.masterBrightness}%
          </span>
        </label>
      </div>

      {/* Предупреждение о конфликтующем RGB-софте */}
      {live.conflicts.length > 0 ? (
        <div className="rounded-2xl border border-[color-mix(in_srgb,var(--color-mid)_38%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-mid)_10%,var(--color-surface))] px-3 py-2 text-[11px] text-mid">
          <span className="font-medium">Обнаружен конфликтующий RGB-софт: </span>
          {live.conflicts.map((c) => c.name).join(", ")}. Он может перехватывать управление
          контроллерами у OpenRGB.
        </div>
      ) : null}

      {/* Интерактивный 2D-холст SignalRGB */}
      <RgbCanvasStage
        config={cfg}
        devices={live.devices}
        frame={frame}
        telemetryTempC={live.telemetryTempC}
        selectedId={selectedDeviceId}
        onSelect={setSelectedDeviceId}
        onUpdatePlacement={updatePlacement}
      />

      {/* Вкладки «Эффекты» / «Устройства» */}
      <div className="grid grid-cols-2 gap-1 rounded-2xl border border-line bg-surface p-1">
        {(
          [
            { id: "effects", label: `Эффекты (${EFFECT_CATALOG.length})` },
            { id: "devices", label: `Устройства (${live.devices.length})` },
          ] as const
        ).map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setTab(item.id)}
            aria-selected={tab === item.id}
            className={`rounded-xl px-3 py-1.5 text-[11.5px] font-medium transition-colors ${
              tab === item.id
                ? "bg-raised text-ink"
                : "text-muted enabled:hover:bg-[var(--color-hover)]"
            }`}
          >
            {item.label}
          </button>
        ))}
      </div>

      {tab === "effects" ? (
        <div className="flex flex-col gap-2.5">
          {/* Карточки эффектов */}
          <div className="grid grid-cols-2 gap-2">
            {EFFECT_CATALOG.map((item) => {
              const active = fx.kind === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => patchEffect({ kind: item.id as RgbEffectKind }, true)}
                  className="aw-widget flex items-center gap-2.5 rounded-[16px] border p-2.5 text-left transition-colors"
                  style={
                    active
                      ? {
                          borderColor: "color-mix(in srgb, var(--color-signal) 50%, var(--color-line))",
                          background: "color-mix(in srgb, var(--color-signal) 10%, var(--color-surface))",
                        }
                      : undefined
                  }
                >
                  <span
                    aria-hidden="true"
                    style={{ background: item.previewGradient }}
                    className="size-8 shrink-0 rounded-xl border border-white/15"
                  />
                  <span className="min-w-0">
                    <span className="block truncate text-[12px] font-medium text-ink">
                      {item.label}
                    </span>
                    <span className="block truncate text-[10px] text-faint">{item.subtitle}</span>
                  </span>
                </button>
              );
            })}
          </div>

          {/* Параметры активного эффекта */}
          <div className="aw-widget flex flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3 text-[11px]">
            <div className="flex items-center justify-between">
              <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
                Параметры эффекта
              </span>
              {fx.kind === "thermal_pulse" ? (
                <span className="text-[10px] tabular-nums text-muted">
                  {live.telemetryTempC != null ? `${Math.round(live.telemetryTempC)}°C` : "—"} ·{" "}
                  {Math.round(live.telemetryLoadPct)}%
                </span>
              ) : null}
            </div>

            <div className="grid grid-cols-2 gap-3">
              <label className="flex flex-col gap-1">
                <span className="flex justify-between text-[10px] text-muted">
                  <span>Скорость</span>
                  <span className="tabular-nums text-ink">{fx.speed.toFixed(1)}×</span>
                </span>
                <input
                  type="range"
                  min={0.2}
                  max={4}
                  step={0.1}
                  value={fx.speed}
                  style={rangeFill(fx.speed, 0.2, 4)}
                  onChange={(e) => patchEffect({ speed: Number(e.target.value) })}
                  className="h-1.5 w-full accent-current"
                />
              </label>

              <label className="flex flex-col gap-1">
                <span className="flex justify-between text-[10px] text-muted">
                  <span>Масштаб</span>
                  <span className="tabular-nums text-ink">{fx.scale.toFixed(1)}×</span>
                </span>
                <input
                  type="range"
                  min={0.3}
                  max={3}
                  step={0.1}
                  value={fx.scale}
                  style={rangeFill(fx.scale, 0.3, 3)}
                  onChange={(e) => patchEffect({ scale: Number(e.target.value) })}
                  className="h-1.5 w-full accent-current"
                />
              </label>
            </div>

            {fx.kind === "rainbow_wave" || fx.kind === "gradient_static" ? (
              <label className="flex flex-col gap-1">
                <span className="flex justify-between text-[10px] text-muted">
                  <span>Угол волны</span>
                  <span className="tabular-nums text-ink">{Math.round(fx.angleDeg)}°</span>
                </span>
                <input
                  type="range"
                  min={0}
                  max={360}
                  step={5}
                  value={fx.angleDeg}
                  style={rangeFill(fx.angleDeg, 0, 360)}
                  onChange={(e) => patchEffect({ angleDeg: Number(e.target.value) })}
                  className="h-1.5 w-full accent-current"
                />
              </label>
            ) : null}

            {fx.kind === "thermal_pulse" ? (
              <div className="flex items-center justify-between gap-2">
                <span className="text-[10px] text-muted">Источник температуры</span>
                <div className="flex gap-1">
                  {(
                    [
                      { id: "max", label: "Макс" },
                      { id: "cpu", label: "CPU" },
                      { id: "gpu", label: "GPU" },
                    ] as { id: RgbTempSource; label: string }[]
                  ).map((s) => (
                    <button
                      key={s.id}
                      type="button"
                      onClick={() => patchEffect({ tempSource: s.id }, true)}
                      className={`rounded-md border px-2 py-0.5 text-[10px] ${
                        fx.tempSource === s.id
                          ? "border-ink/40 bg-[var(--color-hover-strong)] text-ink"
                          : "border-line bg-panel text-muted"
                      }`}
                    >
                      {s.label}
                    </button>
                  ))}
                </div>
              </div>
            ) : null}

            {fx.kind === "screen_ambilight" ? (
              <div className="grid grid-cols-2 gap-3">
                <label className="flex flex-col gap-1">
                  <span className="flex justify-between text-[10px] text-muted">
                    <span>Насыщенность</span>
                    <span className="tabular-nums text-ink">
                      {Math.round(fx.saturationBoost * 100)}%
                    </span>
                  </span>
                  <input
                    type="range"
                    min={0.6}
                    max={2.2}
                    step={0.1}
                    value={fx.saturationBoost}
                    style={rangeFill(fx.saturationBoost, 0.6, 2.2)}
                    onChange={(e) => patchEffect({ saturationBoost: Number(e.target.value) })}
                    className="h-1.5 w-full accent-current"
                  />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="flex justify-between text-[10px] text-muted">
                    <span>Сглаживание</span>
                    <span className="tabular-nums text-ink">
                      {Math.round(fx.smoothing * 100)}%
                    </span>
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={0.9}
                    step={0.05}
                    value={fx.smoothing}
                    style={rangeFill(fx.smoothing, 0, 0.9)}
                    onChange={(e) => patchEffect({ smoothing: Number(e.target.value) })}
                    className="h-1.5 w-full accent-current"
                  />
                </label>
              </div>
            ) : null}

            {fx.kind === "solid_color" ? (
              <div className="flex flex-col gap-2 pt-1">
                <div className="flex flex-wrap items-center gap-1.5">
                  {SOLID_COLOR_PRESETS.map((preset) => (
                    <button
                      key={preset.label}
                      type="button"
                      onClick={() => patchEffect({ primaryColor: preset.color }, true)}
                      className="flex items-center gap-1.5 rounded-full border border-line bg-panel px-2 py-0.5 text-[10px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                    >
                      <span
                        aria-hidden="true"
                        style={{ backgroundColor: rgbToHex(preset.color) }}
                        className="h-2.5 w-2.5 rounded-full border border-white/25"
                      />
                      {preset.label}
                    </button>
                  ))}
                </div>
                <label className="flex items-center justify-between gap-2 rounded-lg border border-line bg-panel px-2.5 py-1.5">
                  <span className="text-[11px] text-muted">Цвет подсветки</span>
                  <input
                    type="color"
                    value={rgbToHex(fx.primaryColor)}
                    onChange={(e) => patchEffect({ primaryColor: hexToRgb(e.target.value) }, true)}
                    className="h-6 w-9 cursor-pointer border-0 bg-transparent p-0"
                  />
                </label>
              </div>
            ) : null}

            {fx.kind === "aurora_plasma" ||
            fx.kind === "meteor_rain" ||
            fx.kind === "gradient_static" ? (
              <div className="flex flex-col gap-2 pt-1">
                <div className="flex flex-wrap items-center gap-1.5">
                  {PALETTE_PRESETS.map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() =>
                        patchEffect(
                          {
                            primaryColor: preset.colors[0],
                            secondaryColor: preset.colors[1],
                            accentColor: preset.colors[2],
                          },
                          true,
                        )
                      }
                      className="flex items-center gap-1.5 rounded-full border border-line bg-panel px-2 py-0.5 text-[10px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                    >
                      <span
                        aria-hidden="true"
                        style={{
                          background: `linear-gradient(90deg, ${rgbToHex(preset.colors[0])}, ${rgbToHex(preset.colors[1])})`,
                        }}
                        className="h-2.5 w-2.5 rounded-full"
                      />
                      {preset.label}
                    </button>
                  ))}
                </div>

                <div className="grid grid-cols-3 gap-2">
                  {(
                    [
                      { key: "primaryColor", label: "Цвет 1" },
                      { key: "secondaryColor", label: "Цвет 2" },
                      { key: "accentColor", label: "Акцент" },
                    ] as const
                  ).map((slot) => (
                    <label
                      key={slot.key}
                      className="flex items-center justify-between gap-2 rounded-lg border border-line bg-panel px-2 py-1"
                    >
                      <span className="text-[10px] text-muted">{slot.label}</span>
                      <input
                        type="color"
                        value={rgbToHex(fx[slot.key])}
                        onChange={(e) =>
                          patchEffect({ [slot.key]: hexToRgb(e.target.value) }, true)
                        }
                        className="h-5 w-7 cursor-pointer border-0 bg-transparent p-0"
                      />
                    </label>
                  ))}
                </div>
              </div>
            ) : null}
          </div>
        </div>
      ) : (
        <div className="flex flex-col gap-2.5 text-[11px]">
          {/* OpenRGB и общие опции */}
          <div className="aw-widget flex flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3">
            <div className="flex items-center justify-between gap-2">
              <div className="min-w-0">
                <div className="text-[12px] font-medium text-ink">OpenRGB SDK (материнка, ОЗУ, GPU, кулеры)</div>
                <div className="text-[10px] text-faint">
                  {live.openrgbConnected
                    ? `Подключено (протокол v${live.openrgbVersion ?? 1})`
                    : live.openrgbStarting
                      ? "Запуск сервера OpenRGB и поиск контроллеров…"
                      : !live.openrgbExeFound
                        ? "OpenRGB не установлен — нажмите «Установить OpenRGB» для управления железом ПК"
                        : live.openrgbError ?? "Запустите OpenRGB с активным SDK Server (порт 6742)"}
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                {!live.openrgbExeFound ? (
                  <button
                    type="button"
                    disabled={installingOpenRgb}
                    onClick={onInstallOpenRgb}
                    className="rounded-xl border px-2 py-1 text-[10px] font-medium"
                    style={{
                      borderColor: "color-mix(in srgb, var(--color-signal-2) 45%, var(--color-line))",
                      background: "color-mix(in srgb, var(--color-signal-2) 14%, var(--color-raised))",
                      color: "var(--color-signal-2)",
                    }}
                  >
                    {installingOpenRgb ? "Установка…" : "Установить OpenRGB"}
                  </button>
                ) : !live.openrgbConnected ? (
                  <button
                    type="button"
                    disabled={Boolean(live.openrgbStarting)}
                    onClick={onLaunchOpenRgb}
                    className="flex items-center gap-1 rounded-xl border px-2 py-1 text-[10px]"
                    style={{
                      borderColor: "color-mix(in srgb, var(--color-signal-2) 45%, var(--color-line))",
                      background: "color-mix(in srgb, var(--color-signal-2) 14%, var(--color-raised))",
                      color: "var(--color-signal-2)",
                    }}
                  >
                    {live.openrgbStarting ? (
                      <span
                        className="inline-block size-2 animate-spin rounded-full border border-t-transparent"
                        style={{ borderColor: "var(--color-signal-2)", borderTopColor: "transparent" }}
                      />
                    ) : null}
                    {live.openrgbStarting ? "Запуск…" : "Запустить"}
                  </button>
                ) : null}
                <button
                  type="button"
                  onClick={() =>
                    patchConfig(
                      { openrgb: { ...cfg.openrgb, enabled: !cfg.openrgb.enabled } },
                      true,
                    )
                  }
                  className="rounded-xl border px-2.5 py-1 text-[10px] font-medium transition-colors"
                  style={
                    cfg.openrgb.enabled
                      ? {
                          borderColor: "color-mix(in srgb, var(--color-signal) 45%, var(--color-line))",
                          background: "color-mix(in srgb, var(--color-signal) 14%, var(--color-raised))",
                          color: "var(--color-signal)",
                        }
                      : {
                          borderColor: "var(--color-line)",
                          background: "var(--color-panel)",
                          color: "var(--color-faint)",
                        }
                  }
                >
                  {cfg.openrgb.enabled ? "Вкл" : "Выкл"}
                </button>
              </div>
            </div>

            <div className="grid grid-cols-[1fr_92px] gap-2">
              <input
                type="text"
                value={cfg.openrgb.host}
                onChange={(e) =>
                  patchConfig({ openrgb: { ...cfg.openrgb, host: e.target.value } })
                }
                placeholder="127.0.0.1"
                className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-ink outline-none focus:border-ink/40"
              />
              <input
                type="number"
                value={cfg.openrgb.port}
                onChange={(e) =>
                  patchConfig({
                    openrgb: {
                      ...cfg.openrgb,
                      port: Math.max(1, Math.min(65535, Number(e.target.value) || 6742)),
                    },
                  })
                }
                className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] tabular-nums text-ink outline-none focus:border-ink/40"
              />
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line pt-2">
              <label className="flex cursor-pointer items-center gap-2 text-[11px] text-muted">
                <input
                  type="checkbox"
                  checked={cfg.openrgb.autoLaunch ?? true}
                  onChange={(e) =>
                    patchConfig(
                      { openrgb: { ...cfg.openrgb, autoLaunch: e.target.checked } },
                      true,
                    )
                  }
                />
                Автозапуск OpenRGB при старте Lumen
              </label>
              <label className="flex cursor-pointer items-center gap-2 text-[11px] text-muted">
                <input
                  type="checkbox"
                  checked={cfg.virtualRig}
                  onChange={(e) => patchConfig({ virtualRig: e.target.checked }, true)}
                />
                Виртуальный стенд ПК (демо-устройства на холсте)
              </label>
              <label className="flex cursor-pointer items-center gap-2 text-[11px] text-muted">
                <input
                  type="checkbox"
                  checked={cfg.blackoutOnExit}
                  onChange={(e) => patchConfig({ blackoutOnExit: e.target.checked }, true)}
                />
                Гасить диоды при выходе из Lumen
              </label>
            </div>
          </div>

          {/* Сетевые контроллеры WLED (ESP32) */}
          <div className="aw-widget flex flex-col gap-2 rounded-[18px] border border-line bg-surface p-3">
            <div className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
              WLED (ESP32 / ARGB-ленты по Wi-Fi)
            </div>
            <div className="grid grid-cols-2 gap-1.5">
              <input
                type="text"
                value={wledName}
                onChange={(e) => setWledName(e.target.value)}
                placeholder="Название ленты"
                className="rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-ink outline-none focus:border-ink/40"
              />
              <input
                type="text"
                value={wledHost}
                onChange={(e) => setWledHost(e.target.value)}
                placeholder="IP (напр. 192.168.1.42)"
                className="rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-ink outline-none focus:border-ink/40"
              />
              <input
                type="number"
                value={wledCount}
                onChange={(e) => setWledCount(e.target.value)}
                placeholder="LED (60)"
                className="rounded-lg border border-line bg-panel px-2 py-1 text-[11px] tabular-nums text-ink outline-none focus:border-ink/40"
              />
              <div className="flex gap-1.5">
                <input
                  type="number"
                  value={wledPort}
                  onChange={(e) => setWledPort(e.target.value)}
                  placeholder="21324"
                  className="w-20 rounded-lg border border-line bg-panel px-2 py-1 text-[11px] tabular-nums text-ink outline-none focus:border-ink/40"
                />
                <button
                  type="button"
                  onClick={addWled}
                  disabled={!wledHost.trim()}
                  className="flex-1 rounded-lg border border-line bg-panel px-2 py-1 text-[11px] font-medium text-ink enabled:hover:bg-[var(--color-hover)]"
                >
                  + Добавить
                </button>
              </div>
            </div>

            {cfg.wled.length > 0 ? (
              <div className="flex flex-col gap-1 pt-1">
                {cfg.wled.map((w) => (
                  <div
                    key={w.id}
                    className="flex items-center justify-between rounded-lg border border-line bg-panel px-2.5 py-1.5"
                  >
                    <div className="min-w-0">
                      <div className="truncate font-medium text-ink">{w.name}</div>
                      <div className="text-[10px] text-faint">
                        {w.host}:{w.port} · {w.ledCount} LED
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => removeWled(w.id)}
                      className="rounded-lg border border-line px-2 py-0.5 text-[10px] text-muted enabled:hover:text-warn-soft"
                    >
                      Удалить
                    </button>
                  </div>
                ))}
              </div>
            ) : null}
          </div>

          {/* Список активных устройств */}
          <div className="aw-widget flex flex-col gap-2 rounded-[18px] border border-line bg-surface p-3">
            <div className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
              Устройства на холсте
            </div>
            {live.devices.length === 0 ? (
              <div className="text-[11px] text-faint">
                Нет подключённых устройств. Запустите OpenRGB, добавьте WLED или включите
                виртуальный стенд.
              </div>
            ) : (
              live.devices.map((dev) => {
                const pl = cfg.placements[dev.id];
                const resizableZones = (dev.zones ?? []).filter(
                  (z) => z.ledsMax > z.ledsMin && z.ledsMax > 1,
                );
                return (
                  <div
                    key={dev.id}
                    className={`flex flex-col gap-1.5 rounded-lg border px-2.5 py-1.5 ${
                      selectedDeviceId === dev.id
                        ? "border-ink/40 bg-[var(--color-hover-strong)]"
                        : "border-line bg-panel hover:bg-[var(--color-hover)]"
                    }`}
                  >
                    <div
                      onClick={() => setSelectedDeviceId(dev.id)}
                      className="flex cursor-pointer items-center justify-between gap-2"
                    >
                      <div className="min-w-0">
                        <div className="truncate font-medium text-ink">{dev.name}</div>
                        <div className="text-[10px] text-faint">
                          {dev.vendor} · {dev.leds.length} LED · {dev.transport}
                          {!dev.hasDirectMode ? " · без Direct" : ""}
                        </div>
                      </div>
                      {pl ? (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            updatePlacement(dev.id, { enabled: !pl.enabled });
                          }}
                          className="rounded-lg border px-2 py-0.5 text-[10px] font-medium transition-colors"
                          style={
                            pl.enabled
                              ? {
                                  borderColor: "color-mix(in srgb, var(--color-signal) 45%, var(--color-line))",
                                  background: "color-mix(in srgb, var(--color-signal) 14%, var(--color-raised))",
                                  color: "var(--color-signal)",
                                }
                              : {
                                  borderColor: "var(--color-line)",
                                  background: "var(--color-surface)",
                                  color: "var(--color-faint)",
                                }
                          }
                        >
                          {pl.enabled ? "Вкл" : "Выкл"}
                        </button>
                      ) : null}
                    </div>

                    {resizableZones.length > 0 ? (
                      <div className="flex flex-wrap gap-1.5 border-t border-line/60 pt-1.5">
                        {resizableZones.map((z) => {
                          const key = `${dev.name}::${z.name}`;
                          const val = cfg.openrgb.zoneSizes?.[key] ?? z.ledsCount;
                          return (
                            <label
                              key={key}
                              className="flex items-center gap-1 rounded border border-line bg-surface px-1.5 py-0.5 text-[10px] text-muted"
                            >
                              <span>{z.name}</span>
                              <input
                                type="number"
                                min={z.ledsMin}
                                max={z.ledsMax}
                                value={val}
                                onChange={(e) => {
                                  const nextVal = Math.max(
                                    z.ledsMin,
                                    Math.min(z.ledsMax, Number(e.target.value) || z.ledsMin),
                                  );
                                  patchConfig({
                                    openrgb: {
                                      ...cfg.openrgb,
                                      zoneSizes: {
                                        ...(cfg.openrgb.zoneSizes ?? {}),
                                        [key]: nextVal,
                                      },
                                    },
                                  });
                                }}
                                className="w-12 rounded bg-panel px-1 py-0.5 text-right text-[10px] tabular-nums text-ink outline-none"
                              />
                              <span className="text-faint">LED</span>
                            </label>
                          );
                        })}
                      </div>
                    ) : null}
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}
    </div>
  );
}
