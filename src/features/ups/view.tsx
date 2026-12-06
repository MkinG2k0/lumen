import { useState } from "react";

import type { UpsSample } from "@shared/lib/ups-history";
import type { UpsStatus } from "@shared/model/types";
import { UpsChart } from "./chart";
import { UpsDetail } from "./detail";
import { UPS_METRICS, type UpsMetric } from "./metrics";
import { formatRuntime, remainingSeconds } from "./runtime";

export function UpsView({ status, samples }: { status: UpsStatus | null; samples: UpsSample[] }) {
  const [open, setOpen] = useState<UpsMetric | null>(null);

  if (!status) {
    return (
      <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">
        ИБП не отвечает. Служба NUT должна быть запущена.
      </p>
    );
  }

  const runtime = remainingSeconds(status);
  const reported = status.runtimeSeconds != null && status.runtimeSeconds > 0 && status.runtimeSeconds < 86_400;
  const flags = [
    { label: "От сети", on: status.online },
    { label: "От батареи", on: status.onBattery },
    { label: "Перегрузка", on: status.overload },
    { label: "Низкий заряд", on: status.lowBattery },
  ];

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <p className="m-0 text-[11px] text-faint">{status.mfr || "ExeGate"}</p>
        <p className="m-0 mt-1 text-[15px] leading-[1.25] font-[560] tracking-[-0.02em] text-ink">
          {status.model || "SpecialPro Smart LLB-2000"}
        </p>
        <p className="m-0 mt-1 text-[12px] text-muted">
          Прошивка {status.firmware || "—"}
          {status.serial.trim() ? ` · ${status.serial.trim()}` : ""}
        </p>
      </section>

      <section className="rounded-[14px] border border-line bg-surface p-1.5">
        {flags.map((flag) => (
          <div key={flag.label} className="flex items-center justify-between gap-3 px-2 py-1.5">
            <span className="text-[13px] text-ink">{flag.label}</span>
            <span
              className={[
                "size-3.5 rounded-[3px] border",
                flag.on ? "border-transparent bg-[#3c9a62]" : "border-line bg-transparent",
              ].join(" ")}
              aria-label={flag.on ? `${flag.label}: да` : `${flag.label}: нет`}
            />
          </div>
        ))}
        <div className="flex items-center justify-between gap-3 px-2 py-1.5">
          <span className="text-[13px] text-ink">Осталось времени</span>
          <span className="font-mono text-[13px] text-ink tabular-nums">
            {runtime == null ? "—" : formatRuntime(runtime)}
            {runtime != null && !reported ? <span className="ml-1.5 text-[11px] text-faint">оценка</span> : null}
          </span>
        </div>
      </section>

      <div className="grid grid-cols-2 gap-2">
        {UPS_METRICS.map((metric) => (
          <button
            key={metric.id}
            type="button"
            className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] px-3 py-2.5 text-left enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))]"
            onClick={() => setOpen(metric)}
          >
            <p className="m-0 text-[11px] text-faint">{metric.short}</p>
            <p className="m-0 mt-1 font-mono text-[18px] leading-none font-[480] tracking-[-0.03em] text-ink tabular-nums">
              {metric.live(status)}
            </p>
            <div className="mt-2 h-9">
              <UpsChart samples={samples} pick={metric.pick} height={36} maxPoints={72} />
            </div>
          </button>
        ))}
      </div>

      {open ? (
        <UpsDetail metric={open} status={status} samples={samples} onClose={() => setOpen(null)} />
      ) : null}
    </div>
  );
}
