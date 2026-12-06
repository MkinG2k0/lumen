import type { UpsSample } from "@shared/lib/ups-history";
import { UPS_GAP_MS } from "@shared/lib/ups-history";
import { chartRuns, downsample, type UpsPoint } from "@shared/lib/ups-series";

type Pick = (sample: UpsSample) => number | null;

export function UpsChart({
  samples,
  pick,
  height,
  maxPoints,
}: {
  samples: UpsSample[];
  pick: Pick;
  height: number;
  maxPoints: number;
}) {
  const runs = chartRuns(pointsOf(samples, pick), UPS_GAP_MS).map((run) =>
    downsample(run, maxPoints),
  );
  const flat = runs.flat();
  if (flat.length === 0) {
    return <p className="m-0 text-[11px] text-faint">Нет точек</p>;
  }
  const width = 320;
  let min = Math.min(...flat.map((point) => point.value));
  let max = Math.max(...flat.map((point) => point.value));
  if (min === max) {
    min -= 1;
    max += 1;
  } else {
    const pad = (max - min) * 0.08;
    min -= pad;
    max += pad;
  }
  const t0 = flat[0]?.at ?? 0;
  const t1 = flat[flat.length - 1]?.at ?? t0;
  const span = Math.max(t1 - t0, 1);

  return (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      className="block h-full w-full"
      aria-hidden="true"
    >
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
  );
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
  const yOf = (value: number) => height - ((value - min) / (max - min)) * height;
  if (alone && run[0]) {
    const y = yOf(run[0].value).toFixed(1);
    return `0,${y} ${width},${y}`;
  }
  return run
    .map((point) => {
      const x = ((point.at - t0) / span) * width;
      return `${x.toFixed(1)},${yOf(point.value).toFixed(1)}`;
    })
    .join(" ");
}

function pointsOf(samples: UpsSample[], pick: Pick): UpsPoint[] {
  const points: UpsPoint[] = [];
  for (const sample of samples) {
    const value = pick(sample);
    if (value == null || !Number.isFinite(value)) continue;
    points.push({ at: sample.at, value });
  }
  return points;
}
