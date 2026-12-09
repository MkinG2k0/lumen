import { useCallback, useEffect } from "react";

import type { UpsSample } from "@shared/lib/ups-history";
import { seriesStats, type UpsPoint } from "@shared/lib/ups-series";
import type { UpsStatus } from "@shared/model/types";
import { UpsChart } from "./chart";
import { formatMetricPoint, type UpsMetric } from "./metrics";

export function UpsDetail({
  metric,
  status,
  samples,
  onClose,
}: {
  metric: UpsMetric;
  status: UpsStatus;
  samples: UpsSample[];
  onClose: () => void;
}) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const formatPoint = useCallback(
    (point: UpsPoint) => formatMetricPoint(metric, point),
    [metric],
  );

  const points = pointsOf(samples, metric.pick);
  const stats = seriesStats(points);
  const first = points[0];
  const last = points[points.length - 1];

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center p-[18px]" role="presentation">
      <button
        type="button"
        className="modal-backdrop-enter absolute inset-0 cursor-default border-0 bg-void/70 backdrop-blur-[2px]"
        aria-label="Закрыть"
        onClick={onClose}
      />
      <div
        className="modal-enter relative z-[1] flex max-h-[min(78vh,640px)] w-full max-w-[420px] flex-col overflow-hidden rounded-2xl border-2 border-line bg-panel shadow-[0_18px_48px_rgba(0,0,0,0.45)]"
        role="dialog"
        aria-modal="true"
        aria-label={metric.label}
      >
        <div className="flex items-center justify-between gap-2 border-b border-line px-3 pt-3 pb-2.5">
          <span className="text-[13px] text-ink">{metric.label}</span>
          <button
            type="button"
            className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
            aria-label="Закрыть"
            onClick={onClose}
          >
            ×
          </button>
        </div>
        <div className="flex flex-col gap-3 overflow-auto p-3">
          <p className="m-0 font-mono text-[28px] leading-none font-[480] tracking-[-0.03em] text-ink tabular-nums">
            {metric.live(status)}
          </p>
          <p className="m-0 text-[12px] text-faint">
            {first && last ? `${clock(first.at)} — ${clock(last.at)} · ${points.length} точек` : "История только начинается"}
          </p>
          <div className="rounded-[12px] border border-line bg-surface px-2.5 pt-2.5 pb-2">
            <UpsChart
              samples={samples}
              pick={metric.pick}
              pickAux={metric.pickAux}
              formatPoint={formatPoint}
              height={132}
              maxPoints={180}
              timeline="full"
              interactive
              tooltip
            />
          </div>
          <div className="grid grid-cols-3 gap-2">
            <Stat label="Мин" value={stats ? metric.format(stats.min) : "—"} />
            <Stat label="Среднее" value={stats ? metric.format(stats.avg) : "—"} />
            <Stat label="Макс" value={stats ? metric.format(stats.max) : "—"} />
          </div>
          {metric.extra ? <p className="m-0 text-[12px] text-muted">{metric.extra(status)}</p> : null}
        </div>
      </div>
    </div>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <section className="rounded-[12px] border border-line bg-surface px-2.5 py-2">
      <p className="m-0 text-[11px] text-faint">{label}</p>
      <p className="m-0 mt-1 font-mono text-[13px] text-ink tabular-nums">{value}</p>
    </section>
  );
}

function pointsOf(samples: UpsSample[], pick: (sample: UpsSample) => number | null): UpsPoint[] {
  const points: UpsPoint[] = [];
  for (const sample of samples) {
    const value = pick(sample);
    if (value == null || !Number.isFinite(value)) continue;
    points.push({ at: sample.at, value });
  }
  return points;
}

function clock(at: number) {
  return new Date(at).toLocaleString("ru-RU", {
    day: "2-digit",
    month: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}
