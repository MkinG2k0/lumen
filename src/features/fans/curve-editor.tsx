import { useRef, useState } from "react";

import { useEscapeClose } from "@shared/lib/escape-stack";
import type { FanCurveConfig } from "@shared/model/types";
import {
  evaluateCurveLocal,
  formatCurvePoints,
  parseCurvePoints,
  type TempSourceOption,
} from "./model";

const W = 360;
const H = 180;
const PAD_L = 34;
const PAD_R = 14;
const PAD_T = 14;
const PAD_B = 26;

export function CurveEditorModal({
  curve,
  liveTemp,
  tempOptions,
  onSave,
  onDelete,
  onClose,
}: {
  curve: FanCurveConfig;
  liveTemp: number | null;
  tempOptions: TempSourceOption[];
  onSave: (next: FanCurveConfig) => void;
  onDelete?: () => void;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState<FanCurveConfig>(() => ({
    ...curve,
    HysteresisConfig: { ...curve.HysteresisConfig },
    Points: [...(curve.Points ?? [])],
  }));
  const [dragIdx, setDragIdx] = useState<number | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);

  useEscapeClose(true, onClose);

  const minT = Math.min(draft.MinimumTemperature, draft.MaximumTemperature - 5);
  const maxT = Math.max(draft.MaximumTemperature, minT + 5);
  const points = parseCurvePoints(draft.Points);
  const isLinearOnly = points.length === 0 && (draft.MinimumFanSpeed != null || draft.MaximumFanSpeed != null);

  const plotW = W - PAD_L - PAD_R;
  const plotH = H - PAD_T - PAD_B;

  const toX = (t: number) => PAD_L + ((t - minT) / (maxT - minT)) * plotW;
  const toY = (p: number) => PAD_T + (1 - p / 100) * plotH;
  const fromClient = (clientX: number, clientY: number): [number, number] | null => {
    const svg = svgRef.current;
    if (!svg) return null;
    const rect = svg.getBoundingClientRect();
    const rx = ((clientX - rect.left) / rect.width) * W;
    const ry = ((clientY - rect.top) / rect.height) * H;
    const t = Math.round(
      Math.max(minT, Math.min(maxT, minT + ((rx - PAD_L) / plotW) * (maxT - minT))),
    );
    const p = Math.round(
      Math.max(0, Math.min(100, (1 - (ry - PAD_T) / plotH) * 100)),
    );
    return [t, p];
  };

  const handlePointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (dragIdx == null) return;
    const coords = fromClient(e.clientX, e.clientY);
    if (!coords) return;
    const next = [...points];
    if (next[dragIdx]) {
      next[dragIdx] = coords;
      setDraft((prev) => ({ ...prev, Points: formatCurvePoints(next) }));
    }
  };

  const handleSvgClick = (e: React.MouseEvent<SVGSVGElement>) => {
    if (isLinearOnly || dragIdx != null) return;
    const target = e.target as HTMLElement;
    if (target.dataset.pointIdx != null) return;
    const coords = fromClient(e.clientX, e.clientY);
    if (!coords) return;
    const next = [...points, coords];
    setDraft((prev) => ({ ...prev, Points: formatCurvePoints(next) }));
  };

  const removePoint = (idx: number) => {
    if (points.length <= 2) return;
    const next = points.filter((_, i) => i !== idx);
    setDraft((prev) => ({ ...prev, Points: formatCurvePoints(next) }));
  };

  const polylineCoords = (() => {
    const samples: [number, number][] = [];
    for (let t = minT; t <= maxT; t += Math.max(1, (maxT - minT) / 40)) {
      samples.push([toX(t), toY(evaluateCurveLocal(draft, t))]);
    }
    samples.push([toX(maxT), toY(evaluateCurveLocal(draft, maxT))]);
    return samples.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
  })();

  const liveOut = liveTemp != null ? evaluateCurveLocal(draft, liveTemp) : null;

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center p-4" role="presentation">
      <button
        type="button"
        className="modal-backdrop-enter absolute inset-0 border-0 bg-void/75 backdrop-blur-[2px]"
        aria-label="Закрыть редактор"
        onClick={onClose}
      />
      <div
        className="modal-enter relative z-[1] flex max-h-[88vh] w-full max-w-[440px] flex-col overflow-hidden rounded-2xl border-2 border-line bg-panel shadow-[0_18px_48px_rgba(0,0,0,0.5)]"
        role="dialog"
        aria-modal="true"
        aria-label={`Кривая: ${draft.Name}`}
      >
        <div className="flex items-center justify-between gap-2 border-b border-line px-3.5 py-2.5">
          <input
            value={draft.Name}
            onChange={(e) => setDraft((prev) => ({ ...prev, Name: e.target.value }))}
            aria-label="Название кривой"
            className="min-w-0 flex-1 rounded-lg border border-transparent bg-transparent px-1.5 py-0.5 text-[13.5px] font-medium text-ink outline-none focus:border-line focus:bg-surface"
          />
          <button
            type="button"
            onClick={onClose}
            aria-label="Закрыть"
            className="inline-flex size-7 items-center justify-center rounded-lg border-0 bg-transparent text-muted hover:bg-[var(--color-hover)] hover:text-ink"
          >
            ×
          </button>
        </div>

        <div className="flex flex-col gap-3 overflow-auto p-3.5">
          <div>
            <label className="mb-1 block text-[11px] text-faint">Источник температуры</label>
            <select
              value={draft.SelectedTempSource?.Identifier ?? ""}
              onChange={(e) => {
                const chosen = tempOptions.find(
                  (o) => o.id.toLowerCase() === e.target.value.toLowerCase(),
                );
                setDraft((prev) => ({
                  ...prev,
                  SelectedTempSource: chosen ? chosen.refObj : null,
                }));
              }}
              className="w-full rounded-[9px] border border-line bg-surface px-2.5 py-1.5 text-[12px] text-ink outline-none"
            >
              <option value="">Не выбран</option>
              {tempOptions.map((opt) => (
                <option key={opt.id} value={opt.id}>
                  {opt.temp != null ? `${Math.round(opt.temp)} °C · ` : ""}
                  {opt.label}
                </option>
              ))}
            </select>
          </div>

          <div className="rounded-xl border border-line bg-surface p-2">
            <svg
              ref={svgRef}
              viewBox={`0 0 ${W} ${H}`}
              className="h-[175px] w-full cursor-crosshair select-none touch-none"
              onPointerMove={handlePointerMove}
              onPointerUp={() => setDragIdx(null)}
              onPointerLeave={() => setDragIdx(null)}
              onClick={handleSvgClick}
            >
              {[0, 25, 50, 75, 100].map((pct) => (
                <g key={pct}>
                  <line
                    x1={PAD_L}
                    x2={W - PAD_R}
                    y1={toY(pct)}
                    y2={toY(pct)}
                    stroke="var(--color-line)"
                    strokeDasharray="2 3"
                  />
                  <text
                    x={PAD_L - 6}
                    y={toY(pct) + 3}
                    textAnchor="end"
                    fill="var(--color-faint)"
                    fontSize="9"
                    fontFamily="var(--font-mono)"
                  >
                    {pct}%
                  </text>
                </g>
              ))}
              {[0, 0.25, 0.5, 0.75, 1].map((frac) => {
                const t = Math.round(minT + (maxT - minT) * frac);
                return (
                  <text
                    key={frac}
                    x={toX(t)}
                    y={H - 8}
                    textAnchor="middle"
                    fill="var(--color-faint)"
                    fontSize="9"
                    fontFamily="var(--font-mono)"
                  >
                    {t}°
                  </text>
                );
              })}

              <polyline
                fill="none"
                stroke="var(--color-ink)"
                strokeWidth="2"
                strokeLinejoin="round"
                points={polylineCoords}
              />

              {liveTemp != null && liveOut != null ? (
                <circle
                  cx={toX(Math.max(minT, Math.min(maxT, liveTemp)))}
                  cy={toY(liveOut)}
                  r="4.5"
                  fill="var(--color-mid)"
                  stroke="var(--color-panel)"
                  strokeWidth="1.5"
                />
              ) : null}

              {points.map(([t, p], idx) => (
                <g key={idx}>
                  <circle
                    data-point-idx={idx}
                    cx={toX(t)}
                    cy={toY(p)}
                    r="6"
                    fill={dragIdx === idx ? "var(--color-mid)" : "var(--color-signal)"}
                    stroke="var(--color-panel)"
                    strokeWidth="2"
                    className="cursor-grab"
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      (e.target as Element).setPointerCapture?.(e.pointerId);
                      setDragIdx(idx);
                    }}
                    onDoubleClick={(e) => {
                      e.stopPropagation();
                      removePoint(idx);
                    }}
                  />
                </g>
              ))}
            </svg>
            <p className="mt-1 text-[10.5px] text-faint">
              {isLinearOnly
                ? "Линейная кривая: задайте мин/макс температуру и скорость ниже."
                : "Клик по графику — добавить точку · перетаскивание — изменить · двойной клик — удалить точку."}
            </p>
          </div>

          <div className="grid grid-cols-3 gap-2">
            <NumField
              label="Мин. °C"
              value={draft.MinimumTemperature}
              onChange={(v) => setDraft((p) => ({ ...p, MinimumTemperature: v }))}
            />
            <NumField
              label="Макс. °C"
              value={draft.MaximumTemperature}
              onChange={(v) => setDraft((p) => ({ ...p, MaximumTemperature: v }))}
            />
            <NumField
              label="Потолок %"
              value={draft.MaximumCommand ?? 100}
              min={0}
              max={100}
              onChange={(v) => setDraft((p) => ({ ...p, MaximumCommand: v }))}
            />
          </div>

          {isLinearOnly ? (
            <div className="grid grid-cols-2 gap-2">
              <NumField
                label="Мин. скорость %"
                value={draft.MinimumFanSpeed ?? 0}
                min={0}
                max={100}
                onChange={(v) => setDraft((p) => ({ ...p, MinimumFanSpeed: v }))}
              />
              <NumField
                label="Макс. скорость %"
                value={draft.MaximumFanSpeed ?? 100}
                min={0}
                max={100}
                onChange={(v) => setDraft((p) => ({ ...p, MaximumFanSpeed: v }))}
              />
            </div>
          ) : (
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11.5px] text-muted">Режим переходов</span>
              <div className="flex gap-1 rounded-lg bg-surface p-0.5">
                <button
                  type="button"
                  aria-pressed={draft.CommandMode === 0}
                  onClick={() => setDraft((p) => ({ ...p, CommandMode: 0 }))}
                  className="rounded-md px-2.5 py-1 text-[11px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                >
                  Плавная
                </button>
                <button
                  type="button"
                  aria-pressed={draft.CommandMode === 1}
                  onClick={() => setDraft((p) => ({ ...p, CommandMode: 1 }))}
                  className="rounded-md px-2.5 py-1 text-[11px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                >
                  Ступенями
                </button>
              </div>
            </div>
          )}

          <div className="rounded-xl border border-line bg-surface p-2.5">
            <p className="mb-2 text-[11px] font-medium text-muted">Гистерезис и отклик</p>
            <div className="grid grid-cols-2 gap-2">
              <NumField
                label="Гистерезис вверх °C"
                value={draft.HysteresisConfig.HysteresisValueUp}
                min={0}
                max={15}
                onChange={(v) =>
                  setDraft((p) => ({
                    ...p,
                    HysteresisConfig: { ...p.HysteresisConfig, HysteresisValueUp: v },
                  }))
                }
              />
              <NumField
                label="Гистерезис вниз °C"
                value={draft.HysteresisConfig.HysteresisValueDown}
                min={0}
                max={15}
                onChange={(v) =>
                  setDraft((p) => ({
                    ...p,
                    HysteresisConfig: { ...p.HysteresisConfig, HysteresisValueDown: v },
                  }))
                }
              />
              <NumField
                label="Отклик вверх (с)"
                value={draft.HysteresisConfig.ResponseTimeUp}
                min={0}
                max={30}
                onChange={(v) =>
                  setDraft((p) => ({
                    ...p,
                    HysteresisConfig: { ...p.HysteresisConfig, ResponseTimeUp: v },
                  }))
                }
              />
              <NumField
                label="Отклик вниз (с)"
                value={draft.HysteresisConfig.ResponseTimeDown}
                min={0}
                max={30}
                onChange={(v) =>
                  setDraft((p) => ({
                    ...p,
                    HysteresisConfig: { ...p.HysteresisConfig, ResponseTimeDown: v },
                  }))
                }
              />
            </div>
          </div>
        </div>

        <div className="flex items-center justify-between gap-2 border-t border-line px-3.5 py-2.5">
          {onDelete ? (
            <button
              type="button"
              onClick={onDelete}
              className="rounded-lg border border-line bg-surface px-3 py-1.5 text-[11.5px] text-warn-soft hover:bg-[var(--color-hover)]"
            >
              Удалить
            </button>
          ) : (
            <span />
          )}
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-line bg-surface px-3 py-1.5 text-[11.5px] text-muted hover:text-ink"
            >
              Отмена
            </button>
            <button
              type="button"
              onClick={() => onSave(draft)}
              className="rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-raised px-3.5 py-1.5 text-[11.5px] font-medium text-ink hover:bg-[var(--color-hover-strong)]"
            >
              Сохранить
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function NumField({
  label,
  value,
  min = -20,
  max = 150,
  onChange,
}: {
  label: string;
  value: number;
  min?: number;
  max?: number;
  onChange: (val: number) => void;
}) {
  return (
    <label className="block">
      <span className="mb-1 block text-[10.5px] text-faint">{label}</span>
      <input
        type="number"
        min={min}
        max={max}
        value={value}
        onChange={(e) => {
          const n = Number.parseFloat(e.target.value);
          if (Number.isFinite(n)) onChange(n);
        }}
        className="w-full rounded-lg border border-line bg-panel px-2 py-1 font-mono text-[11.5px] text-ink outline-none"
      />
    </label>
  );
}
