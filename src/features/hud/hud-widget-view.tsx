import type { CSSProperties } from "react";

import type {
  HudStyle,
  HudTelemetrySnapshot,
  HudWidget,
  HwMonSnapshot,
  HwSensor,
} from "@shared/model/types";
import {
  categoryAccent,
  formatHudSensorValue,
  formatSessionTimer,
  hexToRgba,
  resolveHudSensor,
} from "./model";

type Props = {
  widget: HudWidget;
  style: HudStyle;
  telemetry: HudTelemetrySnapshot;
  hwmon: HwMonSnapshot;
  getSensorHistory: (sensorId: string) => number[];
};

function sensorToneColor(
  sensor: HwSensor | null,
  warnAt: number | undefined,
  critAt: number | undefined,
  style: HudStyle,
): string | undefined {
  if (!sensor || sensor.value == null || !Number.isFinite(sensor.value)) return undefined;
  const v = sensor.value;
  if (critAt != null && v >= critAt) return "#f87171";
  if (warnAt != null && v >= warnAt) return "#fbbf24";
  if (sensor.sensorType === "Temperature") {
    if (v >= style.thresholds.tempCrit) return "#f87171";
    if (v >= style.thresholds.tempWarn) return "#fbbf24";
  } else if (sensor.sensorType === "Load" && v >= style.thresholds.loadWarn) {
    return "#fbbf24";
  }
  return undefined;
}

function MiniLineGraph({
  values,
  color,
  spikeAt,
  mode,
}: {
  values: number[];
  color: string;
  spikeAt?: number;
  mode: "line" | "bars" | "sparkline";
}) {
  const pts = values.length > 0 ? values : [0, 0];
  const max = Math.max(...pts, spikeAt ?? 16.7, 1);
  const min = mode === "sparkline" ? Math.min(...pts) : 0;
  const span = Math.max(max - min, 1);
  const w = 220;
  const h = 36;

  if (mode === "bars") {
    const count = Math.min(pts.length, 48);
    const slice = pts.slice(-count);
    const barW = w / Math.max(count, 1);
    return (
      <svg viewBox={`0 0 ${w} ${h}`} className="h-full w-full overflow-visible" preserveAspectRatio="none">
        {slice.map((val, idx) => {
          const norm = Math.min(1, Math.max(0.06, (val - min) / span));
          const bh = norm * h;
          const isSpike = spikeAt != null && val >= spikeAt;
          return (
            <rect
              key={idx}
              x={idx * barW + 0.5}
              y={h - bh}
              width={Math.max(1, barW - 1)}
              height={bh}
              rx={0.6}
              fill={isSpike ? "#f87171" : color}
              opacity={isSpike ? 0.95 : 0.8}
            />
          );
        })}
      </svg>
    );
  }

  const coords = pts.map((val, idx) => {
    const x = pts.length === 1 ? w : (idx / (pts.length - 1)) * w;
    const norm = Math.min(1, Math.max(0, (val - min) / span));
    const y = h - norm * (h - 4) - 2;
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });

  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="h-full w-full overflow-visible" preserveAspectRatio="none">
      <polyline
        fill="none"
        stroke={color}
        strokeWidth="1.6"
        strokeLinejoin="round"
        strokeLinecap="round"
        points={coords.join(" ")}
      />
    </svg>
  );
}

export function HudWidgetView({
  widget,
  style,
  telemetry,
  hwmon,
  getSensorHistory,
}: Props) {
  const ov = widget.styleOverride;
  const bgOpacity = ov?.bgOpacity ?? style.bgOpacity;
  const bgColor = ov?.bgColor ?? style.bgColor;
  const borderRadius = ov?.borderRadius ?? style.borderRadius;
  const fontSize = ov?.fontSize ?? style.fontSize;
  const textShadow = ov?.textShadow ?? style.textShadow;

  const boxStyle: CSSProperties = {
    backgroundColor: hexToRgba(bgColor, bgOpacity),
    borderRadius: `${borderRadius}px`,
    padding: `${Math.max(4, style.padding * 0.7)}px ${style.padding}px`,
    border:
      style.borderOpacity > 0
        ? `1px solid rgba(255, 255, 255, ${style.borderOpacity})`
        : "none",
    fontSize: `${fontSize}px`,
    textShadow: textShadow ? "0 1px 2px rgba(0, 0, 0, 0.92), 0 0 6px rgba(0, 0, 0, 0.65)" : "none",
    width: "100%",
    height: "100%",
    color: "#f4f4f5",
  };

  if (widget.kind === "fps") {
    const opt = widget.fps ?? {
      showFps: true,
      showAvg: false,
      showMin: false,
      showMax: false,
      showLow1: true,
      showLow01: false,
      showFrametime: true,
      showApi: true,
      showProcess: false,
      graphMode: "line",
      compactRow: false,
    };
    const accent = ov?.accent ?? style.accentFps;
    const isSpike =
      telemetry.frametimeMs > 0 && telemetry.frametimeMs >= style.thresholds.frametimeSpikeMs;

    if (opt.compactRow) {
      return (
        <div
          style={boxStyle}
          className="flex items-center justify-between gap-2.5 overflow-hidden font-mono tabular-nums leading-none"
        >
          <div className="flex items-baseline gap-1.5">
            <span style={{ color: accent }} className="font-semibold">
              {opt.showApi && telemetry.graphicsApi ? telemetry.graphicsApi : "FPS"}
            </span>
            <span className="font-bold text-[1.15em]">
              {telemetry.fps > 0 ? Math.round(telemetry.fps) : "—"}
            </span>
          </div>
          {opt.showLow1 && (
            <span className="text-[0.88em] text-white/80">
              1% {telemetry.low1Fps > 0 ? Math.round(telemetry.low1Fps) : "—"}
            </span>
          )}
          {opt.showFrametime && (
            <span
              className="text-[0.88em]"
              style={{ color: isSpike ? "#f87171" : "rgba(255,255,255,0.82)" }}
            >
              {telemetry.frametimeMs > 0 ? `${telemetry.frametimeMs.toFixed(1)}ms` : "—"}
            </span>
          )}
        </div>
      );
    }

    const statItems: { label: string; value: string }[] = [];
    if (opt.showAvg) statItems.push({ label: "AVG", value: telemetry.avgFps > 0 ? `${Math.round(telemetry.avgFps)}` : "—" });
    if (opt.showMin) statItems.push({ label: "MIN", value: telemetry.minFps > 0 ? `${Math.round(telemetry.minFps)}` : "—" });
    if (opt.showMax) statItems.push({ label: "MAX", value: telemetry.maxFps > 0 ? `${Math.round(telemetry.maxFps)}` : "—" });
    if (opt.showLow1) statItems.push({ label: "1%", value: telemetry.low1Fps > 0 ? `${Math.round(telemetry.low1Fps)}` : "—" });
    if (opt.showLow01) statItems.push({ label: "0.1%", value: telemetry.low01Fps > 0 ? `${Math.round(telemetry.low01Fps)}` : "—" });

    return (
      <div
        style={boxStyle}
        className="flex flex-col justify-between gap-1 overflow-hidden font-mono tabular-nums leading-tight"
      >
        <div className="flex items-baseline justify-between gap-2">
          <div className="flex items-baseline gap-1.5">
            {opt.showFps && (
              <>
                <span style={{ color: accent }} className="text-[1.45em] font-bold leading-none">
                  {telemetry.fps > 0 ? Math.round(telemetry.fps) : "—"}
                </span>
                <span className="text-[0.8em] uppercase tracking-wider text-white/65">
                  {opt.showApi && telemetry.graphicsApi ? telemetry.graphicsApi : "FPS"}
                </span>
              </>
            )}
          </div>
          {opt.showFrametime && (
            <span
              className="text-[0.95em] font-medium"
              style={{ color: isSpike ? "#f87171" : "rgba(255,255,255,0.88)" }}
            >
              {telemetry.frametimeMs > 0 ? `${telemetry.frametimeMs.toFixed(1)} ms` : "— ms"}
            </span>
          )}
        </div>

        {opt.showProcess && telemetry.targetProcess && (
          <div className="truncate text-[0.78em] text-white/55">{telemetry.targetProcess}</div>
        )}

        {statItems.length > 0 && (
          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[0.82em] text-white/80">
            {statItems.map((st) => (
              <span key={st.label}>
                <span className="text-white/50">{st.label} </span>
                <span className="font-medium">{st.value}</span>
              </span>
            ))}
          </div>
        )}

        {opt.graphMode !== "none" && (
          <div className="mt-0.5 h-8 w-full flex-1 min-h-[22px]">
            <MiniLineGraph
              values={telemetry.frametimeHistory}
              color={accent}
              spikeAt={style.thresholds.frametimeSpikeMs}
              mode={opt.graphMode === "bars" ? "bars" : "line"}
            />
          </div>
        )}
      </div>
    );
  }

  if (widget.kind === "hardware") {
    const opt = widget.hardware ?? { category: "cpu", layout: "row", items: [] };
    const accent = ov?.accent ?? categoryAccent(opt.category, style);

    if (opt.layout === "list") {
      return (
        <div
          style={boxStyle}
          className="flex flex-col justify-center gap-1 overflow-hidden font-mono tabular-nums leading-tight"
        >
          <div style={{ color: accent }} className="text-[0.82em] font-semibold uppercase tracking-wide">
            {widget.title}
          </div>
          {opt.items.map((item) => {
            const sensor = resolveHudSensor(item, hwmon);
            const tone = sensorToneColor(sensor, item.warnAt, item.critAt, style);
            return (
              <div key={item.id} className="flex items-center justify-between gap-2 text-[0.92em]">
                <span className="truncate text-white/65">
                  {item.label || sensor?.name || item.autoRole || "Датчик"}
                </span>
                <span style={{ color: tone }} className="font-medium">
                  {formatHudSensorValue(sensor, item.showUnit)}
                </span>
              </div>
            );
          })}
        </div>
      );
    }

    if (opt.layout === "grid") {
      return (
        <div
          style={boxStyle}
          className="flex flex-col justify-center gap-1 overflow-hidden font-mono tabular-nums leading-tight"
        >
          <div className="flex items-center justify-between gap-2">
            <span style={{ color: accent }} className="text-[0.85em] font-semibold uppercase">
              {widget.title}
            </span>
            <div className="flex flex-wrap items-center justify-end gap-x-2.5 gap-y-0.5">
              {opt.items.map((item) => {
                const sensor = resolveHudSensor(item, hwmon);
                const tone = sensorToneColor(sensor, item.warnAt, item.critAt, style);
                return (
                  <span key={item.id} className="whitespace-nowrap text-[0.92em]">
                    {item.label ? <span className="mr-1 text-white/55">{item.label}</span> : null}
                    <span style={{ color: tone }} className="font-medium">
                      {formatHudSensorValue(sensor, item.showUnit)}
                    </span>
                  </span>
                );
              })}
            </div>
          </div>
        </div>
      );
    }

    // Compact row layout: `GPU  64°C  98%  285W`
    return (
      <div
        style={boxStyle}
        className="flex items-center justify-between gap-2 overflow-hidden font-mono tabular-nums leading-none"
      >
        <span style={{ color: accent }} className="shrink-0 font-semibold uppercase">
          {widget.title}
        </span>
        <div className="flex items-center gap-2.5 overflow-hidden">
          {opt.items.map((item) => {
            const sensor = resolveHudSensor(item, hwmon);
            const tone = sensorToneColor(sensor, item.warnAt, item.critAt, style);
            return (
              <span key={item.id} className="whitespace-nowrap">
                {item.label ? <span className="mr-1 text-[0.85em] text-white/55">{item.label}</span> : null}
                <span style={{ color: tone }} className="font-medium">
                  {formatHudSensorValue(sensor, item.showUnit)}
                </span>
              </span>
            );
          })}
        </div>
      </div>
    );
  }

  if (widget.kind === "graph") {
    const opt = widget.graph ?? {
      source: "frametime",
      mode: "line",
      label: "Frametime",
    };
    const sensor =
      opt.source === "sensor"
        ? resolveHudSensor({ sensorId: opt.sensorId, autoRole: opt.autoRole }, hwmon)
        : null;
    const color = ov?.accent ?? opt.color ?? style.accentFps;
    const values =
      opt.source === "frametime"
        ? telemetry.frametimeHistory
        : sensor
          ? getSensorHistory(sensor.id)
          : [];
    const currentText =
      opt.source === "frametime"
        ? telemetry.frametimeMs > 0
          ? `${telemetry.frametimeMs.toFixed(1)} ms`
          : "—"
        : formatHudSensorValue(sensor, true);

    const barMax = opt.max ?? (sensor?.sensorType === "Temperature" ? 100 : 100);
    const barMin = opt.min ?? 0;
    const currentNum =
      opt.source === "frametime" ? telemetry.frametimeMs : (sensor?.value ?? 0);
    const pct = Math.min(100, Math.max(0, ((currentNum - barMin) / Math.max(barMax - barMin, 1)) * 100));

    return (
      <div
        style={boxStyle}
        className="flex flex-col justify-between gap-1 overflow-hidden font-mono tabular-nums leading-tight"
      >
        <div className="flex items-center justify-between gap-2 text-[0.85em]">
          <span className="truncate text-white/75">{opt.label || widget.title}</span>
          <span style={{ color }} className="font-semibold">
            {currentText}
          </span>
        </div>
        {opt.mode === "bar" ? (
          <div className="h-2.5 w-full overflow-hidden rounded-full bg-white/15">
            <div
              className="h-full rounded-full transition-[width] duration-150"
              style={{ width: `${pct}%`, backgroundColor: color }}
            />
          </div>
        ) : (
          <div className="h-9 w-full flex-1 min-h-[22px]">
            <MiniLineGraph
              values={values}
              color={color}
              spikeAt={opt.source === "frametime" ? style.thresholds.frametimeSpikeMs : undefined}
              mode={opt.mode === "sparkline" ? "sparkline" : "line"}
            />
          </div>
        )}
      </div>
    );
  }

  // system mini-block
  const opt = widget.system ?? {
    showClock: true,
    showSessionTimer: true,
    showProcess: true,
    showApi: true,
  };
  const accent = ov?.accent ?? style.accentSys;
  const nowStr = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

  return (
    <div
      style={boxStyle}
      className="flex items-center justify-between gap-2.5 overflow-hidden font-mono tabular-nums leading-none"
    >
      <div className="flex items-center gap-2 overflow-hidden">
        {opt.showClock && (
          <span style={{ color: accent }} className="font-semibold">
            {nowStr}
          </span>
        )}
        {opt.showSessionTimer && (
          <span className="text-[0.88em] text-white/75">
            {formatSessionTimer(telemetry.sessionSecs)}
          </span>
        )}
      </div>
      <div className="flex items-center gap-2 overflow-hidden text-[0.85em] text-white/65">
        {opt.showProcess && telemetry.targetProcess && (
          <span className="truncate max-w-[140px]">{telemetry.targetProcess}</span>
        )}
        {opt.showApi && telemetry.graphicsApi && (
          <span style={{ color: accent }} className="shrink-0">
            {telemetry.graphicsApi}
          </span>
        )}
      </div>
    </div>
  );
}
