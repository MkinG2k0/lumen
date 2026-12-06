import { memo, useCallback, useState } from "react";

import type { UpsSample } from "@shared/lib/ups-history";
import type { UpsPoint } from "@shared/lib/ups-series";
import type { UpsLink, UpsStatus } from "@shared/model/types";
import { UpsChart, type UpsChartHover } from "./chart";
import { UpsDetail } from "./detail";
import { UpsExtraSection } from "./extra";
import { formatMetricPoint, visibleUpsMetrics, type UpsMetric } from "./metrics";
import { formatRuntime, remainingSeconds } from "./runtime";

export function UpsView({
  status,
  samples,
  link,
  showTemperature = false,
  onToggleTemperature,
  onSaveLink,
  onCommand,
  onSetVar,
}: {
  status: UpsStatus | null;
  samples: UpsSample[];
  link?: UpsLink;
  showTemperature?: boolean;
  onToggleTemperature?: (value: boolean) => Promise<void>;
  onSaveLink?: (next: UpsLink) => Promise<void>;
  onCommand?: (command: string, arg?: string) => Promise<string>;
  onSetVar?: (name: string, value: string) => Promise<string>;
}) {
  const [open, setOpen] = useState<UpsMetric | null>(null);

  if (!status) {
    return (
      <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
        <p className="m-0 px-1 pt-[18px] pb-1 text-[13px] leading-normal text-muted">
          ИБП не отвечает. Служба NUT должна быть запущена.
        </p>
        {(link && onSaveLink) || onToggleTemperature ? (
          <UpsExtraSection
            status={null}
            link={link}
            showTemperature={showTemperature}
            onToggleTemperature={onToggleTemperature}
            onSaveLink={onSaveLink}
          />
        ) : null}
      </div>
    );
  }

  const runtime = remainingSeconds(status);
  const reported =
    status.runtimeSeconds != null && status.runtimeSeconds > 0 && status.runtimeSeconds < 86_400;
  const modeLabel = status.onBattery
    ? "От батареи"
    : status.online
      ? "От сети"
      : "Ожидание";
  const dotClass = status.onBattery
    ? status.lowBattery
      ? "bg-warn"
      : "bg-mid"
    : status.online
      ? "bg-[#3c9a62]"
      : "bg-faint";

  const alerts: Array<{ label: string; tone: "warn" | "mid" | "signal" }> = [];
  if (status.overload) alerts.push({ label: "Перегрузка", tone: "warn" });
  if (status.lowBattery) alerts.push({ label: "Низкий заряд", tone: "warn" });
  if (status.replaceBattery) alerts.push({ label: "Заменить АКБ", tone: "warn" });
  if (status.forcedShutdown) alerts.push({ label: "Выключение", tone: "warn" });
  if (status.boost) alerts.push({ label: "AVR ↑", tone: "mid" });
  if (status.trim) alerts.push({ label: "AVR ↓", tone: "mid" });
  if (status.calibrating) alerts.push({ label: "Тест АКБ", tone: "signal" });
  if (status.bypass) alerts.push({ label: "Обход", tone: "mid" });

  const criticalAlert =
    status.overload || status.lowBattery || status.replaceBattery || status.forcedShutdown;
  const cardBorder = criticalAlert
    ? "border-[color-mix(in_srgb,var(--color-warn)_38%,var(--color-line))]"
    : status.onBattery
      ? "border-[color-mix(in_srgb,var(--color-mid)_32%,var(--color-line))]"
      : "border-line";

  const metrics = visibleUpsMetrics(showTemperature);
  const activeDetail = open && (showTemperature || open.id !== "temperature") ? open : null;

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

      <section
        className={[
          "flex flex-wrap items-center justify-between gap-x-3 gap-y-2 rounded-[14px] border bg-surface px-3 py-2.5",
          cardBorder,
        ].join(" ")}
      >
        <div className="flex flex-wrap items-center gap-2">
          <span className="inline-flex items-center gap-2 text-[13px] font-[500] text-ink">
            <span className={["size-2 shrink-0 rounded-full", dotClass].join(" ")} aria-hidden="true" />
            {modeLabel}
          </span>
          {alerts.map((alert) => (
            <span
              key={alert.label}
              className={[
                "inline-flex items-center rounded-full px-2 py-0.5 text-[11px] leading-none font-[500]",
                alert.tone === "warn"
                  ? "bg-[color-mix(in_srgb,var(--color-warn)_16%,transparent)] text-warn"
                  : alert.tone === "mid"
                    ? "bg-[color-mix(in_srgb,var(--color-mid)_16%,transparent)] text-mid"
                    : "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal",
              ].join(" ")}
            >
              {alert.label}
            </span>
          ))}
        </div>
        <div
          className="ml-auto flex items-baseline gap-1.5"
          title={
            runtime == null
              ? "Оставшееся время недоступно"
              : reported
                ? "Оставшееся время работы от батареи (по данным ИБП)"
                : "Оценочное время работы от батареи"
          }
        >
          <span className="text-[11px] text-faint">запас</span>
          <span className="font-mono text-[14px] leading-none font-[500] text-ink tabular-nums">
            {runtime == null ? "—" : formatRuntime(runtime)}
          </span>
          {runtime != null && !reported ? (
            <span className="text-[10px] text-faint">оценка</span>
          ) : null}
        </div>
      </section>

      <div className="grid grid-cols-2 gap-2">
        {metrics.map((metric) => (
          <MetricCard
            key={metric.id}
            metric={metric}
            liveText={metric.live(status)}
            samples={samples}
            onOpen={setOpen}
          />
        ))}
      </div>

      <UpsExtraSection
        status={status}
        link={link}
        showTemperature={showTemperature}
        onToggleTemperature={onToggleTemperature}
        onSaveLink={onSaveLink}
        onCommand={onCommand}
        onSetVar={onSetVar}
      />

      {activeDetail ? (
        <UpsDetail
          metric={activeDetail}
          status={status}
          samples={samples}
          onClose={() => setOpen(null)}
        />
      ) : null}
    </div>
  );
}

const MetricCard = memo(function MetricCard({
  metric,
  liveText,
  samples,
  onOpen,
}: {
  metric: UpsMetric;
  liveText: string;
  samples: UpsSample[];
  onOpen: (metric: UpsMetric) => void;
}) {
  const [hover, setHover] = useState<UpsChartHover | null>(null);
  const formatPoint = useCallback(
    (point: UpsPoint) => formatMetricPoint(metric, point),
    [metric],
  );
  const valueText =
    hover?.kind === "point"
      ? hover.label
      : hover?.kind === "gap"
        ? "Нет данных"
        : liveText;

  return (
    <button
      type="button"
      className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] px-3 py-2.5 text-left enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))]"
      onClick={() => onOpen(metric)}
    >
      <div className="flex items-center justify-between gap-2">
        <p className="m-0 text-[11px] text-faint">{metric.short}</p>
        {hover ? (
          <span className="font-mono text-[10px] leading-none text-muted tabular-nums">
            {hover.time}
          </span>
        ) : null}
      </div>
      <p
        className={[
          "m-0 mt-1 truncate font-mono text-[18px] leading-none font-[480] tracking-[-0.03em] tabular-nums",
          hover?.kind === "gap" ? "text-muted" : "text-ink",
        ].join(" ")}
      >
        {valueText}
      </p>
      <div className="mt-2">
        <UpsChart
          samples={samples}
          pick={metric.pick}
          pickAux={metric.pickAux}
          formatPoint={formatPoint}
          height={36}
          maxPoints={72}
          timeline="compact"
          interactive
          onHover={setHover}
        />
      </div>
    </button>
  );
});
