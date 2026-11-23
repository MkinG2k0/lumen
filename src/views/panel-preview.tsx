import { useEffect, useState } from "react";

import { formatBytes, percent } from "../lib/format";
import { widgetMeta, type PanelLive, type PanelPage, type PanelWidget } from "../panel";
import type { CursorStatus, GrokUsage, MachineStats } from "../types";

type Props = {
  page: PanelPage;
  stats: MachineStats;
  cursor: CursorStatus | null;
  grok: GrokUsage | null;
  live: PanelLive;
};

function rowsOf(widgets: PanelWidget[]) {
  const rows: PanelWidget[][] = [];
  let index = 0;
  while (index < widgets.length) {
    const current = widgets[index];
    const next = widgets[index + 1];
    if (current.span === "half" && next?.span === "half") {
      rows.push([current, next]);
      index += 2;
    } else {
      rows.push([current]);
      index += 1;
    }
  }
  return rows;
}

function weight(kind: PanelWidget["kind"]) {
  if (kind === "clock" || kind === "cores") return 3;
  if (kind === "cpu" || kind === "gpu" || kind === "cursor" || kind === "grok" || kind === "weather") return 2;
  return 1;
}

function valueOf(
  widget: PanelWidget,
  stats: MachineStats,
  cursor: CursorStatus | null,
  grok: GrokUsage | null,
  live: PanelLive,
  now: Date,
): { main: string; sub: string; bar?: number } {
  const time = now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
  if (widget.kind === "clock") return { main: time, sub: String(now.getSeconds()).padStart(2, "0") };
  if (widget.kind === "date") {
    const day = now.toLocaleDateString("ru-RU", { day: "2-digit", month: "2-digit" });
    const week = now.toLocaleDateString("ru-RU", { weekday: "short" });
    return { main: day, sub: week };
  }
  if (widget.kind === "weather") {
    const temp = live.temp == null ? "нет данных" : `${Math.round(live.temp)} C`;
    const bits = [live.place, live.condition, live.humidity == null ? "" : `${live.humidity}%`].filter(Boolean);
    return { main: temp, sub: bits.join("  ") };
  }
  if (widget.kind === "cpu") return { main: `${Math.round(stats.cpu)}%`, sub: stats.cpuTemp == null ? "" : `${Math.round(stats.cpuTemp)} C` };
  if (widget.kind === "gpu") return { main: stats.gpuLoad == null ? "--" : `${Math.round(stats.gpuLoad)}%`, sub: stats.gpuName };
  if (widget.kind === "ram") {
    const load = percent(stats.memUsed, stats.memTotal);
    return { main: `${Math.round(load)}%`, sub: `${formatBytes(stats.memUsed)} / ${formatBytes(stats.memTotal)}`, bar: load };
  }
  if (widget.kind === "vram") {
    const load = percent(stats.gpuMemUsed, stats.gpuMemTotal);
    return { main: `${Math.round(load)}%`, sub: `${formatBytes(stats.gpuMemUsed)} / ${formatBytes(stats.gpuMemTotal)}`, bar: load };
  }
  if (widget.kind === "disk") {
    const load = percent(live.diskUsed, live.diskTotal);
    return { main: live.diskTotal ? `${Math.round(load)}%` : "--", sub: live.diskTotal ? `${formatBytes(live.diskUsed)} / ${formatBytes(live.diskTotal)}` : "", bar: load };
  }
  if (widget.kind === "cores") return { main: stats.cores.length ? `${stats.cores.length} ядер` : "нет данных", sub: "" };
  if (widget.kind === "uptime") {
    const hours = Math.floor(stats.uptimeSecs / 3600);
    const mins = Math.floor((stats.uptimeSecs % 3600) / 60);
    return { main: `${hours}ч ${mins}м`, sub: "" };
  }
  if (widget.kind === "host") return { main: live.host || "этот ПК", sub: "" };
  if (widget.kind === "cursor") {
    if (!cursor) return { main: "нет данных", sub: "открой раздел Cursor" };
    if (cursor.unlimited) return { main: "без лимита", sub: cursor.plan ?? "" };
    const total = cursor.totalPercent == null ? "--" : `${Math.round(cursor.totalPercent)}%`;
    return { main: total, sub: `Auto ${cursor.autoPercent ?? "--"}   API ${cursor.apiPercent ?? "--"}`, bar: cursor.totalPercent ?? 0 };
  }
  if (widget.kind === "grok") {
    if (!grok) return { main: "нет ключа", sub: "" };
    return { main: `${Math.round(grok.usedPercent)}%`, sub: grok.periodEnd?.slice(0, 10) ?? "неделя", bar: grok.usedPercent };
  }
  if (widget.kind === "text") return { main: widget.label || "надпись", sub: "" };
  return { main: "плата", sub: "температура чипа" };
}

export function PanelPreview({ page, stats, cursor, grok, live }: Props) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);
  const rows = rowsOf(page.widgets);

  return (
    <div className="flex flex-col gap-1.5 overflow-hidden rounded-2xl border border-line bg-void p-2" style={{ aspectRatio: "800 / 480" }}>
      <div className="flex items-center gap-2 px-1">
        <span className="truncate text-[12px]">{page.title || "страница"}</span>
        <span className="ml-auto font-mono text-[10px] text-faint">
          {now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit", second: "2-digit" })}
        </span>
      </div>
      <div className="flex min-h-0 flex-1 flex-col gap-1.5">
        {rows.map((row, index) => (
          <div key={index} className="flex min-h-0 gap-1.5" style={{ flex: Math.max(...row.map((item) => weight(item.kind))) }}>
            {row.map((widget, cell) => {
              const shown = valueOf(widget, stats, cursor, grok, live, now);
              return (
                <div key={cell} className="flex min-w-0 flex-1 flex-col justify-between rounded-xl border border-line bg-panel px-2.5 py-2">
                  <span className="text-[10px] text-faint">{widget.kind === "text" ? "надпись" : widgetMeta(widget.kind).label}</span>
                  <span className="truncate text-[18px] leading-none tracking-tight">{shown.main}</span>
                  <span className="truncate text-[10px] text-muted">{shown.sub}</span>
                  {shown.bar != null && (
                    <span className="mt-1 block h-1 overflow-hidden rounded-full bg-raised">
                      <span className="block h-full bg-signal" style={{ width: `${Math.max(0, Math.min(100, shown.bar))}%` }} />
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        ))}
        {rows.length === 0 && <p className="px-2 text-[12px] text-faint">Пустая страница</p>}
      </div>
    </div>
  );
}
