import { defaultOpts, type PanelLive, type PanelWidget, type WidgetOpts } from "@entities/panel";
import { formatBytes, percent } from "@shared/lib/format";
import type { CursorStatus, DeviceBattery, GrokUsage, MachineStats } from "@shared/model/types";

const PRAYER_NAMES = ["фаджр", "зухр", "аср", "магриб", "иша"] as const;

export function chipBudget(gw: number, gh: number, h: number) {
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

export function optsOf(widget: PanelWidget): WidgetOpts {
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
      chips: times.map((timeStr, index) => `${names[index]} ${timeStr}`),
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
    const used =
      widget.kind === "ram"
        ? stats.memUsed
        : widget.kind === "vram"
          ? stats.gpuMemUsed
          : live.diskUsed;
    const total =
      widget.kind === "ram"
        ? stats.memTotal
        : widget.kind === "vram"
          ? stats.gpuMemTotal
          : live.diskTotal;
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
      live.printState === "pause"
        ? "пауза"
        : live.printState === "done"
          ? "готово"
          : live.printState === "prep"
            ? "готовится"
            : "";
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

export function numeric(value: string) {
  return /^-?\d+$/.test(value);
}

export const UNIT: Partial<Record<PanelWidget["kind"], string>> = {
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

export function coreCols(count: number) {
  if (count <= 4) return Math.max(count, 1);
  if (count <= 8) return 4;
  if (count <= 12) return 6;
  return 8;
}

export function labelOf(widget: PanelWidget) {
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
