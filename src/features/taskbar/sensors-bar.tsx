import { Fragment, useCallback, useId, useRef, type CSSProperties, type Ref } from "react";

import type { DockPrefs, ShellBlockSettings } from "@shared/model/types";
import { DockNotchBody, type DockNotchJoin } from "./dock-notch";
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
  settings?: ShellBlockSettings;
  interactive: boolean;
  side?: boolean;
  isOpen?: boolean;
  activeMetric?: DockLoadMetricId | null;
  onOpenMetric?: (metricId: DockLoadMetricId) => void;
  barRef?: Ref<HTMLDivElement>;
  className?: string;
  style?: CSSProperties;
  width?: number;
  height?: number;
  notchJoin?: DockNotchJoin;
};

export function DockSensorsBar({
  prefs,
  metrics = SAMPLE_DOCK_LOAD_METRICS,
  history = SAMPLE_DOCK_LOAD_HISTORY,
  settings,
  interactive,
  side = false,
  isOpen = false,
  activeMetric = null,
  onOpenMetric,
  barRef,
  className,
  style,
  width,
  height,
  notchJoin,
}: Props) {
  const themeVars = deriveDockThemeVars(prefs);
  const isFluid = Boolean(width);
  const isCard = Boolean(height && height >= 88);
  const isRows = Boolean(isCard && settings?.cardLayout === "rows");
  const showDetails = Boolean(isCard && height && height >= 165);
  const compact = !isCard && (Boolean(settings?.compact) || prefs.height < 44);
  const showSparklines = settings?.showSparklines !== false;
  const showSubline = settings?.showSubline !== false;
  const allowedMetrics = settings?.metrics;
  const visibleMetrics =
    allowedMetrics && allowedMetrics.length > 0
      ? allowedMetrics
          .map((id) => {
            const live = metrics.find((m) => m.id === id);
            if (live) return live;
            const sample = SAMPLE_DOCK_LOAD_METRICS.find((m) => m.id === id);
            if (!sample) return null;
            if (!interactive) return sample;
            return {
              ...sample,
              primary: "—",
              unit: undefined,
              subline: "нет датчика",
              details: [],
              tooltip: `${sample.label}: нет данных датчиков`,
              graphValue: 0,
              available: false,
            };
          })
          .filter((m): m is DockLoadMetric => Boolean(m))
      : metrics;

  const dockStyle = {
    ...themeVars,
    "--dock-h": `${height ?? prefs.height}px`,
    "--dock-icon": `${prefs.icon}px`,
    "--dock-radius": `${prefs.radius}px`,
    "--dock-gap": `${prefs.gap}px`,
    "--dock-alpha": String(prefs.opacity / 100),
    ...style,
  } as CSSProperties;

  const hostRef = useRef<HTMLDivElement | null>(null);
  const attachRef = useCallback(
    (node: HTMLDivElement | null) => {
      hostRef.current = node;
      if (typeof barRef === "function") barRef(node);
      else if (barRef && "current" in barRef) {
        (barRef as { current: HTMLDivElement | null }).current = node;
      }
    },
    [barRef],
  );
  const isNotch = prefs.style === "notch" && !isCard;

  const cells = visibleMetrics.map((metric, idx) => {
        const isActive = activeMetric === metric.id;
        const inner = (
          <>
            {showSparklines ? (
              <MiniSparkline
                points={history[metric.id] ?? []}
                accent={metric.accent}
                fixedMax={metric.graphMax}
              />
            ) : null}
            <div className="dock-sensor-content">
              <div>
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
                {!compact && showSubline && metric.subline ? (
                  <div className="dock-sensor-sub">{metric.subline}</div>
                ) : null}
              </div>
              {showDetails && metric.details.length > 0 ? (
                <div className="dock-sensor-details">
                  {metric.details.slice(0, 2).map((row) => (
                    <div key={row.label} className="dock-sensor-detail-row">
                      <span>{row.label}</span>
                      <b>{row.value}</b>
                    </div>
                  ))}
                </div>
              ) : null}
            </div>
          </>
        );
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
                {inner}
              </button>
            ) : (
              <div
                className="dock-sensor-cell"
                title={metric.tooltip}
                aria-label={metric.tooltip}
              >
                {inner}
              </div>
            )}
          </Fragment>
        );
      });

  return (
    <div
      ref={attachRef}
      className={`dock is-sensors${prefs.blur ? " is-blur" : ""}${interactive ? "" : " is-preview"}${side ? " is-side" : ""}${compact ? " is-compact" : ""}${isFluid ? " is-fluid" : ""}${isCard ? " is-card" : ""}${isRows ? " is-rows" : ""}${isOpen ? " is-open" : ""}${isNotch ? " is-notch" : ""}${className ? ` ${className}` : ""}`}
      style={dockStyle}
      onContextMenu={(event) => event.preventDefault()}
    >
      {isNotch ? (
        <DockNotchBody
          hostRef={hostRef}
          edge={prefs.appsEdge}
          radius={prefs.radius}
          interactive={interactive}
          join={notchJoin}
        >
          {cells}
        </DockNotchBody>
      ) : (
        cells
      )}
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
