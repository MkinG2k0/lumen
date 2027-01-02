import { useRef, useState, type ChangeEvent } from "react";

import type {
  AmbilightColorConfig,
  AmbilightConfig,
  AmbilightFrameEvent,
  AmbilightLayoutConfig,
  AmbilightLiveSnapshot,
  AmbilightMode,
  AmbilightPortInfo,
  ColorOrder,
  MoodEffect,
  StartCorner,
} from "@shared/model/types";
import { AmbilightPreview } from "./preview";

type Props = {
  live: AmbilightLiveSnapshot;
  frame: AmbilightFrameEvent | null;
  ports: AmbilightPortInfo[];
  importing: boolean;
  stoppingConflict: boolean;
  onSaveConfig: (next: AmbilightConfig, immediate?: boolean) => void;
  onSetEnabled: (enabled: boolean) => void;
  onRefreshPorts: () => void;
  onImportRambibox: (json?: string) => void;
  onStopConflict: () => void;
};

type TabId = "modes" | "layout" | "colors";

const BAUD_RATES = [115200, 230400, 250000, 500000, 1000000];
const COLOR_ORDERS: ColorOrder[] = ["RGB", "GRB", "BGR", "RBG", "GBR", "BRG"];

const STATIC_PRESETS: [number, number, number][] = [
  [0, 255, 0],
  [255, 130, 40],
  [0, 229, 255],
  [168, 85, 247],
  [244, 63, 94],
  [255, 236, 200],
  [255, 255, 255],
  [59, 130, 246],
];

const MOOD_EFFECTS: { id: MoodEffect; label: string }[] = [
  { id: "color_cycle", label: "Плавный цикл" },
  { id: "breathing", label: "Дыхание" },
  { id: "rainbow_wave", label: "Радужная волна" },
  { id: "warm_fire", label: "Тёплый огонь" },
  { id: "ocean_calm", label: "Спокойный океан" },
];

const CORNERS: { id: StartCorner; label: string }[] = [
  { id: "bottom_right", label: "Низ справа" },
  { id: "bottom_left", label: "Низ слева" },
  { id: "top_right", label: "Верх справа" },
  { id: "top_left", label: "Верх слева" },
];

function rgbToHex(rgb: [number, number, number]): string {
  return (
    "#" +
    rgb
      .map((c) => Math.max(0, Math.min(255, Math.round(c))).toString(16).padStart(2, "0"))
      .join("")
  );
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return [0, 255, 0];
  return [
    Number.parseInt(clean.slice(0, 2), 16) || 0,
    Number.parseInt(clean.slice(2, 4), 16) || 0,
    Number.parseInt(clean.slice(4, 6), 16) || 0,
  ];
}

export function AmbilightView({
  live,
  frame,
  ports,
  importing,
  stoppingConflict,
  onSaveConfig,
  onSetEnabled,
  onRefreshPorts,
  onImportRambibox,
  onStopConflict,
}: Props) {
  const [tab, setTab] = useState<TabId>("modes");
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const cfg = live.config;

  const patchConfig = (patch: Partial<AmbilightConfig>, immediate = false) => {
    onSaveConfig({ ...cfg, ...patch }, immediate);
  };

  const patchLayout = (patch: Partial<AmbilightLayoutConfig>, clearCustom = true) => {
    patchConfig(
      {
        layout: {
          ...cfg.layout,
          ...patch,
          customZones: clearCustom ? null : cfg.layout.customZones,
        },
      },
      true,
    );
  };

  const patchColor = (patch: Partial<AmbilightColorConfig>, immediate = false) => {
    patchConfig({ color: { ...cfg.color, ...patch } }, immediate);
  };

  const handleFileChange = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    void file.text().then((text) => onImportRambibox(text));
  };

  const totalSideLeds =
    cfg.layout.bottom + cfg.layout.right + cfg.layout.top + cfg.layout.left + cfg.layout.skipStart;

  return (
    <div className="flex h-full min-h-0 flex-col gap-2.5 overflow-y-auto px-0.5 pt-0.5 pb-1 text-ink">
      {/* Верхняя панель: питание + статус + импорт RambiBox */}
      <div className="aw-widget flex flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() => onSetEnabled(!cfg.enabled)}
              aria-pressed={cfg.enabled}
              className="inline-flex items-center gap-2 rounded-full border px-3 py-1 text-[11px] font-medium transition-colors"
              style={
                cfg.enabled
                  ? {
                      borderColor: "color-mix(in srgb, var(--color-signal) 45%, var(--color-line))",
                      background: "color-mix(in srgb, var(--color-signal) 15%, var(--color-raised))",
                      color: "var(--color-ink)",
                    }
                  : {
                      borderColor: "var(--color-line)",
                      background: "var(--color-raised)",
                      color: "var(--color-muted)",
                    }
              }
            >
              <span
                className="h-2 w-2 rounded-full"
                style={{
                  backgroundColor: cfg.enabled
                    ? live.connected
                      ? "var(--color-signal)"
                      : "#f59e0b"
                    : "var(--color-muted)",
                }}
              />
              {cfg.enabled ? "Вкл" : "Выкл"}
            </button>

            <div className="flex flex-col">
              <span className="text-[12px] font-medium leading-tight">
                {live.connected
                  ? `Подключено · ${live.port ?? cfg.device.port}`
                  : cfg.device.port
                    ? `Порт ${cfg.device.port} (${cfg.enabled ? "нет связи" : "ожидание"})`
                    : "Порт не выбран"}
              </span>
              <span className="text-[10.5px] text-muted">
                {live.connected
                  ? `${Math.round(live.fps)} fps · захват ${live.captureMs.toFixed(1)} ms · ${live.ledCount} LED`
                  : live.error || "Adalight USB-Serial (CH340)"}
              </span>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            {live.rambiboxDetected && (
              <button
                type="button"
                disabled={importing}
                onClick={() => onImportRambibox()}
                className="rounded-lg border border-line bg-raised px-2.5 py-1 text-[11px] text-ink transition-colors hover:border-ink/30 disabled:opacity-50"
                title="Загрузить настройки напрямую из %APPDATA%\RambiBox\settings.json"
              >
                {importing ? "Импорт…" : "Импорт из RambiBox"}
              </button>
            )}
            <button
              type="button"
              disabled={importing}
              onClick={() => fileInputRef.current?.click()}
              className="rounded-lg border border-line bg-raised px-2.5 py-1 text-[11px] text-muted transition-colors hover:text-ink disabled:opacity-50"
            >
              Загрузить JSON
            </button>
            <input
              ref={fileInputRef}
              type="file"
              accept=".json,application/json"
              className="hidden"
              onChange={handleFileChange}
            />
          </div>
        </div>

        {cfg.enabled && !live.connected && live.portBusy && (
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-amber-500/35 bg-amber-500/10 px-3 py-2 text-[11px]">
            <span className="text-ink">
              {live.conflictProcess
                ? `Порт ${cfg.device.port} занят программой ${live.conflictProcess}. Закрой её, чтобы передать ленту в Lumen.`
                : `Порт ${cfg.device.port} занят другой программой. Закрой её, чтобы Lumen смог подключиться.`}
            </span>
            {live.conflictProcess && (
              <button
                type="button"
                disabled={stoppingConflict}
                onClick={onStopConflict}
                className="shrink-0 rounded-lg border border-amber-400/50 bg-amber-500/20 px-2.5 py-1 text-[11px] font-medium text-ink transition-colors enabled:hover:bg-amber-500/30 disabled:opacity-50"
              >
                {stoppingConflict ? "Закрываю…" : `Закрыть ${live.conflictProcess}`}
              </button>
            )}
          </div>
        )}

        {/* Переключатель вкладок */}
        <div className="grid grid-cols-3 gap-1 rounded-xl bg-raised/70 p-1">
          {(
            [
              ["modes", "Режимы"],
              ["layout", "Конструктор ленты"],
              ["colors", "Цвет"],
            ] as [TabId, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setTab(id)}
              className={`rounded-lg py-1.5 text-[11.5px] font-medium transition-colors ${
                tab === id
                  ? "bg-surface text-ink shadow-sm"
                  : "text-muted hover:text-ink"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {/* Живое превью */}
      <AmbilightPreview
        zones={live.zones}
        frame={frame}
        enabled={cfg.enabled}
        highlightStart={tab === "layout"}
      />

      {/* Вкладка 1: Режимы + подключение устройства */}
      {tab === "modes" && (
        <div className="flex flex-col gap-2.5">
          <div className="aw-widget flex flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3">
            <span className="text-[11px] font-medium uppercase tracking-wider text-muted">
              Режим работы
            </span>
            <div className="grid grid-cols-3 gap-2">
              {(
                [
                  ["ambilight", "Амбилайт", "Повторяет края экрана"],
                  ["static", "Статика", "Один ровный цвет"],
                  ["mood", "Настроение", "Плавные эффекты"],
                ] as [AmbilightMode, string, string][]
              ).map(([modeId, title, desc]) => {
                const active = cfg.mode === modeId;
                return (
                  <button
                    key={modeId}
                    type="button"
                    onClick={() => patchConfig({ mode: modeId }, true)}
                    className="flex flex-col items-start gap-0.5 rounded-xl border p-2.5 text-left transition-colors"
                    style={
                      active
                        ? {
                            borderColor: "color-mix(in srgb, var(--color-signal) 55%, var(--color-line))",
                            background: "color-mix(in srgb, var(--color-signal) 12%, var(--color-raised))",
                          }
                        : {
                            borderColor: "var(--color-line)",
                            background: "var(--color-raised)",
                          }
                    }
                  >
                    <span className="text-[12px] font-medium text-ink">{title}</span>
                    <span className="text-[10px] text-muted">{desc}</span>
                  </button>
                );
              })}
            </div>

            {cfg.mode === "static" && (
              <div className="flex flex-col gap-2 pt-1">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11.5px] text-muted">Цвет подсветки</span>
                  <div className="flex items-center gap-2">
                    <input
                      type="color"
                      value={rgbToHex(cfg.staticCfg.color)}
                      onChange={(e) =>
                        patchConfig({
                          staticCfg: { ...cfg.staticCfg, color: hexToRgb(e.target.value) },
                        })
                      }
                      className="h-7 w-10 cursor-pointer rounded border border-line bg-transparent"
                    />
                    <span className="font-mono text-[11px] text-muted">
                      {rgbToHex(cfg.staticCfg.color).toUpperCase()}
                    </span>
                  </div>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {STATIC_PRESETS.map((preset) => {
                    const hex = rgbToHex(preset);
                    return (
                      <button
                        key={hex}
                        type="button"
                        onClick={() =>
                          patchConfig({ staticCfg: { ...cfg.staticCfg, color: preset } }, true)
                        }
                        className="h-6 w-6 rounded-full border border-white/20 transition-transform hover:scale-110"
                        style={{ backgroundColor: hex }}
                        title={hex}
                      />
                    );
                  })}
                </div>
              </div>
            )}

            {cfg.mode === "mood" && (
              <div className="flex flex-col gap-2.5 pt-1">
                <div className="flex flex-wrap gap-1.5">
                  {MOOD_EFFECTS.map((ef) => (
                    <button
                      key={ef.id}
                      type="button"
                      onClick={() =>
                        patchConfig(
                          { staticCfg: { ...cfg.staticCfg, moodEffect: ef.id } },
                          true,
                        )
                      }
                      className={`rounded-lg border px-2.5 py-1 text-[11px] transition-colors ${
                        cfg.staticCfg.moodEffect === ef.id
                          ? "border-signal/60 bg-signal/15 text-ink"
                          : "border-line bg-raised text-muted hover:text-ink"
                      }`}
                    >
                      {ef.label}
                    </button>
                  ))}
                </div>
                <SliderRow
                  label="Скорость эффекта"
                  value={cfg.staticCfg.moodSpeed}
                  min={0.2}
                  max={4.0}
                  step={0.1}
                  display={`${cfg.staticCfg.moodSpeed.toFixed(1)}×`}
                  onReset={() =>
                    patchConfig({ staticCfg: { ...cfg.staticCfg, moodSpeed: 1.0 } }, true)
                  }
                  onChange={(v) =>
                    patchConfig({ staticCfg: { ...cfg.staticCfg, moodSpeed: v } })
                  }
                />
              </div>
            )}

            {cfg.mode === "ambilight" && (
              <div className="flex flex-wrap items-center justify-between gap-2 pt-1 text-[11.5px]">
                <label className="inline-flex cursor-pointer items-center gap-2 text-muted hover:text-ink">
                  <input
                    type="checkbox"
                    checked={cfg.capture.blackBarDetection}
                    onChange={(e) =>
                      patchConfig(
                        {
                          capture: {
                            ...cfg.capture,
                            blackBarDetection: e.target.checked,
                          },
                        },
                        true,
                      )
                    }
                  />
                  Обрезать чёрные кино-полосы
                </label>

                <div className="flex items-center gap-1.5">
                  <span className="text-muted">Лимит FPS:</span>
                  <select
                    value={cfg.capture.maxFps}
                    onChange={(e) =>
                      patchConfig(
                        { capture: { ...cfg.capture, maxFps: Number(e.target.value) } },
                        true,
                      )
                    }
                    className="rounded-lg border border-line bg-raised px-2 py-1 text-[11px] text-ink"
                  >
                    {[15, 20, 30, 45, 60].map((fps) => (
                      <option key={fps} value={fps}>
                        {fps} fps
                      </option>
                    ))}
                  </select>
                </div>
              </div>
            )}
          </div>

          {/* Настройки COM-порта (Adalight) */}
          <div className="aw-widget flex flex-col gap-2 rounded-[18px] border border-line bg-surface p-3">
            <div className="flex items-center justify-between">
              <span className="text-[11px] font-medium uppercase tracking-wider text-muted">
                Контроллер Adalight
              </span>
              <button
                type="button"
                onClick={onRefreshPorts}
                className="text-[11px] text-muted hover:text-ink"
              >
                Обновить порты
              </button>
            </div>
            <div className="grid grid-cols-3 gap-2">
              <label className="flex flex-col gap-1 text-[10.5px] text-muted">
                COM-порт
                <select
                  value={cfg.device.port}
                  onChange={(e) =>
                    patchConfig(
                      { device: { ...cfg.device, port: e.target.value } },
                      true,
                    )
                  }
                  className="rounded-lg border border-line bg-raised px-2 py-1.5 text-[11.5px] text-ink"
                >
                  <option value="">Не выбран</option>
                  {cfg.device.port && !ports.some((p) => p.name === cfg.device.port) && (
                    <option value={cfg.device.port}>{cfg.device.port} (сохранён)</option>
                  )}
                  {ports.map((p) => (
                    <option key={p.name} value={p.name}>
                      {p.name} · {p.label}
                    </option>
                  ))}
                </select>
              </label>

              <label className="flex flex-col gap-1 text-[10.5px] text-muted">
                Скорость (baud)
                <select
                  value={cfg.device.baudRate}
                  onChange={(e) =>
                    patchConfig(
                      { device: { ...cfg.device, baudRate: Number(e.target.value) } },
                      true,
                    )
                  }
                  className="rounded-lg border border-line bg-raised px-2 py-1.5 text-[11.5px] text-ink"
                >
                  {BAUD_RATES.map((b) => (
                    <option key={b} value={b}>
                      {b}
                    </option>
                  ))}
                </select>
              </label>

              <label className="flex flex-col gap-1 text-[10.5px] text-muted">
                Порядок цветов
                <select
                  value={cfg.device.colorOrder}
                  onChange={(e) =>
                    patchConfig(
                      { device: { ...cfg.device, colorOrder: e.target.value as ColorOrder } },
                      true,
                    )
                  }
                  className="rounded-lg border border-line bg-raised px-2 py-1.5 text-[11.5px] text-ink"
                >
                  {COLOR_ORDERS.map((ord) => (
                    <option key={ord} value={ord}>
                      {ord}
                    </option>
                  ))}
                </select>
              </label>
            </div>
          </div>
        </div>
      )}

      {/* Вкладка 2: Простой конструктор ленты (как в RambiBox) */}
      {tab === "layout" && (
        <div className="aw-widget flex flex-col gap-3 rounded-[18px] border border-line bg-surface p-3">
          <div className="flex items-center justify-between">
            <div>
              <div className="text-[12.5px] font-medium">Количество диодов на сторонах</div>
              <div className="text-[10.5px] text-muted">
                Укажи 0, если на стороне нет ленты. Белой точкой на превью отмечен 1-й диод.
              </div>
            </div>
            <span className="rounded-full bg-raised px-2.5 py-1 text-[11px] font-medium">
              {cfg.layout.customZones ? cfg.layout.customZones.length : totalSideLeds} LED
            </span>
          </div>

          {cfg.layout.customZones && (
            <div className="flex items-center justify-between gap-2 rounded-xl border border-signal/35 bg-signal/10 px-3 py-2 text-[11px]">
              <span>
                Используются точные зоны из конфига RambiBox ({cfg.layout.customZones.length} LED).
              </span>
              <button
                type="button"
                onClick={() => patchLayout({}, true)}
                className="shrink-0 rounded-lg border border-line bg-surface px-2 py-0.5 text-[10.5px] text-ink hover:border-ink/30"
              >
                Перестроить по сторонам
              </button>
            </div>
          )}

          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
            <Stepper
              label="Низ (Bottom)"
              value={cfg.layout.bottom}
              onChange={(bottom) => patchLayout({ bottom })}
            />
            <Stepper
              label="Право (Right)"
              value={cfg.layout.right}
              onChange={(right) => patchLayout({ right })}
            />
            <Stepper
              label="Верх (Top)"
              value={cfg.layout.top}
              onChange={(top) => patchLayout({ top })}
            />
            <Stepper
              label="Лево (Left)"
              value={cfg.layout.left}
              onChange={(left) => patchLayout({ left })}
            />
          </div>

          <div className="grid grid-cols-2 gap-2.5 border-t border-line pt-2.5">
            <label className="flex flex-col gap-1 text-[11px] text-muted">
              Первый диод (угол старта)
              <select
                value={cfg.layout.startCorner}
                onChange={(e) =>
                  patchLayout({ startCorner: e.target.value as StartCorner })
                }
                className="rounded-lg border border-line bg-raised px-2.5 py-1.5 text-[11.5px] text-ink"
              >
                {CORNERS.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.label}
                  </option>
                ))}
              </select>
            </label>

            <label className="flex flex-col gap-1 text-[11px] text-muted">
              Направление (вид спереди)
              <select
                value={cfg.layout.clockwise ? "cw" : "ccw"}
                onChange={(e) => patchLayout({ clockwise: e.target.value === "cw" })}
                className="rounded-lg border border-line bg-raised px-2.5 py-1.5 text-[11.5px] text-ink"
              >
                <option value="ccw">Против часовой</option>
                <option value="cw">По часовой</option>
              </select>
            </label>
          </div>

          <div className="flex items-center justify-between gap-2 border-t border-line pt-2.5">
            <div>
              <div className="text-[11.5px] font-medium">Пропустить диодов в начале</div>
              <div className="text-[10.5px] text-muted">
                Диоды до первого угла останутся выключенными.
              </div>
            </div>
            <div className="w-32">
              <Stepper
                label=""
                value={cfg.layout.skipStart}
                max={200}
                onChange={(skipStart) => patchLayout({ skipStart })}
              />
            </div>
          </div>
        </div>
      )}

      {/* Вкладка 3: Настройки цвета (как в RambiBox Colors) */}
      {tab === "colors" && (
        <div className="flex flex-col gap-2.5">
          <div className="aw-widget flex flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3">
            <span className="text-[11px] font-medium uppercase tracking-wider text-muted">
              Картинка
            </span>
            <SliderRow
              label="Яркость"
              value={cfg.color.brightness}
              min={0}
              max={1}
              step={0.01}
              display={`${Math.round(cfg.color.brightness * 100)}%`}
              onReset={() => patchColor({ brightness: 1 }, true)}
              onChange={(brightness) => patchColor({ brightness })}
            />
            <SliderRow
              label="Насыщенность"
              value={cfg.color.saturation}
              min={0}
              max={2.5}
              step={0.05}
              display={`${Math.round(cfg.color.saturation * 100)}%`}
              onReset={() => patchColor({ saturation: 1.3 }, true)}
              onChange={(saturation) => patchColor({ saturation })}
            />
            <SliderRow
              label="Гамма"
              value={cfg.color.gamma}
              min={0.5}
              max={3.5}
              step={0.05}
              display={cfg.color.gamma.toFixed(2)}
              onReset={() => patchColor({ gamma: 1.0 }, true)}
              onChange={(gamma) => patchColor({ gamma })}
            />
            <SliderRow
              label="Сдвиг оттенка"
              value={cfg.color.hueShift}
              min={-180}
              max={180}
              step={1}
              display={`${Math.round(cfg.color.hueShift)}°`}
              onReset={() => patchColor({ hueShift: 0 }, true)}
              onChange={(hueShift) => patchColor({ hueShift })}
            />
          </div>

          <div className="aw-widget flex flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3">
            <span className="text-[11px] font-medium uppercase tracking-wider text-muted">
              Движение и тёмные сцены
            </span>
            <SliderRow
              label="Сглаживание"
              value={cfg.color.smoothingMs}
              min={0}
              max={500}
              step={5}
              display={`${Math.round(cfg.color.smoothingMs)} ms`}
              onReset={() => patchColor({ smoothingMs: 100 }, true)}
              onChange={(smoothingMs) => patchColor({ smoothingMs: Math.round(smoothingMs) })}
            />
            <SliderRow
              label="Порог чёрного"
              value={cfg.color.darkThreshold}
              min={0}
              max={0.2}
              step={0.002}
              display={`${(cfg.color.darkThreshold * 100).toFixed(1)}%`}
              onReset={() => patchColor({ darkThreshold: 0.039 }, true)}
              onChange={(darkThreshold) => patchColor({ darkThreshold })}
            />
            <SliderRow
              label="Мин. яркость"
              value={cfg.color.minBrightness}
              min={0}
              max={0.5}
              step={0.01}
              display={`${Math.round(cfg.color.minBrightness * 100)}%`}
              onReset={() => patchColor({ minBrightness: 0 }, true)}
              onChange={(minBrightness) => patchColor({ minBrightness })}
            />
          </div>

          <div className="aw-widget flex flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3">
            <span className="text-[11px] font-medium uppercase tracking-wider text-muted">
              Баланс белого
            </span>
            <SliderRow
              label="Красный (R)"
              value={cfg.color.whiteR}
              min={0}
              max={1}
              step={0.01}
              display={`${Math.round(cfg.color.whiteR * 100)}%`}
              onReset={() => patchColor({ whiteR: 1 }, true)}
              onChange={(whiteR) => patchColor({ whiteR })}
            />
            <SliderRow
              label="Зелёный (G)"
              value={cfg.color.whiteG}
              min={0}
              max={1}
              step={0.01}
              display={`${Math.round(cfg.color.whiteG * 100)}%`}
              onReset={() => patchColor({ whiteG: 1 }, true)}
              onChange={(whiteG) => patchColor({ whiteG })}
            />
            <SliderRow
              label="Синий (B)"
              value={cfg.color.whiteB}
              min={0}
              max={1}
              step={0.01}
              display={`${Math.round(cfg.color.whiteB * 100)}%`}
              onReset={() => patchColor({ whiteB: 1 }, true)}
              onChange={(whiteB) => patchColor({ whiteB })}
            />
          </div>
        </div>
      )}
    </div>
  );
}

function Stepper({
  label,
  value,
  max = 500,
  onChange,
}: {
  label: string;
  value: number;
  max?: number;
  onChange: (next: number) => void;
}) {
  const clamp = (n: number) => Math.max(0, Math.min(max, Math.round(n)));
  return (
    <div className="flex flex-col gap-1">
      {label && <span className="text-[10.5px] text-muted">{label}</span>}
      <div className="flex items-center gap-1">
        <input
          type="number"
          min={0}
          max={max}
          value={value}
          onChange={(e) => onChange(clamp(Number.parseInt(e.target.value, 10) || 0))}
          className="w-full min-w-0 rounded-lg border border-line bg-raised px-2 py-1 text-center text-[12px] text-ink"
        />
        <button
          type="button"
          onClick={() => onChange(clamp(value - 1))}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-line bg-raised text-[13px] text-muted hover:text-ink"
        >
          −
        </button>
        <button
          type="button"
          onClick={() => onChange(clamp(value + 1))}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-line bg-raised text-[13px] text-muted hover:text-ink"
        >
          +
        </button>
      </div>
    </div>
  );
}

function SliderRow({
  label,
  value,
  min,
  max,
  step,
  display,
  onChange,
  onReset,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  display: string;
  onChange: (v: number) => void;
  onReset: () => void;
}) {
  return (
    <div className="flex items-center gap-3">
      <span className="w-28 shrink-0 text-[11.5px] text-ink">{label}</span>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="h-1.5 flex-1 cursor-pointer accent-[var(--color-signal)]"
      />
      <span className="w-12 shrink-0 text-right font-mono text-[11px] text-muted">
        {display}
      </span>
      <button
        type="button"
        onClick={onReset}
        title="Сбросить"
        className="text-[12px] text-muted transition-colors hover:text-ink"
      >
        ↺
      </button>
    </div>
  );
}
