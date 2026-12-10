import { useMemo, useState } from "react";

import { formatSensorValue, hardwareTypeLabel } from "@features/sensors/model";
import { formatHotkey, resolveHotkey, type Hotkeys } from "@shared/lib/hotkeys";
import type {
  HudAnchor,
  HudConfig,
  HudHardwareCategory,
  HudHardwareLayout,
  HudMonitorInfo,
  HudProcessInfo,
  HudScene,
  HudTelemetrySnapshot,
  HudWidget,
  HwMonSnapshot,
} from "@shared/model/types";
import {
  AUTO_ROLE_OPTIONS,
  removeWidgetFromScene,
  uid,
  updateActiveScene,
  updateWidgetInScene,
} from "./model";

type InspectorTab = "widget" | "style" | "target";

type Props = {
  config: HudConfig;
  scene: HudScene;
  selectedWidget: HudWidget | null;
  telemetry: HudTelemetrySnapshot;
  hwmon: HwMonSnapshot;
  processes: HudProcessInfo[];
  monitors: HudMonitorInfo[];
  hotkeys: Hotkeys;
  onSaveConfig: (next: HudConfig) => void;
  onRefreshProcesses: () => void;
  onResetStats: () => void;
};

const ANCHORS: { id: HudAnchor; label: string }[] = [
  { id: "top-left", label: "Верх-лево" },
  { id: "top-right", label: "Верх-право" },
  { id: "bottom-left", label: "Низ-лево" },
  { id: "bottom-right", label: "Низ-право" },
  { id: "free", label: "Свободно" },
];

export function HudInspector({
  config,
  scene,
  selectedWidget,
  telemetry,
  hwmon,
  processes,
  monitors,
  hotkeys,
  onSaveConfig,
  onRefreshProcesses,
  onResetStats,
}: Props) {
  const [tab, setTab] = useState<InspectorTab>("widget");
  const [sensorQuery, setSensorQuery] = useState("");
  const [ignoreDraft, setIgnoreDraft] = useState("");

  const allSensors = useMemo(
    () => hwmon.hardware.flatMap((hw) => hw.sensors.filter((s) => !s.defaultHidden)),
    [hwmon.hardware],
  );

  const filteredSensors = useMemo(() => {
    const q = sensorQuery.trim().toLowerCase();
    if (!q) return allSensors.slice(0, 40);
    return allSensors
      .filter(
        (s) =>
          s.name.toLowerCase().includes(q) ||
          s.hardwareName.toLowerCase().includes(q) ||
          s.sensorType.toLowerCase().includes(q) ||
          s.id.toLowerCase().includes(q),
      )
      .slice(0, 50);
  }, [allSensors, sensorQuery]);

  const updateStyle = (patch: Partial<HudScene["style"]>) => {
    onSaveConfig(
      updateActiveScene(config, (sc) => ({
        ...sc,
        style: { ...sc.style, ...patch },
      })),
    );
  };

  const updateThresholds = (patch: Partial<HudScene["style"]["thresholds"]>) => {
    onSaveConfig(
      updateActiveScene(config, (sc) => ({
        ...sc,
        style: {
          ...sc.style,
          thresholds: { ...sc.style.thresholds, ...patch },
        },
      })),
    );
  };

  const patchWidget = (updater: (w: HudWidget) => HudWidget) => {
    if (!selectedWidget) return;
    onSaveConfig(updateWidgetInScene(config, selectedWidget.id, updater));
  };

  return (
    <div className="flex flex-col gap-2.5 rounded-xl border border-line bg-surface p-2.5">
      <div className="flex items-center gap-1 border-b border-line pb-2">
        {(
          [
            ["widget", "Виджет"],
            ["style", "Внешний вид"],
            ["target", "Игра и экран"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            onClick={() => setTab(id)}
            className={`rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors ${
              tab === id
                ? "bg-[var(--color-hover-strong)] text-ink"
                : "text-muted hover:bg-[var(--color-hover)] hover:text-ink"
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      {tab === "widget" && (
        <div className="flex flex-col gap-2.5 text-[11px]">
          {!selectedWidget ? (
            <p className="py-3 text-center text-faint">
              Выберите блок на холсте выше, чтобы настроить его метрики и стиль.
            </p>
          ) : (
            <>
              <div className="flex items-center justify-between gap-2">
                <input
                  className="flex-1 rounded-lg border border-line bg-panel px-2 py-1 text-[12px] text-ink outline-none focus:border-signal/40"
                  value={selectedWidget.title}
                  onChange={(e) =>
                    patchWidget((w) => ({ ...w, title: e.target.value }))
                  }
                  placeholder="Заголовок блока"
                />
                <button
                  type="button"
                  onClick={() =>
                    onSaveConfig(removeWidgetFromScene(config, selectedWidget.id))
                  }
                  className="rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-warn hover:bg-warn/10"
                >
                  Удалить
                </button>
              </div>

              <div className="grid grid-cols-4 gap-1.5 font-mono text-[10px] text-muted">
                <label className="flex flex-col gap-0.5">
                  X
                  <input
                    type="number"
                    className="rounded border border-line bg-panel px-1.5 py-0.5 text-ink"
                    value={Math.round(selectedWidget.x)}
                    onChange={(e) =>
                      patchWidget((w) => ({ ...w, x: Math.max(0, Number(e.target.value) || 0) }))
                    }
                  />
                </label>
                <label className="flex flex-col gap-0.5">
                  Y
                  <input
                    type="number"
                    className="rounded border border-line bg-panel px-1.5 py-0.5 text-ink"
                    value={Math.round(selectedWidget.y)}
                    onChange={(e) =>
                      patchWidget((w) => ({ ...w, y: Math.max(0, Number(e.target.value) || 0) }))
                    }
                  />
                </label>
                <label className="flex flex-col gap-0.5">
                  Ш
                  <input
                    type="number"
                    className="rounded border border-line bg-panel px-1.5 py-0.5 text-ink"
                    value={Math.round(selectedWidget.w)}
                    onChange={(e) =>
                      patchWidget((w) => ({ ...w, w: Math.max(96, Number(e.target.value) || 96) }))
                    }
                  />
                </label>
                <label className="flex flex-col gap-0.5">
                  В
                  <input
                    type="number"
                    className="rounded border border-line bg-panel px-1.5 py-0.5 text-ink"
                    value={Math.round(selectedWidget.h)}
                    onChange={(e) =>
                      patchWidget((w) => ({ ...w, h: Math.max(28, Number(e.target.value) || 28) }))
                    }
                  />
                </label>
              </div>

              {selectedWidget.kind === "fps" && selectedWidget.fps && (
                <div className="flex flex-col gap-2">
                  <div className="flex flex-wrap gap-1.5">
                    {(
                      [
                        ["showFps", "FPS"],
                        ["showAvg", "Avg"],
                        ["showMin", "Min"],
                        ["showMax", "Max"],
                        ["showLow1", "1% Low"],
                        ["showLow01", "0.1% Low"],
                        ["showFrametime", "Frametime ms"],
                        ["showApi", "API"],
                        ["showProcess", "Процесс"],
                        ["compactRow", "В строку"],
                      ] as const
                    ).map(([key, label]) => {
                      const active = Boolean(selectedWidget.fps?.[key]);
                      return (
                        <button
                          key={key}
                          type="button"
                          onClick={() =>
                            patchWidget((w) => ({
                              ...w,
                              fps: w.fps ? { ...w.fps, [key]: !w.fps[key] } : undefined,
                            }))
                          }
                          className={`rounded-md border px-2 py-0.5 text-[11px] transition-colors ${
                            active
                              ? "border-signal/35 bg-[var(--color-hover-strong)] text-ink"
                              : "border-line bg-panel text-faint hover:text-ink"
                          }`}
                        >
                          {label}
                        </button>
                      );
                    })}
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-muted">График фреймтайма</span>
                    <div className="flex gap-1">
                      {(
                        [
                          ["none", "Нет"],
                          ["line", "Линия"],
                          ["bars", "Столбики"],
                        ] as const
                      ).map(([mode, label]) => (
                        <button
                          key={mode}
                          type="button"
                          onClick={() =>
                            patchWidget((w) => ({
                              ...w,
                              fps: w.fps ? { ...w.fps, graphMode: mode } : undefined,
                            }))
                          }
                          className={`rounded-md px-2 py-0.5 text-[11px] ${
                            selectedWidget.fps?.graphMode === mode
                              ? "bg-[var(--color-hover-strong)] text-ink"
                              : "bg-panel text-muted hover:text-ink"
                          }`}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              )}

              {selectedWidget.kind === "hardware" && selectedWidget.hardware && (
                <div className="flex flex-col gap-2">
                  <div className="grid grid-cols-2 gap-2">
                    <label className="flex flex-col gap-1 text-muted">
                      Категория
                      <select
                        className="rounded-lg border border-line bg-panel px-2 py-1 text-ink"
                        value={selectedWidget.hardware.category}
                        onChange={(e) =>
                          patchWidget((w) => ({
                            ...w,
                            hardware: w.hardware
                              ? { ...w.hardware, category: e.target.value as HudHardwareCategory }
                              : undefined,
                          }))
                        }
                      >
                        <option value="cpu">CPU</option>
                        <option value="gpu">GPU</option>
                        <option value="ram">RAM / VRAM</option>
                        <option value="board">Плата / Вентиляторы</option>
                        <option value="custom">Свой блок</option>
                      </select>
                    </label>
                    <label className="flex flex-col gap-1 text-muted">
                      Компоновка
                      <select
                        className="rounded-lg border border-line bg-panel px-2 py-1 text-ink"
                        value={selectedWidget.hardware.layout}
                        onChange={(e) =>
                          patchWidget((w) => ({
                            ...w,
                            hardware: w.hardware
                              ? { ...w.hardware, layout: e.target.value as HudHardwareLayout }
                              : undefined,
                          }))
                        }
                      >
                        <option value="row">Компактная строка</option>
                        <option value="grid">Табличная сетка</option>
                        <option value="list">Список</option>
                      </select>
                    </label>
                  </div>

                  <div className="flex flex-col gap-1">
                    <span className="text-muted">Датчики в блоке ({selectedWidget.hardware.items.length})</span>
                    {selectedWidget.hardware.items.map((item) => (
                      <div
                        key={item.id}
                        className="flex items-center gap-1.5 rounded-lg border border-line bg-panel px-2 py-1"
                      >
                        <input
                          className="w-20 rounded border border-line bg-surface px-1.5 py-0.5 text-[11px] text-ink"
                          value={item.label}
                          placeholder="Подпись"
                          onChange={(e) =>
                            patchWidget((w) => ({
                              ...w,
                              hardware: w.hardware
                                ? {
                                    ...w.hardware,
                                    items: w.hardware.items.map((it) =>
                                      it.id === item.id ? { ...it, label: e.target.value } : it,
                                    ),
                                  }
                                : undefined,
                            }))
                          }
                        />
                        <span className="flex-1 truncate font-mono text-[10px] text-faint">
                          {item.sensorId || item.autoRole || "—"}
                        </span>
                        <button
                          type="button"
                          onClick={() =>
                            patchWidget((w) => ({
                              ...w,
                              hardware: w.hardware
                                ? {
                                    ...w.hardware,
                                    items: w.hardware.items.filter((it) => it.id !== item.id),
                                  }
                                : undefined,
                            }))
                          }
                          className="text-faint hover:text-warn"
                          title="Удалить датчик"
                        >
                          ✕
                        </button>
                      </div>
                    ))}
                  </div>

                  <div className="flex flex-col gap-1.5 rounded-lg border border-line bg-panel p-2">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-muted">Добавить датчик из hwmon</span>
                      <select
                        className="rounded border border-line bg-surface px-1.5 py-0.5 text-[10px] text-ink"
                        defaultValue=""
                        onChange={(e) => {
                          const role = e.target.value;
                          if (!role) return;
                          e.target.value = "";
                          patchWidget((w) => ({
                            ...w,
                            hardware: w.hardware
                              ? {
                                  ...w.hardware,
                                  items: [
                                    ...w.hardware.items,
                                    {
                                      id: uid("s"),
                                      sensorId: "",
                                      autoRole: role,
                                      label: "",
                                      showUnit: true,
                                    },
                                  ],
                                }
                              : undefined,
                          }));
                        }}
                      >
                        <option value="">+ Авто-роль…</option>
                        {AUTO_ROLE_OPTIONS.map((r) => (
                          <option key={r.id} value={r.id}>
                            {r.label}
                          </option>
                        ))}
                      </select>
                    </div>
                    <input
                      className="w-full rounded border border-line bg-surface px-2 py-1 text-[11px] text-ink outline-none placeholder:text-faint"
                      placeholder="Поиск датчика (температура, RPM, W, MHz, /lpc/…)"
                      value={sensorQuery}
                      onChange={(e) => setSensorQuery(e.target.value)}
                    />
                    <div className="max-h-28 overflow-y-auto flex flex-col gap-0.5">
                      {filteredSensors.map((s) => (
                        <button
                          key={s.id}
                          type="button"
                          onClick={() =>
                            patchWidget((w) => ({
                              ...w,
                              hardware: w.hardware
                                ? {
                                    ...w.hardware,
                                    items: [
                                      ...w.hardware.items,
                                      {
                                        id: uid("s"),
                                        sensorId: s.id,
                                        label: "",
                                        showUnit: true,
                                      },
                                    ],
                                  }
                                : undefined,
                            }))
                          }
                          className="flex items-center justify-between gap-2 rounded px-1.5 py-1 text-left hover:bg-[var(--color-hover)]"
                        >
                          <span className="truncate text-ink">
                            <span className="text-faint">{hardwareTypeLabel(s.hardwareType)} · </span>
                            {s.name}
                          </span>
                          <span className="shrink-0 font-mono text-[10px] text-muted">
                            {formatSensorValue(s.value, s.sensorType, s.unit)}
                          </span>
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              )}

              {selectedWidget.kind === "graph" && selectedWidget.graph && (
                <div className="flex flex-col gap-2">
                  <div className="grid grid-cols-2 gap-2">
                    <label className="flex flex-col gap-1 text-muted">
                      Источник
                      <select
                        className="rounded-lg border border-line bg-panel px-2 py-1 text-ink"
                        value={selectedWidget.graph.source}
                        onChange={(e) =>
                          patchWidget((w) => ({
                            ...w,
                            graph: w.graph
                              ? {
                                  ...w.graph,
                                  source: e.target.value as "frametime" | "sensor",
                                  autoRole: e.target.value === "sensor" ? (w.graph.autoRole ?? "gpu_temp") : undefined,
                                }
                              : undefined,
                          }))
                        }
                      >
                        <option value="frametime">Frametime (ms)</option>
                        <option value="sensor">Датчик hwmon</option>
                      </select>
                    </label>
                    <label className="flex flex-col gap-1 text-muted">
                      Вид
                      <select
                        className="rounded-lg border border-line bg-panel px-2 py-1 text-ink"
                        value={selectedWidget.graph.mode}
                        onChange={(e) =>
                          patchWidget((w) => ({
                            ...w,
                            graph: w.graph
                              ? { ...w.graph, mode: e.target.value as "line" | "sparkline" | "bar" }
                              : undefined,
                          }))
                        }
                      >
                        <option value="line">График</option>
                        <option value="sparkline">Спарклайн</option>
                        <option value="bar">Полоса (Bar)</option>
                      </select>
                    </label>
                  </div>
                  {selectedWidget.graph.source === "sensor" && (
                    <label className="flex flex-col gap-1 text-muted">
                      Датчик
                      <select
                        className="rounded-lg border border-line bg-panel px-2 py-1 text-ink"
                        value={selectedWidget.graph.sensorId || selectedWidget.graph.autoRole || ""}
                        onChange={(e) => {
                          const val = e.target.value;
                          const isAuto = AUTO_ROLE_OPTIONS.some((r) => r.id === val);
                          patchWidget((w) => ({
                            ...w,
                            graph: w.graph
                              ? {
                                  ...w.graph,
                                  sensorId: isAuto ? undefined : val,
                                  autoRole: isAuto ? val : undefined,
                                }
                              : undefined,
                          }));
                        }}
                      >
                        <optgroup label="Авто-роли">
                          {AUTO_ROLE_OPTIONS.map((r) => (
                            <option key={r.id} value={r.id}>
                              {r.label}
                            </option>
                          ))}
                        </optgroup>
                        <optgroup label="Датчики hwmon">
                          {allSensors.slice(0, 60).map((s) => (
                            <option key={s.id} value={s.id}>
                              {s.hardwareName} · {s.name}
                            </option>
                          ))}
                        </optgroup>
                      </select>
                    </label>
                  )}
                </div>
              )}

              {selectedWidget.kind === "system" && selectedWidget.system && (
                <div className="flex flex-wrap gap-1.5">
                  {(
                    [
                      ["showClock", "Время"],
                      ["showSessionTimer", "Таймер сессии"],
                      ["showProcess", "Процесс"],
                      ["showApi", "API"],
                    ] as const
                  ).map(([key, label]) => {
                    const active = Boolean(selectedWidget.system?.[key]);
                    return (
                      <button
                        key={key}
                        type="button"
                        onClick={() =>
                          patchWidget((w) => ({
                            ...w,
                            system: w.system ? { ...w.system, [key]: !w.system[key] } : undefined,
                          }))
                        }
                        className={`rounded-md border px-2 py-0.5 text-[11px] ${
                          active
                            ? "border-signal/35 bg-[var(--color-hover-strong)] text-ink"
                            : "border-line bg-panel text-faint"
                        }`}
                      >
                        {label}
                      </button>
                    );
                  })}
                </div>
              )}

              {/* Переопределение стиля для выбранного блока */}
              <div className="flex items-center justify-between gap-2 border-t border-line pt-2">
                <span className="text-muted">Акцент блока</span>
                <div className="flex items-center gap-1.5">
                  <input
                    type="color"
                    className="h-5 w-7 cursor-pointer rounded border border-line bg-transparent"
                    value={selectedWidget.styleOverride?.accent ?? scene.style.accentFps}
                    onChange={(e) =>
                      patchWidget((w) => ({
                        ...w,
                        styleOverride: { ...w.styleOverride, accent: e.target.value },
                      }))
                    }
                  />
                  {selectedWidget.styleOverride?.accent && (
                    <button
                      type="button"
                      onClick={() =>
                        patchWidget((w) => ({
                          ...w,
                          styleOverride: { ...w.styleOverride, accent: undefined },
                        }))
                      }
                      className="text-[10px] text-faint hover:text-ink"
                    >
                      Сброс
                    </button>
                  )}
                </div>
              </div>
            </>
          )}
        </div>
      )}

      {tab === "style" && (
        <div className="flex flex-col gap-2.5 text-[11px]">
          <div className="grid grid-cols-2 gap-2.5">
            <label className="flex flex-col gap-1 text-muted">
              <span>Масштаб ({Math.round(scene.style.scale * 100)}%)</span>
              <input
                type="range"
                min={0.6}
                max={1.8}
                step={0.05}
                value={scene.style.scale}
                onChange={(e) => updateStyle({ scale: Number(e.target.value) })}
              />
            </label>
            <label className="flex flex-col gap-1 text-muted">
              <span>Шрифт ({scene.style.fontSize}px)</span>
              <input
                type="range"
                min={9}
                max={20}
                step={0.5}
                value={scene.style.fontSize}
                onChange={(e) => updateStyle({ fontSize: Number(e.target.value) })}
              />
            </label>
            <label className="flex flex-col gap-1 text-muted">
              <span>Фон ({Math.round(scene.style.bgOpacity * 100)}%)</span>
              <input
                type="range"
                min={0}
                max={1}
                step={0.04}
                value={scene.style.bgOpacity}
                onChange={(e) => updateStyle({ bgOpacity: Number(e.target.value) })}
              />
            </label>
            <label className="flex flex-col gap-1 text-muted">
              <span>Скругление ({scene.style.borderRadius}px)</span>
              <input
                type="range"
                min={0}
                max={18}
                step={1}
                value={scene.style.borderRadius}
                onChange={(e) => updateStyle({ borderRadius: Number(e.target.value) })}
              />
            </label>
            <label className="flex flex-col gap-1 text-muted">
              <span>Отступы ({scene.style.padding}px)</span>
              <input
                type="range"
                min={4}
                max={18}
                step={1}
                value={scene.style.padding}
                onChange={(e) => updateStyle({ padding: Number(e.target.value) })}
              />
            </label>
            <label className="flex flex-col gap-1 text-muted">
              <span>Рамка ({Math.round(scene.style.borderOpacity * 100)}%)</span>
              <input
                type="range"
                min={0}
                max={0.5}
                step={0.02}
                value={scene.style.borderOpacity}
                onChange={(e) => updateStyle({ borderOpacity: Number(e.target.value) })}
              />
            </label>
          </div>

          <div className="flex items-center justify-between gap-2">
            <label className="flex items-center gap-2 text-muted">
              <input
                type="checkbox"
                checked={scene.style.textShadow}
                onChange={(e) => updateStyle({ textShadow: e.target.checked })}
              />
              Тень текста (читаемость на светлом фоне)
            </label>
            <label className="flex items-center gap-1.5 text-muted">
              Подложка
              <input
                type="color"
                className="h-5 w-7 cursor-pointer rounded border border-line bg-transparent"
                value={scene.style.bgColor}
                onChange={(e) => updateStyle({ bgColor: e.target.value })}
              />
            </label>
          </div>

          <div className="grid grid-cols-4 gap-2 border-t border-line pt-2">
            {(
              [
                ["accentFps", "FPS"],
                ["accentCpu", "CPU"],
                ["accentGpu", "GPU"],
                ["accentRam", "RAM"],
              ] as const
            ).map(([key, label]) => (
              <label key={key} className="flex items-center justify-between rounded-lg border border-line bg-panel px-2 py-1 text-muted">
                <span>{label}</span>
                <input
                  type="color"
                  className="h-4 w-5 cursor-pointer bg-transparent"
                  value={scene.style[key]}
                  onChange={(e) => updateStyle({ [key]: e.target.value })}
                />
              </label>
            ))}
          </div>

          <div className="grid grid-cols-3 gap-2 border-t border-line pt-2 font-mono text-[10px] text-muted">
            <label className="flex flex-col gap-0.5">
              Warn °C
              <input
                type="number"
                className="rounded border border-line bg-panel px-1.5 py-0.5 text-ink"
                value={scene.style.thresholds.tempWarn}
                onChange={(e) => updateThresholds({ tempWarn: Number(e.target.value) || 75 })}
              />
            </label>
            <label className="flex flex-col gap-0.5">
              Crit °C
              <input
                type="number"
                className="rounded border border-line bg-panel px-1.5 py-0.5 text-ink"
                value={scene.style.thresholds.tempCrit}
                onChange={(e) => updateThresholds({ tempCrit: Number(e.target.value) || 88 })}
              />
            </label>
            <label className="flex flex-col gap-0.5">
              Спайк ms
              <input
                type="number"
                className="rounded border border-line bg-panel px-1.5 py-0.5 text-ink"
                value={scene.style.thresholds.frametimeSpikeMs}
                onChange={(e) =>
                  updateThresholds({ frametimeSpikeMs: Number(e.target.value) || 25 })
                }
              />
            </label>
          </div>
        </div>
      )}

      {tab === "target" && (
        <div className="flex flex-col gap-2.5 text-[11px]">
          <div className="grid grid-cols-2 gap-2">
            <label className="flex flex-col gap-1 text-muted">
              Монитор
              <select
                className="rounded-lg border border-line bg-panel px-2 py-1 text-ink"
                value={config.monitor}
                onChange={(e) => onSaveConfig({ ...config, monitor: e.target.value })}
              >
                <option value="primary">Основной</option>
                <option value="cursor">Под курсором</option>
                {monitors.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-muted">
              Привязка
              <select
                className="rounded-lg border border-line bg-panel px-2 py-1 text-ink"
                value={config.anchor}
                onChange={(e) =>
                  onSaveConfig({ ...config, anchor: e.target.value as HudAnchor })
                }
              >
                {ANCHORS.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.label}
                  </option>
                ))}
              </select>
            </label>
          </div>

          <div className="grid grid-cols-2 gap-2 font-mono text-[10px] text-muted">
            <label className="flex flex-col gap-0.5">
              Отступ X (px)
              <input
                type="number"
                className="rounded border border-line bg-panel px-1.5 py-1 text-ink"
                value={config.offsetX}
                onChange={(e) =>
                  onSaveConfig({ ...config, offsetX: Math.max(0, Number(e.target.value) || 0) })
                }
              />
            </label>
            <label className="flex flex-col gap-0.5">
              Отступ Y (px)
              <input
                type="number"
                className="rounded border border-line bg-panel px-1.5 py-1 text-ink"
                value={config.offsetY}
                onChange={(e) =>
                  onSaveConfig({ ...config, offsetY: Math.max(0, Number(e.target.value) || 0) })
                }
              />
            </label>
          </div>

          <div className="flex flex-col gap-1.5 border-t border-line pt-2">
            <div className="flex items-center justify-between gap-2">
              <span className="text-muted">Цель FPS-счётчика</span>
              <div className="flex gap-1">
                <button
                  type="button"
                  onClick={() => onSaveConfig({ ...config, targetMode: "auto" })}
                  className={`rounded-md px-2 py-0.5 ${
                    config.targetMode === "auto"
                      ? "bg-[var(--color-hover-strong)] text-ink"
                      : "bg-panel text-muted"
                  }`}
                >
                  Авто (активная игра)
                </button>
                <button
                  type="button"
                  onClick={() => {
                    onRefreshProcesses();
                    onSaveConfig({
                      ...config,
                      targetMode: "pinned",
                      pinnedProcess: config.pinnedProcess ?? telemetry.targetProcess,
                    });
                  }}
                  className={`rounded-md px-2 py-0.5 ${
                    config.targetMode === "pinned"
                      ? "bg-[var(--color-hover-strong)] text-ink"
                      : "bg-panel text-muted"
                  }`}
                >
                  Закрепить процесс
                </button>
              </div>
            </div>

            {config.targetMode === "pinned" && (
              <div className="flex items-center gap-1.5">
                <select
                  className="flex-1 rounded-lg border border-line bg-panel px-2 py-1 text-ink"
                  value={config.pinnedProcess ?? ""}
                  onChange={(e) =>
                    onSaveConfig({ ...config, pinnedProcess: e.target.value || null })
                  }
                >
                  <option value="">Выберите процесс…</option>
                  {config.pinnedProcess &&
                    !processes.some((p) => p.name === config.pinnedProcess) && (
                      <option value={config.pinnedProcess}>{config.pinnedProcess}</option>
                    )}
                  {processes.map((p) => (
                    <option key={p.pid} value={p.name}>
                      {p.name} — {p.title.slice(0, 32)}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  onClick={onRefreshProcesses}
                  className="rounded-lg border border-line bg-panel px-2 py-1 text-muted hover:text-ink"
                >
                  Обновить
                </button>
              </div>
            )}

            <div className="flex items-center justify-between gap-2 pt-1">
              <span className="font-mono text-[10px] text-faint truncate">
                Сейчас: {telemetry.targetProcess ?? "ожидание игры"}{" "}
                {telemetry.graphicsApi ? `(${telemetry.graphicsApi})` : ""}
              </span>
              <button
                type="button"
                onClick={onResetStats}
                className="rounded-lg border border-line bg-panel px-2 py-0.5 text-[10px] text-muted hover:text-ink"
              >
                Сбросить FPS
              </button>
            </div>
          </div>

          <div className="flex flex-col gap-1.5 border-t border-line pt-2">
            <span className="text-muted">Игнор-лист процессов</span>
            <div className="flex gap-1.5">
              <input
                className="flex-1 rounded-lg border border-line bg-panel px-2 py-1 text-ink outline-none placeholder:text-faint"
                placeholder="launcher.exe"
                value={ignoreDraft}
                onChange={(e) => setIgnoreDraft(e.target.value)}
              />
              <button
                type="button"
                onClick={() => {
                  const val = ignoreDraft.trim();
                  if (!val || config.ignoredProcesses.includes(val)) return;
                  setIgnoreDraft("");
                  onSaveConfig({
                    ...config,
                    ignoredProcesses: [...config.ignoredProcesses, val],
                  });
                }}
                className="rounded-lg border border-line bg-panel px-2.5 py-1 text-ink hover:bg-[var(--color-hover)]"
              >
                Добавить
              </button>
            </div>
            {config.ignoredProcesses.length > 0 && (
              <div className="flex flex-wrap gap-1">
                {config.ignoredProcesses.map((proc) => (
                  <span
                    key={proc}
                    className="inline-flex items-center gap-1 rounded-md border border-line bg-panel px-1.5 py-0.5 font-mono text-[10px] text-muted"
                  >
                    {proc}
                    <button
                      type="button"
                      onClick={() =>
                        onSaveConfig({
                          ...config,
                          ignoredProcesses: config.ignoredProcesses.filter((p) => p !== proc),
                        })
                      }
                      className="text-faint hover:text-warn"
                    >
                      ✕
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line pt-2 font-mono text-[10px] text-faint">
            <span>Показать: {formatHotkey(resolveHotkey(hotkeys, "hud.toggle")) || "—"}</span>
            <span>Сцена: {formatHotkey(resolveHotkey(hotkeys, "hud.cycle_scene")) || "—"}</span>
            <span>Сброс FPS: {formatHotkey(resolveHotkey(hotkeys, "hud.reset_stats")) || "—"}</span>
          </div>
        </div>
      )}
    </div>
  );
}
