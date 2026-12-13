import { Fragment, useId, type CSSProperties, type Ref } from "react";

import type { DockPrefs } from "@shared/model/types";
import {
  SAMPLE_DOCK_LOAD_HISTORY,
  SAMPLE_DOCK_LOAD_METRICS,
  type DockLoadHistory,
  type DockLoadMetric,
  type DockLoadMetricId,
} from "./sensors-summary";
import { deriveDockThemeVars } from "./themes";
import "./dock.css";

type Props = {
  prefs: DockPrefs;
  metrics?: DockLoadMetric[];
  history?: DockLoadHistory;
  interactive: boolean;
  side?: boolean;
  isOpen?: boolean;
  activeMetric?: DockLoadMetricId | null;
  onOpenMetric?: (metricId: DockLoadMetricId) => void;
  barRef?: Ref<HTMLDivElement>;
};

export function DockSensorsBar({
  prefs,
  metrics = SAMPLE_DOCK_LOAD_METRICS,
  history = SAMPLE_DOCK_LOAD_HISTORY,
  interactive,
  side = false,
  isOpen = false,
  activeMetric = null,
  onOpenMetric,
  barRef,
}: Props) {
  const themeVars = deriveDockThemeVars(prefs);
  const compact = prefs.height < 44;
  const dockStyle = {
    ...themeVars,
    "--dock-h": `${prefs.height}px`,
    "--dock-icon": `${prefs.icon}px`,
    "--dock-radius": `${prefs.radius}px`,
    "--dock-gap": `${prefs.gap}px`,
    "--dock-alpha": String(prefs.opacity / 100),
  } as CSSProperties;

  return (
    <div
      ref={barRef}
      className={`dock is-sensors${prefs.blur ? " is-blur" : ""}${interactive ? "" : " is-preview"}${side ? " is-side" : ""}${compact ? " is-compact" : ""}${isOpen ? " is-open" : ""}`}
      style={dockStyle}
      onContextMenu={(event) => event.preventDefault()}
    >
      {metrics.map((metric, idx) => {
        const isActive = activeMetric === metric.id;
        return (
          <Fragment key={metric.id}>
            {idx > 0 ? <i className="dock-sensor-sep" aria-hidden="true" /> : null}
            {interactive && onOpenMetric ? (
              <button
                type="button"
                className={`dock-sensor-cell${isActive ? " is-active" : ""}`}
                title={metric.tooltip}
                aria-label={metric.tooltip}
                aria-pressed={isActive}
                onClick={() => onOpenMetric(metric.id)}
              >
                <MiniSparkline
                  points={history[metric.id] ?? []}
                  accent={metric.accent}
                  fixedMax={metric.graphMax}
                />
                <div className="dock-sensor-content">
                  <div className="dock-sensor-head">
                    <i
                      className="dock-sensor-dot"
                      style={{ background: metric.accent }}
                      aria-hidden="true"
                    />
                    <span className="dock-sensor-label">{metric.label}</span>
                  </div>
                  <div className="dock-sensor-val">
                    <b>{metric.primary}</b>
                    {metric.unit ? <span className="dock-sensor-unit">{metric.unit}</span> : null}
                  </div>
                  {!compact && metric.subline ? (
                    <div className="dock-sensor-sub">{metric.subline}</div>
                  ) : null}
                </div>
              </button>
            ) : (
              <div
                className="dock-sensor-cell"
                title={metric.tooltip}
                aria-label={metric.tooltip}
              >
                <MiniSparkline
                  points={history[metric.id] ?? []}
                  accent={metric.accent}
                  fixedMax={metric.graphMax}
                />
                <div className="dock-sensor-content">
                  <div className="dock-sensor-head">
                    <i
                      className="dock-sensor-dot"
                      style={{ background: metric.accent }}
                      aria-hidden="true"
                    />
                    <span className="dock-sensor-label">{metric.label}</span>
                  </div>
                  <div className="dock-sensor-val">
                    <b>{metric.primary}</b>
                    {metric.unit ? <span className="dock-sensor-unit">{metric.unit}</span> : null}
                  </div>
                  {!compact && metric.subline ? (
                    <div className="dock-sensor-sub">{metric.subline}</div>
                  ) : null}
                </div>
              </div>
            )}
          </Fragment>
        );
      })}
    </div>
  );
}

function MiniSparkline({
  points,
  accent,
  fixedMax,
}: {
  points: number[];
  accent: string;
  fixedMax: number | null;
}) {
  const gradId = useId();
  if (points.length < 2) return null;

  const w = 80;
  const h = 36;
  const min = 0;
  const peak = fixedMax ?? Math.max(...points, 1);
  const span = Math.max(peak - min, 0.001);

  const coords = points.map((val, idx) => {
    const x = (idx / Math.max(points.length - 1, 1)) * w;
    const norm = Math.max(0, Math.min(1, (val - min) / span));
    const y = h - 2 - norm * (h - 6);
    return { x, y };
  });

  const linePath = coords
    .map((pt, i) => `${i === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
    .join(" ");
  const areaPath = `${linePath} L${w.toFixed(1)},${h.toFixed(1)} L0,${h.toFixed(1)} Z`;

  return (
    <svg
      className="dock-sensor-spark"
      viewBox={`0 0 ${w} ${h}`}
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={accent} stopOpacity="0.24" />
          <stop offset="100%" stopColor={accent} stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d={areaPath} fill={`url(#${gradId})`} />
      <path
        d={linePath}
        fill="none"
        stroke={accent}
        strokeWidth="1.35"
        strokeLinecap="round"
        strokeLinejoin="round"
        vectorEffect="non-scaling-stroke"
        opacity="0.72"
      />
    </svg>
  );
}
