import type {
  DockApp,
  DockAppWindow,
  DockEdge,
  DockLive,
  DockPrefs,
  DockSnapshot,
  DockStyle,
  DockThemeColors,
  DockTray,
  ToolsPlace,
} from "@shared/model/types";
import { isDockThemeId, sanitizeDockThemeColors } from "./themes";

export type {
  DockApp,
  DockAppWindow,
  DockEdge,
  DockLive,
  DockPrefs,
  DockSnapshot,
  DockStyle,
  DockThemeColors,
  DockTray,
  ToolsPlace,
};

export function defaultDock(): DockPrefs {
  return {
    enabled: true,
    height: 52,
    icon: 22,
    radius: 14,
    opacity: 92,
    blur: true,
    margin: 8,
    gap: 2,
    start: true,
    search: false,
    label: true,
    labelLen: 18,
    date: true,
    seconds: false,
    hour24: false,
    lang: true,
    network: true,
    volume: true,
    tray: true,
    trayHidden: false,
    sensors: false,
    ups: true,
    minimizeActive: true,
    preview: true,
    previewRam: true,
    groupApps: true,
    overFullscreen: false,
    autoHide: false,
    showMs: 200,
    hideMs: 200,
    revealZone: 32,
    revealWidth: 100,
    peek: 0,
    monitor: "primary",
    appsEdge: "bottom",
    toolsPlace: "right",
    style: "floating",
    accentSystem: true,
    accent: "#EABB39",
    theme: "windows",
    customTheme: null,
  };
}

export function clampEdge(value: string | undefined): DockEdge {
  return value === "top" || value === "left" || value === "right" ? value : "bottom";
}

export function edgeIsSide(edge: DockEdge) {
  return edge === "left" || edge === "right";
}

export function clampToolsPlace(value: string | undefined): ToolsPlace {
  return value === "left" || value === "above" || value === "below" ? value : "right";
}

export function clampDockStyle(value: string | undefined): DockStyle {
  return value === "notch" ? "notch" : "floating";
}

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

export function clampDock(value: Partial<DockPrefs>): DockPrefs {
  const next = { ...defaultDock(), ...value };
  next.height = clamp(Math.round(Number.isFinite(next.height) ? next.height : 52), 16, 400);
  next.icon = clamp(Math.round(Number.isFinite(next.icon) ? next.icon : 22), 4, 256);
  next.radius = clamp(Math.round(Number.isFinite(next.radius) ? next.radius : 14), 0, 200);
  next.opacity = clamp(Math.round(Number.isFinite(next.opacity) ? next.opacity : 92), 0, 100);
  next.margin = clamp(Math.round(Number.isFinite(next.margin) ? next.margin : 8), 0, 400);
  next.gap = clamp(Math.round(Number.isFinite(next.gap) ? next.gap : 2), 0, 200);
  next.labelLen = clamp(Math.round(Number.isFinite(next.labelLen) ? next.labelLen : 18), 1, 200);
  next.autoHide = Boolean(next.autoHide);
  next.sensors = Boolean(next.sensors);
  next.ups = next.ups !== false;
  next.preview = Boolean(next.preview);
  next.previewRam = next.previewRam !== false;
  next.groupApps = Boolean(next.groupApps);
  next.showMs = clamp(Math.round(Number.isFinite(next.showMs) ? next.showMs : 200), 0, 10000);
  next.hideMs = clamp(Math.round(Number.isFinite(next.hideMs) ? next.hideMs : 200), 0, 10000);
  next.revealZone = clamp(Math.round(Number.isFinite(next.revealZone) ? next.revealZone : 32), 1, 1000);
  next.revealWidth = clamp(Math.round(Number.isFinite(next.revealWidth) ? next.revealWidth : 100), 10, 500);
  next.peek = clamp(Math.round(Number.isFinite(next.peek) ? next.peek : 0), 0, 400);
  next.monitor = next.monitor === "cursor" ? "cursor" : "primary";
  next.search = Boolean(next.search);
  next.appsEdge = clampEdge(next.appsEdge);
  next.toolsPlace = clampToolsPlace(next.toolsPlace);
  next.style = clampDockStyle(next.style);
  next.accent = /^#[0-9a-fA-F]{6}$/.test(next.accent) ? next.accent : "#EABB39";
  next.theme = isDockThemeId(next.theme) ? next.theme : "windows";
  next.customTheme = sanitizeDockThemeColors(next.customTheme);
  return next;
}

export type DockPart = "start" | "apps" | "tray" | "clock";

export function dockPrefsKey(prefs: DockPrefs): string {
  return (Object.keys(defaultDock()) as (keyof DockPrefs)[])
    .sort()
    .map((key) =>
      key === "customTheme"
        ? `${key}:${JSON.stringify(prefs[key] ?? null)}`
        : `${key}:${String(prefs[key])}`,
    )
    .join("|");
}

export function dockFace(
  prefs: DockPrefs,
  snapshot: Pick<DockSnapshot, "accent" | "lang" | "apps">,
  now: Date,
) {
  return {
    ...prefs,
    time: formatDockTime(now, prefs.hour24, prefs.seconds),
    dateText: prefs.date ? formatDockDate(now) : "",
    accentColor: prefs.accentSystem ? snapshot.accent || prefs.accent : prefs.accent,
    langText: prefs.lang ? snapshot.lang : "",
    parts: dockParts(prefs, snapshot.apps.length),
  };
}

export function dockParts(
  prefs: Pick<DockPrefs, "start" | "tray" | "lang" | "network" | "volume">,
  appCount: number,
): DockPart[] {
  const parts: DockPart[] = [];
  if (prefs.start) parts.push("start");
  if (appCount > 0) parts.push("apps");
  if (prefs.tray || prefs.lang || prefs.network || prefs.volume) parts.push("tray");
  parts.push("clock");
  return parts;
}

export function formatDockDate(date: Date) {
  const day = String(date.getDate()).padStart(2, "0");
  const month = String(date.getMonth() + 1).padStart(2, "0");
  return `${day}.${month}.${date.getFullYear()}`;
}

export function formatDockTime(date: Date, hour24: boolean, seconds: boolean) {
  if (!hour24) {
    return new Intl.DateTimeFormat(undefined, {
      hour: "2-digit",
      minute: "2-digit",
      second: seconds ? "2-digit" : undefined,
    }).format(date);
  }
  const hours = String(date.getHours()).padStart(2, "0");
  const minutes = String(date.getMinutes()).padStart(2, "0");
  const tail = seconds ? `:${String(date.getSeconds()).padStart(2, "0")}` : "";
  return `${hours}:${minutes}${tail}`;
}

const APP_TAIL =
  /^(File Explorer|Проводник|Google Chrome|Microsoft Edge|Mozilla Firefox|Яндекс Браузер|Yandex|Visual Studio Code|Cursor)$/i;

export function shortTitle(title: string, max: number): string {
  const clean = title.replace(/\s+/g, " ").trim();
  const parts = clean.split(/\s+[—–-]\s+/);
  let head = clean;
  if (parts.length > 1) {
    const tail = parts[parts.length - 1] ?? "";
    if (APP_TAIL.test(tail) || tail.length <= 22) {
      head = parts.slice(0, -1).join(" — ").trim();
    }
  }
  const text = head || clean;
  if (text.length <= max) return text;
  return `${text.slice(0, Math.max(1, max - 1))}…`;
}

function svg(body: string) {
  return `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">${body}</svg>`,
  )}`;
}

export const SAMPLE_DOCK: DockSnapshot = {
  lang: "РУС",
  online: true,
  volume: 62,
  muted: false,
  micAvailable: true,
  micMuted: false,
  accent: "#EABB39",
  fullscreen: false,
  apps: [
    {
      hwnd: "1",
      title: "Документы - File Explorer",
      active: true,
      icon: svg(
        `<path fill="#F2C14E" d="M2 7h8l2 2h10v9H2z"/><path fill="#E2AE32" d="M2 10h20v8H2z"/>`,
      ),
    },
    {
      hwnd: "2",
      title: "Яндекс",
      active: false,
      icon: svg(`<circle cx="12" cy="12" r="9" fill="#fff"/><path fill="#FC3F1D" d="M13 6h2.2v12H13V6z"/>`),
    },
    {
      hwnd: "3",
      title: "Яндекс",
      active: false,
      icon: svg(`<circle cx="12" cy="12" r="9" fill="#fff"/><path fill="#FC3F1D" d="M13 6h2.2v12H13V6z"/>`),
    },
    {
      hwnd: "4",
      title: "Obsidian",
      active: false,
      icon: svg(`<path fill="#7C5CFF" d="M12 2 20 8.5 12 22 4 8.5z"/>`),
    },
    {
      hwnd: "5",
      title: "Сетка",
      active: false,
      icon: svg(
        `<rect x="3" y="3" width="7" height="7" rx="1.5" fill="#9aa"/><rect x="14" y="3" width="7" height="7" rx="1.5" fill="#9aa"/><rect x="3" y="14" width="7" height="7" rx="1.5" fill="#9aa"/><rect x="14" y="14" width="7" height="7" rx="1.5" fill="#9aa"/>`,
      ),
    },
    {
      hwnd: "6",
      title: "Telegram",
      active: false,
      icon: svg(`<circle cx="12" cy="12" r="10" fill="#2AABEE"/><path fill="#fff" d="M6 12.2 17.2 7.8 14.6 17l-3.2-2.4-2.2 2.1z"/>`),
    },
    {
      hwnd: "7",
      title: "ChatGPT",
      active: false,
      icon: svg(`<circle cx="12" cy="12" r="9" fill="none" stroke="#eee" stroke-width="1.4"/><circle cx="12" cy="12" r="2.2" fill="#eee"/>`),
    },
    {
      hwnd: "8",
      title: "Cube",
      active: false,
      icon: svg(`<path fill="#ddd" d="M12 3 20 8v8l-8 5-8-5V8z"/><path fill="#999" d="M12 13V3l8 5-8 5z"/>`),
    },
  ],
  tray: [
    {
      id: "incy",
      tip: "IN CY",
      hidden: false,
      icon: svg(`<rect x="4" y="4" width="16" height="16" rx="4" fill="#182315"/><text x="12" y="15.5" text-anchor="middle" font-size="8" font-weight="700" fill="#A3E635">IN</text>`),
    },
    {
      id: "bee",
      tip: "Пчела",
      hidden: false,
      icon: svg(`<circle cx="12" cy="12" r="7" fill="#F5C451"/><path stroke="#222" stroke-width="1.4" d="M8 12h8M9 9.5h6M9 14.5h6"/>`),
    },
    {
      id: "tg",
      tip: "Telegram",
      hidden: true,
      icon: svg(`<circle cx="12" cy="12" r="9" fill="#2AABEE"/><path fill="#fff" d="M7 12.2 16.5 8.5 14.2 16l-2.6-2-1.8 1.7z"/>`),
    },
    {
      id: "nv",
      tip: "NVIDIA",
      hidden: true,
      icon: svg(`<rect x="4" y="5" width="16" height="14" rx="3" fill="#76B900"/><path fill="#111" d="M7 12c2.5-3 6.5-3 9 0-2.5 3-6.5 3-9 0z"/>`),
    },
  ],
};
