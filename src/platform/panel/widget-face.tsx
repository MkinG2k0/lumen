import { formatBytes, percent } from "../../lib/format";
import {
  cardZones,
  defaultOpts,
  densityOf,
  type GlassCell,
  type PanelLive,
  type PanelWidget,
  type WidgetOpts,
} from "../../panel";
import type { CursorStatus, DeviceBattery, GrokUsage, MachineStats } from "../../types";

const PRAYER_NAMES = ["фаджр", "зухр", "аср", "магриб", "иша"] as const;

function chipBudget(gw: number, gh: number, h: number) {
  if (h < 72 || (gw <= 1 && gh <= 1)) return 0;
  if (h < 96 || gh <= 1) return 1;
  if (h < 130 || gw < 4) return 2;
  if (h < 180) return 3;
  return 4;
}

function deviceShort(device: DeviceBattery) {
  const lower = device.name.toLowerCase();
  if (lower.includes("airpods")) return "AirPods";
  if (lower.includes("mx master") || lower.includes("mx ")) return "MX";
  if (lower.includes("pro x")) return "PRO X";
  if (device.kind === "mouse") return "мышь";
  if (device.kind === "headset" || device.kind === "headphones") return "наушники";
  return device.name.split(/\s+/)[0] || device.name;
}

function deviceRows(devices: DeviceBattery[], limit: number) {
  const ranked = [...devices].sort((a, b) => {
    if (a.connected !== b.connected) return a.connected ? -1 : 1;
    const ap = a.percent ?? 255;
    const bp = b.percent ?? 255;
    return ap - bp || a.name.localeCompare(b.name);
  });
  return ranked.slice(0, Math.max(0, limit));
}

function devicePct(device: DeviceBattery) {
  if (device.leftPercent != null || device.rightPercent != null || device.casePercent != null) {
    return [device.leftPercent, device.rightPercent, device.casePercent]
      .map((value) => (value == null ? "—" : String(value)))
      .join("/");
  }
  return device.percent == null ? "—" : String(device.percent);
}

function prayerTimes(raw: string) {
  const parts = raw.split(",").map((item) => item.trim());
  if (parts.length !== 5 || parts.some((item) => !/^\d{2}:\d{2}$/.test(item))) return [];
  return parts;
}

function nextPrayer(times: string[], now: Date) {
  const clock = `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
  const index = times.findIndex((time) => time > clock);
  return index === -1 ? 0 : index;
}

export type Shown = {
  main: string;
  sub: string;
  chips?: string[];
  bar?: number;
};

function leftLabel(mins: number) {
  const hours = Math.floor(mins / 60);
  const rest = mins % 60;
  return hours > 0 ? `${hours}ч ${rest}м` : `${rest}м`;
}

function printTemps(nozzle?: number | null, bed?: number | null) {
  if (nozzle == null && bed == null) return "";
  const n = nozzle == null ? "—" : `${Math.round(nozzle)}`;
  const b = bed == null ? "—" : `${Math.round(bed)}`;
  return `${n}°/${b}°`;
}

function optsOf(widget: PanelWidget): WidgetOpts {
  return { ...defaultOpts(widget.kind), ...widget.opts };
}

function gpuModel(name: string): string {
  const prefix = "NVIDIA GeForce ";
  return name.startsWith(prefix) ? name.slice(prefix.length) : name;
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
    const day = String(now.getDate()).padStart(2, "0");
    const month = String(now.getMonth() + 1).padStart(2, "0");
    return {
      main: `${day}.${month}`,
      sub: opts.weekday ? now.toLocaleDateString("ru-RU", { weekday: "short" }) : "",
    };
  }
  if (widget.kind === "prayer") {
    const times = prayerTimes(live.prayer);
    const names = PRAYER_NAMES;
    const next = times.length === 5 ? nextPrayer(times, now) : -1;
    return {
      main: next >= 0 ? times[next] : "--",
      sub: next >= 0 ? names[next] : "нет данных",
      chips: times.map((time, index) => `${names[index]} ${time}`),
    };
  }
  if (widget.kind === "weather") {
    const chips = [
      opts.place ? live.place : "",
      opts.condition ? live.condition : "",
      opts.humidity && live.humidity != null ? `${live.humidity}%` : "",
      opts.feels && live.feels != null ? `ощущ. ${Math.round(live.feels)}` : "",
      opts.wind && live.wind != null ? `${Math.round(live.wind)} м/с` : "",
      opts.uv && live.uv != null ? `UV ${Math.round(live.uv)}` : "",
    ].filter(Boolean);
    return {
      main: live.temp == null ? "нет данных" : `${Math.round(live.temp)}`,
      sub: chips.join("  "),
      chips,
    };
  }
  if (widget.kind === "devices") {
    const rows = deviceRows(live.devices ?? [], 3);
    if (!rows.length) {
      return { main: "нет устройств", sub: "мышь / наушники" };
    }
    const first = rows[0];
    const chips = rows.map((device) => {
      const mark = !device.connected ? "·" : device.charging ? "+" : "";
      return `${deviceShort(device)} ${devicePct(device)}${mark}`;
    });
    return {
      main: devicePct(first),
      sub: chips.join("  "),
      chips,
      bar: first.percent ?? undefined,
    };
  }
  if (widget.kind === "top") {
    const cpu = stats.cpuTop?.[0];
    const gpu = stats.gpuTop?.[0];
    if (!cpu) {
      return { main: "--", sub: "тихо", bar: 0 };
    }
    const chips = opts.detail && gpu ? [`GPU ${gpu.name} ${Math.round(gpu.gpu)}%`] : [];
    return {
      main: `${Math.round(cpu.cpu)}`,
      sub: cpu.name,
      chips,
      bar: cpu.cpu,
    };
  }
  if (widget.kind === "cpu") {
    const chips = [
      opts.detail && stats.cpuMhz ? `${(stats.cpuMhz / 1000).toFixed(1)} ГГц` : "",
      opts.temp && stats.cpuTemp != null ? `${Math.round(stats.cpuTemp)} C` : "",
      opts.watts && stats.cpuWatts != null ? `${Math.round(stats.cpuWatts)} Вт` : "",
    ].filter(Boolean);
    return { main: `${Math.round(stats.cpu)}`, sub: chips.join("  "), chips, bar: stats.cpu };
  }
  if (widget.kind === "gpu") {
    const chips = [
      opts.detail ? gpuModel(stats.gpuName) : "",
      opts.temp && stats.gpuTemp != null ? `${Math.round(stats.gpuTemp)} C` : "",
      opts.watts && stats.gpuWatts != null ? `${Math.round(stats.gpuWatts)} Вт` : "",
    ].filter(Boolean);
    return {
      main: stats.gpuLoad == null ? "--" : `${Math.round(stats.gpuLoad)}`,
      sub: chips.join("  "),
      chips,
      bar: stats.gpuLoad ?? undefined,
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
      bar: load,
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
      bar: cursor.totalPercent ?? 0,
    };
  }
  if (widget.kind === "print") {
    if (!live.printState || live.printState === "off") {
      return { main: "нет принтера", sub: "IP, серийник и код в карточке" };
    }
    const temps = printTemps(live.printNozzle, live.printBed);
    const err = live.printError || live.printState === "fail" ? "Ошибки" : "";
    if (live.printState === "idle") {
      const chips = [temps || "нет печати", err].filter(Boolean);
      return { main: "принтер в сети", sub: chips.join("  "), chips, bar: 0 };
    }
    const left = live.printLeft == null || live.printLeft <= 0 ? "" : leftLabel(live.printLeft);
    const mark =
      live.printState === "pause" ? "пауза" : live.printState === "done" ? "готово" : live.printState === "prep" ? "готовится" : "";
    const chips = [live.printName, left, temps, err || mark].filter(Boolean);
    return {
      main: live.printPct == null ? "--" : `${live.printPct}`,
      sub: chips.join("  "),
      chips,
      bar: live.printPct ?? 0,
    };
  }
  if (widget.kind === "grok") {
    if (!grok) return { main: "нет ключа", sub: "" };
    return {
      main: `${Math.round(grok.usedPercent)}`,
      sub: grok.periodEnd?.slice(0, 10) ?? "неделя",
      chips: [grok.periodEnd?.slice(0, 10) ?? "неделя"],
      bar: grok.usedPercent,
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
  print: "%",
  board: "C",
  top: "%",
  devices: "%",
};

export function Face({
  widget,
  cell,
  shown,
  stats,
  scale = 1,
  digitFont = "Consolas, ui-monospace, monospace",
  showLabel = false,
}: {
  widget: PanelWidget;
  cell: GlassCell;
  shown: Shown;
  stats: MachineStats;
  scale?: number;
  digitFont?: string;
  showLabel?: boolean;
}) {
  const opts = optsOf(widget);
  const px = (size: number) => Math.round(size * scale);
  const zones = cardZones(cell, opts, showLabel && widget.kind !== "text");
  const density = densityOf(cell.gw, cell.gh);
  // Шрифт по площади ячейки — не больше, чем влезает по ширине/высоте
  const byHeight = Math.max(18, Math.min(72, Math.floor(cell.h * (zones.label ? 0.42 : 0.55))));
  const byWidth = Math.max(18, Math.floor(cell.w / Math.max(2, shown.main.length) * 1.15));
  const fitted =
    density === "xs" ? Math.min(28, byHeight, byWidth) : density === "sm" ? Math.min(40, byHeight, byWidth) : Math.min(byHeight, byWidth);
  const hero = opts.fontSize > 0 ? opts.fontSize : fitted;

  if (widget.kind === "prayer") {
    const slots = (shown.chips ?? []).map((chip) => {
      const [name, time] = chip.split(" ");
      return { name, time };
    });
    const next = slots.findIndex((slot) => slot.name === shown.sub);
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-2 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div className="flex flex-col gap-0.5">
          <span className="leading-[1.2] text-muted">{shown.sub || "намаз"}</span>
          <span className="block min-w-0 overflow-hidden leading-none tracking-[-0.03em] text-clip whitespace-nowrap" style={{ fontSize: px(Math.min(48, hero)), fontFamily: digitFont }}>
            {shown.main}
          </span>
        </div>
        {cell.w >= 280 && slots.length === 5 ? (
          <div className="mt-auto grid grid-cols-5 gap-1.5">
            {slots.map((slot, index) => (
              <span key={slot.name} className={index === next ? "flex min-w-0 flex-col gap-0.5 rounded-lg bg-[color-mix(in_srgb,var(--color-signal)_18%,var(--color-raised))] px-1.5 py-1 text-signal" : "flex min-w-0 flex-col gap-0.5 rounded-lg px-1.5 py-1 text-muted"}>
                <b className="text-[11px] font-[450]">{slot.name}</b>
                <i className={index === next ? "text-[13px] not-italic text-signal tabular-nums" : "text-[13px] not-italic text-ink tabular-nums"} style={{ fontFamily: digitFont }}>{slot.time}</i>
              </span>
            ))}
          </div>
        ) : null}
      </div>
    );
  }

  if (widget.kind === "devices") {
    const maxRows = cell.h < 88 ? 1 : cell.h < 130 ? 2 : 3;
    const chips = (shown.chips ?? []).slice(0, maxRows);
    if (!chips.length) {
      return (
        <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
          {zones.label ? <FaceTitle widget={widget} /> : null}
          <span className="leading-[1.2] text-muted">нет устройств</span>
        </div>
      );
    }
    if (cell.h < 72 || (cell.gw <= 1 && cell.gh <= 1)) {
      return (
        <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
          <span className="block min-w-0 overflow-hidden leading-none tracking-[-0.03em] text-clip whitespace-nowrap" style={{ fontSize: px(Math.min(28, hero)), fontFamily: digitFont }}>
            {shown.main}
            {numeric(shown.main) ? <small className="ml-[0.5em] text-[0.42em] text-faint">%</small> : null}
          </span>
        </div>
      );
    }
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-2 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div className="flex min-h-0 flex-1 flex-col justify-center gap-1.5">
          {chips.map((chip) => {
            const cut = chip.lastIndexOf(" ");
            const name = cut > 0 ? chip.slice(0, cut) : chip;
            const value = cut > 0 ? chip.slice(cut + 1) : "";
            return (
              <div key={chip} className="flex min-w-0 items-baseline justify-between gap-2.5">
                <span className="min-w-0 truncate text-[13px] leading-[1.2] text-muted">{name}</span>
                <span className="shrink-0 text-[18px] leading-none tracking-[-0.02em] text-ink" style={{ fontFamily: digitFont }}>
                  {value}
                  {/^\d+$/.test(value) ? <small className="ml-[0.5em] text-[0.55em] text-faint">%</small> : null}
                </span>
              </div>
            );
          })}
        </div>
      </div>
    );
  }

  if (widget.kind === "clock" && cell.h >= 110 && cell.gw >= 2) {
    const [hh = "--", mm = "--"] = shown.main.split(":");
    const clockSize =
      opts.fontSize > 0
        ? opts.fontSize
        : Math.min(density === "xl" ? 84 : 64, Math.floor(cell.h * 0.55), Math.floor(cell.w * 0.28));
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col items-center justify-center gap-1.5 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div className="flex items-center gap-3.5 leading-none tracking-[-0.03em]" style={{ fontSize: px(clockSize), fontFamily: digitFont }}>
          <span>{hh}</span>
          <span className="flex flex-col gap-2.5">
            <i className="block size-1.5 rounded-full bg-ink" />
            <i className="block size-1.5 rounded-full bg-ink" />
          </span>
          <span>{mm}</span>
        </div>
        {zones.caption && opts.seconds && shown.sub ? (
          <span className="leading-[1.2] text-muted" style={{ fontSize: px(14), fontFamily: digitFont }}>
            {shown.sub}
          </span>
        ) : null}
      </div>
    );
  }

  if (widget.kind === "cores") {
    const cores = stats.cores;
    if (!cores.length) {
      return (
        <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
          {zones.label ? <FaceTitle widget={widget} /> : null}
          <span className="leading-[1.2] text-muted">нет данных</span>
        </div>
      );
    }
    const cols = coreCols(cores.length);
    const rows = Math.ceil(cores.length / cols);
    const gap = 6;
    const kinds = stats.coreKinds ?? [];
    const split = opts.pe && kinds.some((kind) => kind === 1) && kinds.some((kind) => kind === 2);
    // Без хедера — inset 14 как у боков карточки, сетка сверху а не по центру
    const inset = 14;
    const top = zones.label ? 28 : inset;
    const bottom = zones.label ? 16 : inset;
    const foot = split ? 18 : 0;
    const side = Math.max(
      8,
      Math.floor(
        Math.min(
          (cell.w - inset * 2 - gap * (cols - 1)) / cols,
          (cell.h - top - bottom - foot - gap * (rows - 1)) / rows,
        ),
      ),
    );
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div className={showLabel ? "grid min-h-0 flex-1 content-center justify-center" : "grid min-h-0 flex-1 content-start justify-start"} style={{ gridTemplateColumns: `repeat(${cols}, ${side}px)`, gap }}>
          {cores.map((load, index) => {
            const kind = split ? kinds[index] : 0;
            const hue = kind === 2 ? "#6e9ae0" : "var(--color-signal)";
            const amount = split ? Math.round(22 + Math.max(0, Math.min(100, load)) * 0.78) : Math.max(0, Math.min(100, Math.round(load)));
            return (
              <i
                key={index}
                className="block rounded-md shadow-[inset_0_1px_0_rgb(255_255_255/0.14)]"
                style={{
                  width: side,
                  height: side,
                  background: `color-mix(in srgb, ${hue} ${amount}%, var(--color-raised))`,
                }}
              />
            );
          })}
        </div>
        {split ? (
          <span className="flex items-center justify-center gap-1.5 text-[11px] leading-none text-faint">
            <i className="size-2 rounded-[2px] bg-signal" />
            P
            <b className="size-2 rounded-[2px] bg-[#6e9ae0]" />
            E
          </span>
        ) : null}
      </div>
    );
  }

  const unit = UNIT[widget.kind] ?? "";
  const budget = chipBudget(cell.gw, cell.gh, cell.h);
  const chips = (shown.chips ?? []).filter(Boolean).slice(0, budget);
  const shape = opts.shape === "donut" || opts.shape === "value" ? opts.shape : "bar";
  const showBar = shape === "bar" && zones.bar && shown.bar != null;
  const showDonut = shape === "donut" && shown.bar != null && cell.w >= 150 && cell.h >= 110;
  const showMeta = (zones.meta || zones.split) && chips.length > 0;
  const showCaption = zones.caption && !showMeta && Boolean(shown.sub);
  const heroSize =
    widget.kind === "top" && cell.w < 220
      ? Math.min(hero, Math.floor(cell.h * (zones.label ? 0.34 : 0.42)))
      : hero;

  if (zones.split && chips.length) {
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)] items-center gap-3">
          <span className="flex min-w-0 items-center justify-between gap-2">
            <span className="block min-w-0 overflow-hidden leading-none tracking-[-0.03em] text-clip whitespace-nowrap" style={{ fontSize: px(heroSize), fontFamily: digitFont }}>
              {shown.main}
              {unit && numeric(shown.main) ? <small className="ml-[0.5em] text-[0.42em] text-faint">{unit}</small> : null}
            </span>
            {showDonut ? <Donut value={shown.bar ?? 0} /> : null}
          </span>
          <div className="flex min-w-0 flex-col gap-1">
            {chips.map((chip) => (
              <span key={chip} className="max-w-full truncate rounded-md bg-raised px-[7px] py-[3px] text-[11px] leading-[1.2] text-muted">
                {chip}
              </span>
            ))}
          </div>
        </div>
        {showBar ? (
          <span className="block h-2 overflow-hidden rounded-full bg-raised">
            <b className="block h-full bg-signal" style={{ width: `${Math.max(0, Math.min(100, shown.bar ?? 0))}%` }} />
          </span>
        ) : null}
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
      {zones.label ? <FaceTitle widget={widget} /> : null}
      <span className="flex min-w-0 items-center justify-between gap-2">
        <span className="block min-w-0 overflow-hidden leading-none tracking-[-0.03em] text-clip whitespace-nowrap" style={{ fontSize: px(heroSize), fontFamily: digitFont }}>
          {shown.main}
          {unit && numeric(shown.main) ? <small className="ml-[0.5em] text-[0.42em] text-faint">{unit}</small> : null}
        </span>
        {showDonut ? <Donut value={shown.bar ?? 0} /> : null}
      </span>
      <div className="mt-auto flex min-w-0 flex-col gap-1.5">
        {showBar ? (
          <span className="block h-2 overflow-hidden rounded-full bg-raised">
            <b className="block h-full bg-signal" style={{ width: `${Math.max(0, Math.min(100, shown.bar ?? 0))}%` }} />
          </span>
        ) : null}
        {widget.kind === "top" && zones.caption && shown.sub ? (
          <span className="truncate leading-[1.2] text-muted" style={{ fontSize: px(13) }}>
            {shown.sub}
          </span>
        ) : null}
        {showMeta ? (
          <div className="flex min-w-0 flex-row flex-wrap gap-1.5">
            {chips.slice(0, Math.min(3, budget)).map((chip) => (
              <span key={chip} className="max-w-full truncate rounded-md bg-raised px-[7px] py-[3px] text-[11px] leading-[1.2] text-muted">
                {chip}
              </span>
            ))}
          </div>
        ) : null}
        {showCaption && widget.kind !== "top" ? (
          <span className="truncate leading-[1.2] text-muted" style={{ fontSize: px(13) }}>
            {shown.sub}
          </span>
        ) : null}
      </div>
    </div>
  );
}

function coreCols(count: number) {
  if (count <= 4) return Math.max(count, 1);
  if (count <= 8) return 4;
  if (count <= 12) return 6;
  return 8;
}

function FaceTitle({ widget }: { widget: PanelWidget }) {
  const text = labelOf(widget);
  if (!text) return null;
  return (
    <span className="inline-flex min-w-0 max-w-full items-center gap-1.5 text-faint [&>svg]:block [&>svg]:shrink-0">
      <CardIcon kind={widget.kind} />
      <span className="shrink-0 text-[12px] leading-[14px]">{text}</span>
    </span>
  );
}

function Donut({ value }: { value: number }) {
  const turn = Math.max(0, Math.min(100, value)) * 3.6;
  return (
    <span className="grid size-[52px] shrink-0 place-items-center rounded-full" style={{ background: `conic-gradient(var(--color-signal) ${turn}deg, var(--color-raised) 0deg)` }}>
      <i className="size-9 rounded-full bg-panel" />
    </span>
  );
}

function CardIcon({ kind }: { kind: PanelWidget["kind"] }) {
  const props = {
    width: 14,
    height: 14,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.7,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    "aria-hidden": true,
  };
  if (kind === "clock" || kind === "uptime") {
    return (
      <svg {...props}>
        <circle cx="12" cy="12" r="8" />
        <path d="M12 8v4l3 2" />
      </svg>
    );
  }
  if (kind === "cpu" || kind === "cores" || kind === "board") {
    return (
      <svg {...props}>
        <rect x="7" y="7" width="10" height="10" rx="1.5" />
        <path d="M9 3v3M12 3v3M15 3v3M9 18v3M12 18v3M15 18v3M3 9h3M3 12h3M3 15h3M18 9h3M18 12h3M18 15h3" />
      </svg>
    );
  }
  if (kind === "gpu" || kind === "vram") {
    return (
      <svg {...props}>
        <rect x="3" y="6" width="18" height="12" rx="2" />
        <path d="M7 10h4v4H7z" />
      </svg>
    );
  }
  if (kind === "ram" || kind === "disk") {
    return (
      <svg {...props}>
        <rect x="4" y="5" width="16" height="14" rx="2" />
        <path d="M8 9h8M8 13h5" />
      </svg>
    );
  }
  if (kind === "print") {
    return (
      <svg {...props}>
        <path d="M7 8V4h10v4" />
        <rect x="6" y="13" width="12" height="7" rx="1" />
        <path d="M6 11h12a2 2 0 0 1 2 2v3H4v-3a2 2 0 0 1 2-2z" />
      </svg>
    );
  }
  if (kind === "prayer") {
    return (
      <svg {...props}>
        <path d="M16 5a6.5 6.5 0 1 0 4.2 11.5A5.5 5.5 0 1 1 16 5z" />
      </svg>
    );
  }
  if (kind === "weather") {
    return (
      <svg {...props}>
        <circle cx="8" cy="9" r="3" />
        <path d="M8 4v1M8 13v1M4 9H3M13 9h-1M5.2 6.2l.7.7M10.8 11.1l.7.7M10.1 6.2l-.7.7M5.9 11.1l-.7.7M16 16H8a3 3 0 0 1 0-6 4 4 0 0 1 7.5 1.2A2.5 2.5 0 0 1 16 16z" />
      </svg>
    );
  }
  if (kind === "devices") {
    return (
      <svg {...props}>
        <path d="M8 4h8v16H8z" />
        <path d="M11 18h2M4 9h3M17 9h3M4 13h3M17 13h3" />
      </svg>
    );
  }
  if (kind === "top") {
    return (
      <svg {...props}>
        <path d="M4 18V8l4 4 4-8 4 6 4-2v10z" />
      </svg>
    );
  }
  return (
    <svg {...props}>
      <rect x="5" y="4" width="14" height="16" rx="2" />
      <path d="M8 9h8M8 13h8" />
    </svg>
  );
}

function labelOf(widget: PanelWidget) {
  const map: Record<PanelWidget["kind"], string> = {
    clock: "время",
    date: "дата",
    weather: "погода",
    prayer: "намаз",
    print: "печать",
    devices: "устройства",
    cpu: "процессор",
    gpu: "видеокарта",
    ram: "память",
    vram: "видеопамять",
    disk: "диски",
    cores: "ядра",
    top: "топ процесс",
    uptime: "включён",
    host: "компьютер",
    cursor: "лимит Cursor",
    grok: "лимит Grok",
    text: "",
    board: "плата",
  };
  return map[widget.kind];
}
