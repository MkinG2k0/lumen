import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";

import { desktop } from "@shared/api";
import type {
  RgbConfig,
  RgbDevice,
  RgbFrameEvent,
  RgbPlacement,
  RgbTopology,
} from "@shared/model/types";
import {
  CANVAS_H,
  CANVAS_W,
  FRAME_H,
  FRAME_W,
  decodeRgbBytes,
  generateTopologyNodes,
  ledCanvasPoint,
  renderPreviewFrameJs,
  sampleFrameAt,
} from "./model";

type Props = {
  config: RgbConfig;
  devices: RgbDevice[];
  frame: RgbFrameEvent | null;
  telemetryTempC: number | null;
  selectedId: string | null;
  onSelect: (deviceId: string | null) => void;
  onUpdatePlacement: (deviceId: string, patch: Partial<RgbPlacement>) => void;
};

type DragState = {
  deviceId: string;
  startClientX: number;
  startClientY: number;
  originX: number;
  originY: number;
  stageW: number;
  stageH: number;
};

const TOPO_LABELS: { id: RgbTopology; label: string }[] = [
  { id: "linear", label: "Линия" },
  { id: "ring", label: "Кольцо" },
  { id: "matrix", label: "Матрица" },
];

export function RgbCanvasStage({
  config,
  devices,
  frame,
  telemetryTempC,
  selectedId,
  onSelect,
  onUpdatePlacement,
}: Props) {
  const stageRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const rgbaRef = useRef<Uint8ClampedArray>(new Uint8ClampedArray(FRAME_W * FRAME_H * 4));
  const [jsTick, setJsTick] = useState(0);

  // Отрисовка живого кадра из Rust ("rgb-frame") в десктопном режиме
  useEffect(() => {
    if (!desktop() || !frame) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const rgb = decodeRgbBytes(frame.rgbB64);
    const rgba = rgbaRef.current;
    const pixels = Math.min(FRAME_W * FRAME_H, Math.floor(rgb.length / 3));
    const dim = config.masterEnabled ? Math.max(0.18, config.masterBrightness / 100) : 0.08;
    for (let i = 0; i < pixels; i += 1) {
      const s = i * 3;
      const d = i * 4;
      rgba[d] = Math.round(rgb[s] * dim);
      rgba[d + 1] = Math.round(rgb[s + 1] * dim);
      rgba[d + 2] = Math.round(rgb[s + 2] * dim);
      rgba[d + 3] = 255;
    }
    const imageData = ctx.createImageData(FRAME_W, FRAME_H);
    imageData.data.set(rgba);
    ctx.putImageData(imageData, 0, 0);
  }, [frame, config.masterEnabled, config.masterBrightness]);

  // Автономный JS-рендер шейдера для браузерного превью (http://127.0.0.1:1450)
  useEffect(() => {
    if (desktop()) return;
    let raf = 0;
    const started = performance.now();
    let lastUiSync = 0;

    const loop = (now: number) => {
      const canvas = canvasRef.current;
      if (canvas) {
        const ctx = canvas.getContext("2d");
        if (ctx) {
          const rgba = rgbaRef.current;
          if (!config.masterEnabled) {
            for (let i = 0; i < FRAME_W * FRAME_H; i += 1) {
              const o = i * 4;
              rgba[o] = 10;
              rgba[o + 1] = 12;
              rgba[o + 2] = 18;
              rgba[o + 3] = 255;
            }
          } else {
            renderPreviewFrameJs(
              (now - started) / 1000,
              config.activeEffect,
              telemetryTempC,
              rgba,
            );
          }
          const imageData = ctx.createImageData(FRAME_W, FRAME_H);
          imageData.data.set(rgba);
          ctx.putImageData(imageData, 0, 0);
        }
      }
      if (now - lastUiSync >= 85) {
        lastUiSync = now;
        setJsTick((n) => (n + 1) % 10000);
      }
      if (config.masterEnabled) {
        raf = window.requestAnimationFrame(loop);
      }
    };

    raf = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(raf);
  }, [config.masterEnabled, config.activeEffect, telemetryTempC]);

  const decodedDeviceLeds = useMemo(() => {
    const map = new Map<string, Uint8Array>();
    if (frame?.deviceLeds) {
      for (const [id, b64] of Object.entries(frame.deviceLeds)) {
        map.set(id, decodeRgbBytes(b64));
      }
    }
    return map;
  }, [frame]);

  const selectedDevice = devices.find((d) => d.id === selectedId) ?? null;
  const selectedPlacement = selectedDevice ? config.placements[selectedDevice.id] ?? null : null;

  const startDrag = (event: React.PointerEvent, deviceId: string, placement: RgbPlacement) => {
    event.stopPropagation();
    onSelect(deviceId);
    const rect = stageRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) return;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    dragRef.current = {
      deviceId,
      startClientX: event.clientX,
      startClientY: event.clientY,
      originX: placement.x,
      originY: placement.y,
      stageW: rect.width,
      stageH: rect.height,
    };
  };

  const moveDrag = (event: React.PointerEvent) => {
    const d = dragRef.current;
    if (!d) return;
    const dx = ((event.clientX - d.startClientX) / d.stageW) * CANVAS_W;
    const dy = ((event.clientY - d.startClientY) / d.stageH) * CANVAS_H;
    onUpdatePlacement(d.deviceId, {
      x: Math.round(Math.max(8, Math.min(CANVAS_W - 8, d.originX + dx)) * 10) / 10,
      y: Math.round(Math.max(8, Math.min(CANVAS_H - 8, d.originY + dy)) * 10) / 10,
    });
  };

  const endDrag = (event: React.PointerEvent) => {
    if (!dragRef.current) return;
    dragRef.current = null;
    try {
      (event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId);
    } catch {
      // ignore if capture already released
    }
  };

  return (
    <div className="flex flex-col gap-2">
      <div
        ref={stageRef}
        onClick={() => onSelect(null)}
        className="relative aspect-[16/10] w-full overflow-hidden rounded-xl border border-line bg-[#090b10] select-none"
      >
        <canvas
          ref={canvasRef}
          width={FRAME_W}
          height={FRAME_H}
          className="pointer-events-none h-full w-full object-cover opacity-80"
        />

        {/* Тонкая координатная сетка холста */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 opacity-20"
          style={{
            backgroundImage:
              "linear-gradient(to right, rgba(255,255,255,0.22) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,0.22) 1px, transparent 1px)",
            backgroundSize: "12.5% 20%",
          }}
        />

        {/* Устройства и их светодиоды поверх шейдера */}
        {devices.map((dev) => {
          const placement = config.placements[dev.id];
          if (!placement) return null;
          const isSelected = dev.id === selectedId;
          const nodes =
            placement.topologyOverride && placement.topologyOverride !== dev.topology
              ? generateTopologyNodes(
                  dev.leds.length,
                  placement.topologyOverride,
                  dev.matrixCols,
                  dev.matrixRows,
                )
              : dev.leds;
          const rustLedBytes = decodedDeviceLeds.get(dev.id);
          const boxW = ((placement.width * placement.scale) / CANVAS_W) * 100;
          const boxH = ((placement.height * placement.scale) / CANVAS_H) * 100;
          const leftPct = (placement.x / CANVAS_W) * 100;
          const topPct = (placement.y / CANVAS_H) * 100;
          const brightnessScale = config.masterEnabled && placement.enabled
            ? (config.masterBrightness / 100) * (placement.brightness / 100)
            : 0;

          return (
            <div key={dev.id} className="pointer-events-none absolute inset-0">
              {/* Перетаскиваемая карточка устройства */}
              <div
                role="button"
                tabIndex={0}
                onPointerDown={(e) => startDrag(e, dev.id, placement)}
                onPointerMove={moveDrag}
                onPointerUp={endDrag}
                onPointerCancel={endDrag}
                onClick={(e) => {
                  e.stopPropagation();
                  onSelect(dev.id);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onSelect(dev.id);
                  }
                }}
                style={{
                  left: `${leftPct}%`,
                  top: `${topPct}%`,
                  width: `${Math.max(5, boxW)}%`,
                  height: `${Math.max(6, boxH)}%`,
                  transform: `translate(-50%, -50%) rotate(${placement.rotationDeg}deg)`,
                }}
                className={`pointer-events-auto absolute flex cursor-grab items-center justify-center rounded-lg border transition-colors active:cursor-grabbing ${
                  isSelected
                    ? "border-white/90 bg-black/45 shadow-[0_0_0_1px_rgba(255,255,255,0.45)]"
                    : placement.enabled
                      ? "border-white/30 bg-black/35 hover:border-white/60"
                      : "border-white/15 bg-black/60 opacity-45"
                }`}
              >
                <span className="max-w-full truncate px-1 text-[9px] font-medium text-white/85 drop-shadow">
                  {dev.name}
                </span>
              </div>

              {/* Живые точки светодиодов в реальных координатах холста */}
              {nodes.map((node, idx) => {
                const pt = ledCanvasPoint(node, placement);
                let r = 0;
                let g = 0;
                let b = 0;
                if (brightnessScale > 0) {
                  if (rustLedBytes && idx * 3 + 2 < rustLedBytes.length) {
                    r = rustLedBytes[idx * 3];
                    g = rustLedBytes[idx * 3 + 1];
                    b = rustLedBytes[idx * 3 + 2];
                  } else if (!desktop() && jsTick >= 0) {
                    [r, g, b] = sampleFrameAt(rgbaRef.current, pt.x, pt.y, brightnessScale);
                  }
                }
                const color = `rgb(${r}, ${g}, ${b})`;
                return (
                  <span
                    key={`${dev.id}:${node.index}`}
                    style={{
                      left: `${(pt.x / CANVAS_W) * 100}%`,
                      top: `${(pt.y / CANVAS_H) * 100}%`,
                      backgroundColor: color,
                      boxShadow: brightnessScale > 0.05 ? `0 0 6px ${color}` : undefined,
                    }}
                    className="pointer-events-none absolute h-1.5 w-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full border border-white/40"
                  />
                );
              })}
            </div>
          );
        })}

        <div className="pointer-events-none absolute bottom-1.5 left-2 rounded bg-black/60 px-1.5 py-0.5 text-[10px] text-white/75 backdrop-blur-sm">
          Перетаскивайте устройства по холсту · кликните для настройки
        </div>
      </div>

      {/* Инспектор выбранного устройства */}
      {selectedDevice && selectedPlacement ? (
        <div className="aw-widget flex flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3 text-[11px]">
          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              <div className="truncate font-medium text-ink">{selectedDevice.name}</div>
              <div className="text-[10px] text-faint">
                {selectedDevice.vendor} · {selectedDevice.leds.length} LED ·{" "}
                {selectedDevice.transport.toUpperCase()}
              </div>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <button
                type="button"
                onClick={() =>
                  onUpdatePlacement(selectedDevice.id, {
                    rotationDeg: (selectedPlacement.rotationDeg + 90) % 360,
                  })
                }
                className="rounded-md border border-line bg-panel px-2 py-1 text-[10px] text-ink enabled:hover:bg-[var(--color-hover)]"
              >
                ↻ {Math.round(selectedPlacement.rotationDeg)}°
              </button>
              <button
                type="button"
                onClick={() =>
                  onUpdatePlacement(selectedDevice.id, { flipX: !selectedPlacement.flipX })
                }
                aria-pressed={selectedPlacement.flipX}
                className={`rounded-md border px-2 py-1 text-[10px] ${
                  selectedPlacement.flipX
                    ? "border-ink/40 bg-[var(--color-hover-strong)] text-ink"
                    : "border-line bg-panel text-muted enabled:hover:bg-[var(--color-hover)]"
                }`}
              >
                ⇄ X
              </button>
              <button
                type="button"
                onClick={() =>
                  onUpdatePlacement(selectedDevice.id, { enabled: !selectedPlacement.enabled })
                }
                aria-pressed={selectedPlacement.enabled}
                className="rounded-lg border px-2 py-1 text-[10px] font-medium transition-colors"
                style={
                  selectedPlacement.enabled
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
                {selectedPlacement.enabled ? "Вкл" : "Выкл"}
              </button>
            </div>
          </div>

          <div className="grid grid-cols-2 gap-2.5">
            <label className="flex flex-col gap-1">
              <span className="flex justify-between text-[10px] text-muted">
                <span>Масштаб</span>
                <span className="tabular-nums text-ink">{selectedPlacement.scale.toFixed(2)}×</span>
              </span>
              <input
                type="range"
                min={0.4}
                max={2.4}
                step={0.05}
                value={selectedPlacement.scale}
                style={
                  {
                    "--fill": `${Math.max(0, Math.min(100, ((selectedPlacement.scale - 0.4) / 2.0) * 100))}%`,
                  } as CSSProperties
                }
                onChange={(e) =>
                  onUpdatePlacement(selectedDevice.id, { scale: Number(e.target.value) })
                }
                className="h-1.5 w-full accent-current"
              />
            </label>
            <label className="flex flex-col gap-1">
              <span className="flex justify-between text-[10px] text-muted">
                <span>Яркость устройства</span>
                <span className="tabular-nums text-ink">{selectedPlacement.brightness}%</span>
              </span>
              <input
                type="range"
                min={0}
                max={100}
                step={5}
                value={selectedPlacement.brightness}
                style={{ "--fill": `${selectedPlacement.brightness}%` } as CSSProperties}
                onChange={(e) =>
                  onUpdatePlacement(selectedDevice.id, { brightness: Number(e.target.value) })
                }
                className="h-1.5 w-full accent-current"
              />
            </label>
          </div>

          <div className="flex items-center justify-between gap-2">
            <span className="text-[10px] text-muted">Топология LED</span>
            <div className="flex gap-1">
              {TOPO_LABELS.map((item) => {
                const active =
                  (selectedPlacement.topologyOverride ?? selectedDevice.topology) === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() =>
                      onUpdatePlacement(selectedDevice.id, { topologyOverride: item.id })
                    }
                    className={`rounded-md border px-2 py-0.5 text-[10px] ${
                      active
                        ? "border-ink/40 bg-[var(--color-hover-strong)] text-ink"
                        : "border-line bg-panel text-muted enabled:hover:bg-[var(--color-hover)]"
                    }`}
                  >
                    {item.label}
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
