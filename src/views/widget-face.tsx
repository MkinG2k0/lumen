import { formatBytes, percent } from "../lib/format";
import {
  cardZones,
  defaultOpts,
  densityOf,
  type GlassCell,
  type PanelLive,
  type PanelWidget,
  type WidgetOpts,
} from "../panel";
import type { CursorStatus, GrokUsage, MachineStats } from "../types";

export type Shown = {
  main: string;
  sub: string;
  chips?: string[];
  bar?: number;
};

function optsOf(widget: PanelWidget): WidgetOpts {
  return { ...defaultOpts(widget.kind), ...widget.opts };
}

export function shownOf(
  widget: PanelWidget,
  stats: MachineStats,
  cursor: CursorStatus | null,
  grok: GrokUsage | null,
  live: PanelLive,
  now: Date,
): Shown {
  const opts = optsOf(widget);
  const time = now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
  if (widget.kind === "clock") {
    return {
      main: time,
      sub: opts.seconds ? String(now.getSeconds()).padStart(2, "0") : "",
    };
  }
  if (widget.kind === "date") {
    return {
      main: now.toLocaleDateString("ru-RU", { day: "2-digit", month: "2-digit" }),
      sub: opts.weekday ? now.toLocaleDateString("ru-RU", { weekday: "short" }) : "",
    };
  }
  if (widget.kind === "weather") {
    const chips = [
      opts.place ? live.place : "",
      opts.condition ? live.condition : "",
      opts.humidity && live.humidity != null ? `${live.humidity}%` : "",
      live.feels != null ? `ощущ. ${Math.round(live.feels)}` : "",
      live.wind != null ? `ветер ${Math.round(live.wind)}` : "",
    ].filter(Boolean);
    return {
      main: live.temp == null ? "нет данных" : `${Math.round(live.temp)}`,
      sub: chips.join("  "),
      chips,
    };
  }
  if (widget.kind === "cpu") {
    const chips = [
      opts.detail && stats.cpuMhz ? `${(stats.cpuMhz / 1000).toFixed(1)} ГГц` : "",
      opts.temp && stats.cpuTemp != null ? `${Math.round(stats.cpuTemp)} C` : "",
      opts.watts && stats.cpuWatts != null ? `${Math.round(stats.cpuWatts)} Вт` : "",
    ].filter(Boolean);
    return { main: `${Math.round(stats.cpu)}`, sub: chips.join("  "), chips };
  }
  if (widget.kind === "gpu") {
    const chips = [
      opts.detail ? stats.gpuName || "" : "",
      opts.temp && stats.gpuTemp != null ? `${Math.round(stats.gpuTemp)} C` : "",
      opts.watts && stats.gpuWatts != null ? `${Math.round(stats.gpuWatts)} Вт` : "",
    ].filter(Boolean);
    return {
      main: stats.gpuLoad == null ? "--" : `${Math.round(stats.gpuLoad)}`,
      sub: chips.join("  "),
      chips,
    };
  }
  if (widget.kind === "ram" || widget.kind === "vram" || widget.kind === "disk") {
    const used = widget.kind === "ram" ? stats.memUsed : widget.kind === "vram" ? stats.gpuMemUsed : live.diskUsed;
    const total = widget.kind === "ram" ? stats.memTotal : widget.kind === "vram" ? stats.gpuMemTotal : live.diskTotal;
    const load = percent(used, total);
    const bytes = opts.bytes && total ? `${formatBytes(used)} / ${formatBytes(total)}` : "";
    return {
      main: total ? `${Math.round(load)}` : "--",
      sub: bytes,
      chips: bytes ? [bytes] : [],
      bar: opts.bar ? load : undefined,
    };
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
    const chips = [`Auto ${cursor.autoPercent ?? "--"}`, `API ${cursor.apiPercent ?? "--"}`];
    return {
      main: cursor.totalPercent == null ? "--" : `${Math.round(cursor.totalPercent)}`,
      sub: chips.join("   "),
      chips,
      bar: opts.bar ? (cursor.totalPercent ?? 0) : undefined,
    };
  }
  if (widget.kind === "grok") {
    if (!grok) return { main: "нет ключа", sub: "" };
    return {
      main: `${Math.round(grok.usedPercent)}`,
      sub: grok.periodEnd?.slice(0, 10) ?? "неделя",
      chips: [grok.periodEnd?.slice(0, 10) ?? "неделя"],
      bar: opts.bar ? grok.usedPercent : undefined,
    };
  }
  if (widget.kind === "text") return { main: widget.label || "надпись", sub: "" };
  if (widget.kind === "board") {
    const temp = live.boardTemp != null ? `${Math.round(live.boardTemp)}` : "—";
    const chips = [
      live.boardHeap != null ? `heap ${live.boardHeap} КБ` : "heap ·",
      live.boardPsram != null ? `psram ${live.boardPsram} КБ` : "psram ·",
    ];
    return { main: temp, sub: chips.join("  "), chips };
  }
  return { main: "—", sub: "" };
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
  board: "C",
};

export function Face({
  widget,
  cell,
  shown,
  stats,
  scale = 1,
  showLabel = false,
}: {
  widget: PanelWidget;
  cell: GlassCell;
  shown: Shown;
  stats: MachineStats;
  scale?: number;
  showLabel?: boolean;
}) {
  const opts = optsOf(widget);
  const px = (size: number) => Math.round(size * scale);
  const zones = cardZones(cell, opts, showLabel && widget.kind !== "text");
  const density = densityOf(cell.gw, cell.gh);
  // Шрифт по площади ячейки — не больше, чем влезает по ширине/высоте
  const byHeight = Math.max(18, Math.min(72, Math.floor(cell.h * (zones.label ? 0.42 : 0.55))));
  const byWidth = Math.max(18, Math.floor(cell.w / Math.max(2, shown.main.length) * 1.15));
  const hero =
    density === "xs" ? Math.min(28, byHeight, byWidth) : density === "sm" ? Math.min(40, byHeight, byWidth) : Math.min(byHeight, byWidth);

  if (widget.kind === "clock" && cell.h >= 110 && cell.gw >= 2) {
    const [hh = "--", mm = "--"] = shown.main.split(":");
    const clockSize = Math.min(density === "xl" ? 84 : 64, Math.floor(cell.h * 0.55), Math.floor(cell.w * 0.28));
    return (
      <div className="face face-clock">
        {zones.label ? <span className="face-label">время</span> : null}
        <div className="face-clock-row" style={{ fontSize: px(clockSize) }}>
          <span>{hh}</span>
          <span className="face-clock-dots">
            <i />
            <i />
          </span>
          <span>{mm}</span>
        </div>
        {zones.caption && opts.seconds && shown.sub ? (
          <span className="face-caption" style={{ fontSize: px(14) }}>
            {shown.sub}
          </span>
        ) : null}
      </div>
    );
  }

  if (widget.kind === "cores") {
    const cores = stats.cores;
    const cols = cores.length <= 4 ? Math.max(cores.length, 1) : cores.length <= 8 ? 4 : 8;
    return (
      <div className="face">
        {zones.label ? <span className="face-label">ядра</span> : null}
        <div className="face-cores" style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
          {cores.map((load, index) => (
            <div key={index} className="face-core">
              <span className="text-[10px] leading-none text-faint">{index}</span>
              <div className="face-core-bar">
                <b style={{ height: `${Math.max(0, Math.min(100, load))}%` }} />
              </div>
            </div>
          ))}
        </div>
      </div>
    );
  }

  const unit = UNIT[widget.kind] ?? "";
  const chips = (shown.chips ?? []).filter(Boolean);
  const showBar = zones.bar && shown.bar != null;
  const showMeta = zones.meta || zones.split;
  const showCaption = zones.caption && !showMeta;

  if (zones.split && chips.length) {
    return (
      <div className="face">
        {zones.label ? <span className="face-label">{labelOf(widget)}</span> : null}
        <div className="face-split">
          <span className="face-hero font-mono" style={{ fontSize: px(hero) }}>
            {shown.main}
            {unit && numeric(shown.main) ? <small>{unit}</small> : null}
          </span>
          <div className="face-chips">
            {chips.slice(0, 4).map((chip) => (
              <span key={chip} className="face-chip">
                {chip}
              </span>
            ))}
          </div>
        </div>
        {showBar ? (
          <span className="face-bar">
            <b style={{ width: `${Math.max(0, Math.min(100, shown.bar ?? 0))}%` }} />
          </span>
        ) : null}
      </div>
    );
  }

  return (
    <div className="face">
      {zones.label ? <span className="face-label">{labelOf(widget)}</span> : null}
      <span className="face-hero font-mono" style={{ fontSize: px(hero) }}>
        {shown.main}
        {unit && numeric(shown.main) ? <small>{unit}</small> : null}
      </span>
      <div className="face-foot">
        {showBar ? (
          <span className="face-bar">
            <b style={{ width: `${Math.max(0, Math.min(100, shown.bar ?? 0))}%` }} />
          </span>
        ) : null}
        {showMeta && chips.length ? (
          <div className="face-chips is-row">
            {chips.slice(0, 3).map((chip) => (
              <span key={chip} className="face-chip">
                {chip}
              </span>
            ))}
          </div>
        ) : null}
        {showCaption && shown.sub ? (
          <span className="face-caption truncate" style={{ fontSize: px(13) }}>
            {shown.sub}
          </span>
        ) : null}
      </div>
    </div>
  );
}

function labelOf(widget: PanelWidget) {
  const map: Record<PanelWidget["kind"], string> = {
    clock: "время",
    date: "дата",
    weather: "погода",
    cpu: "процессор",
    gpu: "видеокарта",
    ram: "память",
    vram: "видеопамять",
    disk: "диски",
    cores: "ядра",
    uptime: "включён",
    host: "компьютер",
    cursor: "лимит Cursor",
    grok: "лимит Grok",
    text: "",
    board: "плата",
  };
  return map[widget.kind];
}
