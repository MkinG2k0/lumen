import { formatBytes, percent } from "../lib/format";
import { type GlassCell, type PanelLive, type PanelWidget } from "../panel";
import type { CursorStatus, GrokUsage, MachineStats } from "../types";

type Shown = { main: string; sub: string; bar?: number };

export function shownOf(
  widget: PanelWidget,
  stats: MachineStats,
  cursor: CursorStatus | null,
  grok: GrokUsage | null,
  live: PanelLive,
  now: Date,
): Shown {
  const time = now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
  if (widget.kind === "clock") return { main: time, sub: String(now.getSeconds()).padStart(2, "0") };
  if (widget.kind === "date") {
    return {
      main: now.toLocaleDateString("ru-RU", { day: "2-digit", month: "2-digit" }),
      sub: now.toLocaleDateString("ru-RU", { weekday: "short" }),
    };
  }
  if (widget.kind === "weather") {
    const bits = [live.place, live.condition, live.humidity == null ? "" : `${live.humidity}%`].filter(Boolean);
    return { main: live.temp == null ? "нет данных" : `${Math.round(live.temp)}`, sub: bits.join("  ") };
  }
  if (widget.kind === "cpu") {
    return {
      main: `${Math.round(stats.cpu)}`,
      sub: [stats.cpuMhz ? `${(stats.cpuMhz / 1000).toFixed(1)} ГГц` : "", stats.cpuTemp == null ? "" : `${Math.round(stats.cpuTemp)} C`].filter(Boolean).join("  "),
    };
  }
  if (widget.kind === "gpu") return { main: stats.gpuLoad == null ? "--" : `${Math.round(stats.gpuLoad)}`, sub: stats.gpuName };
  if (widget.kind === "ram" || widget.kind === "vram" || widget.kind === "disk") {
    const used = widget.kind === "ram" ? stats.memUsed : widget.kind === "vram" ? stats.gpuMemUsed : live.diskUsed;
    const total = widget.kind === "ram" ? stats.memTotal : widget.kind === "vram" ? stats.gpuMemTotal : live.diskTotal;
    const load = percent(used, total);
    return { main: total ? `${Math.round(load)}` : "--", sub: total ? `${formatBytes(used)} / ${formatBytes(total)}` : "", bar: load };
  }
  if (widget.kind === "cores") return { main: "", sub: "" };
  if (widget.kind === "uptime") {
    const hours = Math.floor(stats.uptimeSecs / 3600);
    const mins = Math.floor((stats.uptimeSecs % 3600) / 60);
    return { main: `${hours}ч ${mins}м`, sub: "" };
  }
  if (widget.kind === "host") return { main: live.host || "этот ПК", sub: "" };
  if (widget.kind === "cursor") {
    if (!cursor) return { main: "нет данных", sub: "открой раздел Cursor" };
    if (cursor.unlimited) return { main: "без лимита", sub: cursor.plan ?? "" };
    return {
      main: cursor.totalPercent == null ? "--" : `${Math.round(cursor.totalPercent)}`,
      sub: `Auto ${cursor.autoPercent ?? "--"}   API ${cursor.apiPercent ?? "--"}`,
      bar: cursor.totalPercent ?? 0,
    };
  }
  if (widget.kind === "grok") {
    if (!grok) return { main: "нет ключа", sub: "" };
    return { main: `${Math.round(grok.usedPercent)}`, sub: grok.periodEnd?.slice(0, 10) ?? "неделя", bar: grok.usedPercent };
  }
  if (widget.kind === "text") return { main: widget.label || "надпись", sub: "" };
  return { main: "плата", sub: "температура чипа" };
}

function numeric(value: string) {
  return /^-?\d+$/.test(value);
}

const UNIT: Partial<Record<PanelWidget["kind"], string>> = {
  weather: "C",
  cpu: "%",
  gpu: "%",
  ram: "%",
  vram: "%",
  disk: "%",
  cursor: "%",
  grok: "%",
};

export function Face({
  widget,
  cell,
  shown,
  stats,
  scale = 1,
}: {
  widget: PanelWidget;
  cell: GlassCell;
  shown: Shown;
  stats: MachineStats;
  scale?: number;
}) {
  const px = (size: number) => Math.round(size * scale);
  const big = cell.h >= 150;
  if (widget.kind === "clock" && cell.h >= 110) {
    const [hh = "--", mm = "--"] = shown.main.split(":");
    return (
      <div className="flex h-full flex-col items-center justify-center">
        <div className="flex items-center gap-4 font-mono leading-none tracking-tight" style={{ fontSize: px(big ? 92 : 64) }}>
          <span>{hh}</span>
          <span className="flex flex-col gap-3">
            <i className="block rounded-full bg-ink" style={{ width: px(6), height: px(6) }} />
            <i className="block rounded-full bg-ink" style={{ width: px(6), height: px(6) }} />
          </span>
          <span>{mm}</span>
        </div>
        <span className="mt-2 font-mono text-muted" style={{ fontSize: px(14) }}>
          {shown.sub}
        </span>
      </div>
    );
  }
  if (widget.kind === "cores") {
    const cores = stats.cores;
    const cols = cores.length <= 4 ? Math.max(cores.length, 1) : cores.length <= 8 ? 4 : 8;
    return (
      <div className="grid h-full gap-2 pt-6" style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
        {cores.map((load, index) => (
          <div key={index} className="flex min-h-0 flex-col justify-end gap-1">
            <div className="relative min-h-0 flex-1 overflow-hidden rounded bg-raised">
              <div className="absolute inset-x-0 bottom-0 bg-signal" style={{ height: `${Math.max(0, Math.min(100, load))}%` }} />
            </div>
          </div>
        ))}
      </div>
    );
  }
  const unit = UNIT[widget.kind] ?? "";
  return (
    <div className="flex h-full flex-col justify-between">
      <span className="font-mono leading-none tracking-tight" style={{ fontSize: px(big ? 72 : 40) }}>
        {shown.main}
        {unit && numeric(shown.main) && (
          <span className="ml-1 text-faint" style={{ fontSize: px(22) }}>
            {unit}
          </span>
        )}
      </span>
      <div className="flex flex-col gap-2">
        {shown.bar != null && (
          <span className="block h-2 overflow-hidden rounded-full bg-raised">
            <span className="block h-full bg-signal" style={{ width: `${Math.max(0, Math.min(100, shown.bar))}%` }} />
          </span>
        )}
        {shown.sub ? (
          <span className="truncate text-muted" style={{ fontSize: px(14) }}>
            {shown.sub}
          </span>
        ) : null}
      </div>
    </div>
  );
}
