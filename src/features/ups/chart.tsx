import { memo, useEffect, useMemo, useRef, useState, type PointerEvent } from "react";

import type { UpsSample } from "@shared/lib/ups-history";
import { UPS_GAP_MS } from "@shared/lib/ups-history";
import {
  chartHover,
  chartRuns,
  downsample,
  formatHoverTime,
  timelineTicks,
  type UpsPoint,
} from "@shared/lib/ups-series";

type Pick = (sample: UpsSample) => number | null;

export type UpsChartHover =
  | { kind: "point"; point: UpsPoint; label: string; time: string }
  | { kind: "gap"; at: number; time: string };

export const UpsChart = memo(function UpsChart({
  samples,
  pick,
  pickAux,
  formatPoint,
  height,
  maxPoints,
  timeline = "none",
  interactive = false,
  tooltip = false,
  onHover,
}: {
  samples: UpsSample[];
  pick: Pick;
  pickAux?: Pick;
  formatPoint?: (point: UpsPoint) => string;
  height: number;
  maxPoints: number;
  timeline?: "none" | "compact" | "full";
  interactive?: boolean;
  tooltip?: boolean;
  onHover?: (hover: UpsChartHover | null) => void;
}) {
  const [pointer, setPointer] = useState<{ ratio: number; width: number } | null>(null);
  const onHoverRef = useRef(onHover);
  onHoverRef.current = onHover;
  const lastHoverKeyRef = useRef<string | null>(null);

  const { runs, flat, min, max, t0, t1, span } = useMemo(() => {
    const nextRuns = chartRuns(pointsOf(samples, pick, pickAux), UPS_GAP_MS).map((run) =>
      downsample(run, maxPoints),
    );
    const nextFlat = nextRuns.flat();
    let lo = 0;
    let hi = 1;
    if (nextFlat.length > 0) {
      lo = Math.min(...nextFlat.map((point) => point.value));
      hi = Math.max(...nextFlat.map((point) => point.value));
      if (lo === hi) {
        lo -= 1;
        hi += 1;
      } else {
        const pad = (hi - lo) * 0.08;
        lo -= pad;
        hi += pad;
      }
    }
    const start = nextFlat[0]?.at ?? 0;
    const end = nextFlat[nextFlat.length - 1]?.at ?? start;
    return {
      runs: nextRuns,
      flat: nextFlat,
      min: lo,
      max: hi,
      t0: start,
      t1: end,
      span: Math.max(end - start, 1),
    };
  }, [samples, pick, pickAux, maxPoints]);

  const ticks = useMemo(() => {
    if (flat.length === 0 || timeline === "none") return [];
    return timelineTicks(t0, t1, timeline === "full" ? 5 : 2);
  }, [flat.length, timeline, t0, t1]);

  const hoverTarget = useMemo(() => {
    if (!interactive || !pointer || flat.length === 0) return null;
    return chartHover(runs, flat, pointer.ratio, pointer.width);
  }, [interactive, pointer, runs, flat]);

  const hoverPayload = useMemo<UpsChartHover | null>(() => {
    if (!hoverTarget) return null;
    if (hoverTarget.kind === "point") {
      return {
        kind: "point",
        point: hoverTarget.point,
        label: formatPoint ? formatPoint(hoverTarget.point) : String(hoverTarget.point.value),
        time: formatHoverTime(hoverTarget.point.at, t0, t1),
      };
    }
    return {
      kind: "gap",
      at: hoverTarget.at,
      time: formatHoverTime(hoverTarget.at, t0, t1),
    };
  }, [hoverTarget, formatPoint, t0, t1]);

  const hoverKey = !hoverPayload
    ? null
    : hoverPayload.kind === "point"
      ? `p:${hoverPayload.point.at}:${hoverPayload.label}:${hoverPayload.time}`
      : `g:${hoverPayload.at}:${hoverPayload.time}`;

  useEffect(() => {
    if (lastHoverKeyRef.current === hoverKey) return;
    lastHoverKeyRef.current = hoverKey;
    onHoverRef.current?.(hoverPayload);
  }, [hoverKey, hoverPayload]);

  useEffect(() => {
    return () => {
      if (lastHoverKeyRef.current !== null) {
        lastHoverKeyRef.current = null;
        onHoverRef.current?.(null);
      }
    };
  }, []);

  if (flat.length === 0) {
    return <p className="m-0 text-[11px] text-faint">Нет точек</p>;
  }

  const width = 320;
  const handlePointerMove = interactive
    ? (event: PointerEvent<HTMLDivElement>) => {
        const rect = event.currentTarget.getBoundingClientRect();
        if (rect.width <= 0) return;
        const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
        setPointer({ ratio, width: rect.width });
      }
    : undefined;
  const clearPointer = interactive ? () => setPointer(null) : undefined;

  const xPct = hoverTarget ? hoverTarget.xRatio * 100 : 0;
  const yPct =
    hoverTarget?.kind === "point"
      ? (yOf(hoverTarget.point.value, height, min, max) / height) * 100
      : 50;
  const tooltipAtBottom = hoverTarget?.kind === "point" && yPct < 36;

  return (
    <div className="w-full">
      <div
        className={["relative w-full select-none", interactive ? "cursor-crosshair" : ""].join(" ")}
        style={{ height }}
        onPointerMove={handlePointerMove}
        onPointerLeave={clearPointer}
        onPointerCancel={clearPointer}
      >
        <svg
          viewBox={`0 0 ${width} ${height}`}
          preserveAspectRatio="none"
          className="block h-full w-full"
          aria-hidden="true"
        >
          {timeline === "full"
            ? ticks
                .filter((tick) => tick.ratio > 0 && tick.ratio < 1)
                .map((tick) => {
                  const x = (tick.ratio * width).toFixed(1);
                  return (
                    <line
                      key={tick.at}
                      x1={x}
                      y1={0}
                      x2={x}
                      y2={height}
                      stroke="var(--color-line)"
                      strokeOpacity="0.55"
                      strokeWidth="1"
                      vectorEffect="non-scaling-stroke"
                    />
                  );
                })
            : null}
          {runs.map((run) => (
            <polyline
              key={run[0]?.at ?? 0}
              fill="none"
              stroke="var(--color-ink)"
              strokeWidth="1.6"
              strokeLinejoin="round"
              strokeLinecap="round"
              vectorEffect="non-scaling-stroke"
              points={linePoints(run, flat.length === 1, width, height, t0, span, min, max)}
            />
          ))}
        </svg>

        {hoverTarget ? (
          <>
            <span
              aria-hidden="true"
              className={[
                "pointer-events-none absolute top-0 bottom-0",
                hoverTarget.kind === "point"
                  ? "w-px bg-muted/65"
                  : "w-0 border-l border-dashed border-faint/70",
              ].join(" ")}
              style={{ left: `${xPct}%` }}
            />
            {hoverTarget.kind === "point" ? (
              <span
                aria-hidden="true"
                className={[
                  "pointer-events-none absolute -translate-x-1/2 -translate-y-1/2 rounded-full border-surface bg-ink",
                  timeline === "full" ? "size-2.5 border-2" : "size-2 border-[1.5px]",
                ].join(" ")}
                style={{ left: `${xPct}%`, top: `${yPct}%` }}
              />
            ) : null}
            {tooltip && hoverPayload ? (
              <div
                className={[
                  "pointer-events-none absolute z-10 flex items-baseline gap-1.5 whitespace-nowrap rounded-[7px] border border-line bg-panel/95 px-2 py-1 font-mono text-[11px] leading-none shadow-[0_6px_18px_rgba(0,0,0,0.32)] tabular-nums",
                  tooltipAtBottom ? "bottom-1.5" : "top-1.5",
                ].join(" ")}
                style={{ left: `${xPct}%`, transform: `translateX(-${xPct}%)` }}
              >
                {hoverPayload.kind === "point" ? (
                  <span className="font-[520] text-ink">{hoverPayload.label}</span>
                ) : (
                  <span className="text-muted">Нет данных</span>
                )}
                <span className="text-faint">{hoverPayload.time}</span>
              </div>
            ) : null}
          </>
        ) : null}
      </div>

      {ticks.length > 0 && timeline === "full" ? (
        <div className="relative mt-2 h-4 border-t border-line/70 pt-1.5 select-none">
          {ticks.map((tick, index) => {
            const alignClass =
              index === 0
                ? ""
                : index === ticks.length - 1 && ticks.length > 1
                  ? "-translate-x-full"
                  : "-translate-x-1/2";
            const notchAlign =
              index === ticks.length - 1 && ticks.length > 1 ? "-translate-x-px" : "";
            return (
              <div key={`${tick.ratio}-${tick.label}`}>
                <span
                  aria-hidden="true"
                  className={["absolute top-0 h-1 w-px bg-line", notchAlign].join(" ")}
                  style={{ left: `${tick.ratio * 100}%` }}
                />
                <span
                  className={[
                    "absolute top-1.5 font-mono text-[10px] leading-none whitespace-nowrap text-faint tabular-nums",
                    alignClass,
                  ].join(" ")}
                  style={{ left: `${tick.ratio * 100}%` }}
                >
                  {tick.label}
                </span>
              </div>
            );
          })}
        </div>
      ) : null}

      {ticks.length > 0 && timeline === "compact" ? (
        <div className="mt-1 flex items-center justify-between gap-1 font-mono text-[10px] leading-none text-faint tabular-nums select-none">
          {ticks.length === 1 ? (
            <span>{ticks[0]!.label}</span>
          ) : (
            <>
              <span>{ticks[0]!.label}</span>
              <span>{ticks[ticks.length - 1]!.label}</span>
            </>
          )}
        </div>
      ) : null}
    </div>
  );
});

function yOf(value: number, height: number, min: number, max: number) {
  return height - ((value - min) / (max - min)) * height;
}

function linePoints(
  run: UpsPoint[],
  alone: boolean,
  width: number,
  height: number,
  t0: number,
  span: number,
  min: number,
  max: number,
) {
  if (alone && run[0]) {
    const y = yOf(run[0].value, height, min, max).toFixed(1);
    return `0,${y} ${width},${y}`;
  }
  if (run.length === 1 && run[0]) {
    const x = (((run[0].at - t0) / span) * width).toFixed(1);
    const y = yOf(run[0].value, height, min, max).toFixed(1);
    return `${x},${y} ${x},${y}`;
  }
  return run
    .map((point) => {
      const x = ((point.at - t0) / span) * width;
      return `${x.toFixed(1)},${yOf(point.value, height, min, max).toFixed(1)}`;
    })
    .join(" ");
}

function pointsOf(samples: UpsSample[], pick: Pick, pickAux?: Pick): UpsPoint[] {
  const points: UpsPoint[] = [];
  for (const sample of samples) {
    const value = pick(sample);
    if (value == null || !Number.isFinite(value)) continue;
    const aux = pickAux ? pickAux(sample) : null;
    points.push(
      aux != null && Number.isFinite(aux)
        ? { at: sample.at, value, aux }
        : { at: sample.at, value },
    );
  }
  return points;
}
