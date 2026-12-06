export type UpsPoint = {
  at: number;
  value: number;
};

export function chartRuns(
  points: UpsPoint[],
  gapMs: number,
): UpsPoint[][] {
  const runs: UpsPoint[][] = [];
  let current: UpsPoint[] = [];
  let previous = -1;
  for (const point of points) {
    if (previous >= 0 && point.at - previous > gapMs) {
      if (current.length > 0) runs.push(current);
      current = [];
    }
    current.push(point);
    previous = point.at;
  }
  if (current.length > 0) runs.push(current);
  return runs;
}

export function downsample(points: UpsPoint[], max: number): UpsPoint[] {
  if (points.length <= max || max < 1) return points;
  const out: UpsPoint[] = [];
  const step = points.length / max;
  for (let index = 0; index < max; index += 1) {
    const start = Math.floor(index * step);
    const end = Math.min(points.length, Math.floor((index + 1) * step));
    let sum = 0;
    let at = 0;
    let count = 0;
    for (let cursor = start; cursor < end; cursor += 1) {
      const point = points[cursor];
      if (!point) continue;
      sum += point.value;
      at += point.at;
      count += 1;
    }
    if (count > 0) out.push({ at: at / count, value: sum / count });
  }
  return out;
}

export function seriesStats(points: UpsPoint[]) {
  let min = Number.POSITIVE_INFINITY;
  let max = Number.NEGATIVE_INFINITY;
  let sum = 0;
  for (const point of points) {
    if (point.value < min) min = point.value;
    if (point.value > max) max = point.value;
    sum += point.value;
  }
  if (points.length === 0) return null;
  return { min, max, avg: sum / points.length };
}
