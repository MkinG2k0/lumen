export type UpsPoint = {
  at: number;
  value: number;
  aux?: number;
};

export type UpsTimelineTick = {
  at: number;
  ratio: number;
  label: string;
};

export type UpsHoverTarget =
  | { kind: "point"; point: UpsPoint; xRatio: number }
  | { kind: "gap"; at: number; xRatio: number };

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
    let auxSum = 0;
    let auxCount = 0;
    for (let cursor = start; cursor < end; cursor += 1) {
      const point = points[cursor];
      if (!point) continue;
      sum += point.value;
      at += point.at;
      count += 1;
      if (point.aux != null && Number.isFinite(point.aux)) {
        auxSum += point.aux;
        auxCount += 1;
      }
    }
    if (count > 0) {
      out.push(
        auxCount > 0
          ? { at: at / count, value: sum / count, aux: auxSum / auxCount }
          : { at: at / count, value: sum / count },
      );
    }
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

export function timelineTicks(t0: number, t1: number, count: number): UpsTimelineTick[] {
  if (count < 1 || !Number.isFinite(t0) || !Number.isFinite(t1)) return [];
  if (t1 <= t0 || count === 1) {
    return [{ at: t0, ratio: 0, label: formatTickTime(t0, true, false) }];
  }

  const span = t1 - t0;
  const sameDay = isSameLocalDay(t0, t1);
  const withSeconds = count === 2 ? span < 60_000 : span < 4 * 60_000;
  const ratios =
    count === 2 || span < 20_000
      ? [0, 1]
      : Array.from({ length: count }, (_, index) => index / (count - 1));

  const raw: UpsTimelineTick[] = [];
  let prevDayKey = "";
  for (let index = 0; index < ratios.length; index += 1) {
    const ratio = ratios[index] ?? 0;
    const at = t0 + ratio * span;
    const dayKey = localDayKey(at);
    const includeDate = !sameDay && (index === 0 || dayKey !== prevDayKey);
    prevDayKey = dayKey;
    raw.push({
      at,
      ratio,
      label: formatTickTime(at, withSeconds, includeDate),
    });
  }

  const deduped: UpsTimelineTick[] = [];
  for (const tick of raw) {
    const prev = deduped[deduped.length - 1];
    if (!prev || prev.label !== tick.label) {
      deduped.push(tick);
    }
  }
  const lastRaw = raw[raw.length - 1];
  if (deduped.length > 1 && lastRaw && deduped[deduped.length - 1]?.label === lastRaw.label) {
    deduped[deduped.length - 1] = lastRaw;
  }
  return deduped;
}

export function formatHoverTime(at: number, t0: number, t1: number): string {
  const time = formatClock(at, true);
  if (isSameLocalDay(t0, t1)) return time;
  return `${formatDate(at)}, ${time}`;
}

export function chartHover(
  runs: UpsPoint[][],
  flat: UpsPoint[],
  ratio: number,
  plotWidth: number,
  snapPx = 10,
): UpsHoverTarget | null {
  if (flat.length === 0) return null;
  const clamped = Math.min(1, Math.max(0, ratio));
  if (flat.length === 1) {
    return { kind: "point", point: flat[0]!, xRatio: 0.5 };
  }

  const t0 = flat[0]!.at;
  const t1 = flat[flat.length - 1]!.at;
  const span = Math.max(t1 - t0, 1);
  const targetAt = t0 + clamped * span;
  const nearest = nearestPoint(flat, targetAt);
  const nearestRatio = (nearest.at - t0) / span;

  if (insideAnyRun(runs, targetAt)) {
    return { kind: "point", point: nearest, xRatio: nearestRatio };
  }

  const pxDist =
    plotWidth > 0 ? (Math.abs(nearest.at - targetAt) / span) * plotWidth : Number.POSITIVE_INFINITY;
  if (pxDist <= snapPx) {
    return { kind: "point", point: nearest, xRatio: nearestRatio };
  }

  return { kind: "gap", at: targetAt, xRatio: clamped };
}

function insideAnyRun(runs: UpsPoint[][], at: number): boolean {
  for (const run of runs) {
    const start = run[0]?.at;
    const end = run[run.length - 1]?.at;
    if (start != null && end != null && at >= start && at <= end) return true;
  }
  return false;
}

function nearestPoint(flat: UpsPoint[], targetAt: number): UpsPoint {
  let lo = 0;
  let hi = flat.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (flat[mid]!.at < targetAt) lo = mid + 1;
    else hi = mid;
  }
  if (lo === 0) return flat[0]!;
  const left = flat[lo - 1]!;
  const right = flat[lo]!;
  return Math.abs(left.at - targetAt) <= Math.abs(right.at - targetAt) ? left : right;
}

function isSameLocalDay(a: number, b: number): boolean {
  return localDayKey(a) === localDayKey(b);
}

function localDayKey(at: number): string {
  const date = new Date(at);
  return `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`;
}

function formatTickTime(at: number, withSeconds: boolean, includeDate: boolean): string {
  const clock = formatClock(at, withSeconds);
  return includeDate ? `${formatDate(at)} ${clock}` : clock;
}

function formatDate(at: number): string {
  return new Date(at).toLocaleDateString("ru-RU", {
    day: "2-digit",
    month: "2-digit",
  });
}

function formatClock(at: number, withSeconds: boolean): string {
  return new Date(at).toLocaleTimeString("ru-RU", {
    hour: "2-digit",
    minute: "2-digit",
    ...(withSeconds ? { second: "2-digit" } : {}),
  });
}
