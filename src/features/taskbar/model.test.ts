import { describe, expect, it } from "vitest";

import { hexToHsv, hexToRgb, hsvToHex, rgbToHex } from "./color-picker";
import {
  getCachedBt,
  getCachedLang,
  getCachedNotifs,
  getCachedOutputs,
  getCachedQuick,
  getCachedTray,
  getCachedWifi,
  resetFlyoutCache,
  selectTrayIcons,
  setCachedBt,
  setCachedLang,
  setCachedNotifs,
  setCachedOutputs,
  setCachedQuick,
  setCachedTray,
  setCachedWifi,
} from "./flyout/cache";
import { clampDock, defaultDock, dockFace, dockParts, dockPrefsKey, formatDockDate, formatDockTime, shortTitle, type DockPrefs } from "./model";
import { buildDockNotchPath, dockNotchContentTransform } from "./dock-notch";
import { deriveDockThemeVars, readStoredDockThemes, upsertDockTheme } from "./themes";
import { adjustMoveIndex, computeBarInsertIndex, computeGridInsertIndex, type RectLike } from "./tray-dnd";

describe("dock title", () => {
  it("keeps the folder name from an explorer caption", () => {
    expect(shortTitle("Документы - File Explorer", 18)).toBe("Документы");
    expect(shortTitle("Документы — Проводник", 18)).toBe("Документы");
  });

  it("drops the browser name and trims a long page", () => {
    expect(shortTitle("Заметки - Google Chrome", 18)).toBe("Заметки");
    expect(shortTitle("Очень длинный заголовок окна", 8)).toBe("Очень д…");
  });
});

describe("dock prefs", () => {
  it("keeps a switch off when the rest stays on", () => {
    const next = clampDock({
      ...defaultDock(),
      start: false,
      date: false,
      lang: false,
      network: false,
      volume: false,
      tray: false,
      height: 80,
      icon: 44,
      margin: -4,
    });
    expect(next.start).toBe(false);
    expect(next.date).toBe(false);
    expect(next.lang).toBe(false);
    expect(next.network).toBe(false);
    expect(next.volume).toBe(false);
    expect(next.tray).toBe(false);
    expect(next.height).toBe(80);
    expect(next.icon).toBe(44);
    expect(next.margin).toBe(0);
  });

  it("allows custom auto-hide timings within safety bounds", () => {
    const next = clampDock({ ...defaultDock(), autoHide: true, showMs: 4000, hideMs: -20 });
    expect(next.autoHide).toBe(true);
    expect(next.showMs).toBe(4000);
    expect(next.hideMs).toBe(0);
    expect(clampDock({ ...defaultDock(), revealZone: 4 }).revealZone).toBe(4);
    expect(clampDock({ ...defaultDock(), revealZone: 800 }).revealZone).toBe(800);
    expect(clampDock({ ...defaultDock(), revealZone: 2500 }).revealZone).toBe(1000);
    expect(defaultDock().revealWidth).toBe(100);
    expect(clampDock({ ...defaultDock(), revealWidth: 2 }).revealWidth).toBe(10);
    expect(clampDock({ ...defaultDock(), revealWidth: 140 }).revealWidth).toBe(140);
    expect(clampDock({ ...defaultDock(), revealWidth: 999 }).revealWidth).toBe(500);
    expect(defaultDock().peek).toBe(0);
    expect(clampDock({ ...defaultDock(), peek: -3 }).peek).toBe(0);
    expect(clampDock({ ...defaultDock(), peek: 40 }).peek).toBe(40);
  });

  it("remembers every button switch", () => {
    const next = clampDock({
      ...defaultDock(),
      start: false,
      date: false,
      seconds: true,
      hour24: true,
      lang: false,
      network: false,
      volume: false,
      tray: false,
      trayHidden: true,
      blur: false,
      minimizeActive: false,
      groupApps: false,
      overFullscreen: true,
      accentSystem: false,
    });
    expect(next).toMatchObject({
      start: false,
      date: false,
      seconds: true,
      hour24: true,
      lang: false,
      network: false,
      volume: false,
      tray: false,
      trayHidden: true,
      blur: false,
      minimizeActive: false,
      groupApps: false,
      overFullscreen: true,
      accentSystem: false,
    });
  });

  it("drops empty groups so a clock-only bar has no divider", () => {
    expect(
      dockParts({ start: false, tray: false, lang: false, network: false, volume: false }, 0),
    ).toEqual(["clock"]);
    expect(dockParts({ start: true, tray: false, lang: true, network: false, volume: false }, 2)).toEqual([
      "start",
      "apps",
      "tray",
      "clock",
    ]);
  });

  it("formats the clock without a stray second hand", () => {
    const date = new Date(2026, 10, 28, 21, 17, 4);
    expect(formatDockTime(date, true, false)).toBe("21:17");
    expect(formatDockTime(date, true, true)).toBe("21:17:04");
    expect(formatDockDate(date)).toBe("28.11.2026");
    expect(formatDockTime(date, false, false).includes("04")).toBe(false);
  });

  it("preserves custom values and enforces safety bounds", () => {
    const next = clampDock({
      ...defaultDock(),
      height: 4,
      opacity: 200,
      radius: 48,
      margin: 48,
      gap: 24,
      accent: "gold",
      monitor: "cursor",
    });
    expect(next.height).toBe(16);
    expect(next.opacity).toBe(100);
    expect(next.radius).toBe(48);
    expect(next.margin).toBe(48);
    expect(next.gap).toBe(24);
    expect(next.accent).toBe("#EABB39");
    expect(next.monitor).toBe("cursor");
    expect(clampDock({ ...defaultDock(), opacity: 20 }).opacity).toBe(20);
  });
});

const LIVE_SETTINGS: [keyof DockPrefs, DockPrefs[keyof DockPrefs]][] = [
  ["enabled", false],
  ["height", 64],
  ["icon", 30],
  ["radius", 4],
  ["opacity", 50],
  ["blur", false],
  ["margin", 24],
  ["gap", 12],
  ["start", false],
  ["label", false],
  ["labelLen", 8],
  ["date", false],
  ["seconds", true],
  ["hour24", true],
  ["lang", false],
  ["network", false],
  ["volume", false],
  ["tray", false],
  ["trayHidden", true],
  ["sensors", true],
  ["ups", false],
  ["minimizeActive", false],
  ["preview", false],
  ["previewRam", false],
  ["groupApps", false],
  ["overFullscreen", true],
  ["autoHide", true],
  ["showMs", 480],
  ["hideMs", 720],
  ["revealZone", 96],
  ["revealWidth", 140],
  ["peek", 6],
  ["monitor", "cursor"],
  ["search", true],
  ["appsEdge", "left"],
  ["toolsPlace", "above"],
  ["style", "notch"],
  ["accentSystem", false],
  ["accent", "#3366AA"],
  ["theme", "lumen"],
  ["customTheme", { bg: "#112233", ink: "#f0f4f8", surface: "#223344", accent: "#88ccff" }],
];

describe("each dock setting reaches the live bar", () => {
  const now = new Date(2026, 10, 28, 22, 16, 5);
  const snap = {
    accent: "#112233",
    lang: "РУС",
    apps: [{ hwnd: "1", title: "Заметки", icon: "", active: true }],
  };

  it.each(LIVE_SETTINGS)("%s", (key, value) => {
    const base = defaultDock();
    const next = clampDock({ ...base, [key]: value });
    expect(next[key]).toEqual(value);
    expect(dockPrefsKey(next)).not.toBe(dockPrefsKey(base));
    expect(dockFace(next, snap, now)).not.toEqual(dockFace(base, snap, now));
    expect(dockFace(next, snap, now)[key]).toEqual(value);
  });

  it("covers every saved field", () => {
    const keys = Object.keys(defaultDock()).sort();
    expect(LIVE_SETTINGS.map(([key]) => key).sort()).toEqual(keys);
  });
});

describe("dock theme derivation", () => {
  it("defaults to Windows 11 neutral dark palette", () => {
    const vars = deriveDockThemeVars(defaultDock());
    expect(vars["--dock-bg-rgb"]).toBe("32, 32, 32");
    expect(vars["--shell-bg"]).toBe("rgba(32, 32, 32, 0.92)");
    expect(vars["--dock-flyout-bg"]).toBe(vars["--shell-bg"]);
    expect(vars["--dock-ink"]).toBe("#f3f3f3");
    expect(vars["--dock-accent"]).toBe("#c6c6c6");
    expect(vars["--dock-accent-ink"]).toBe("#161616");
  });

  it("builds notch SVG paths and content transforms for edge-attached mode", () => {
    const collapsed = buildDockNotchPath(360, 52, 0, 14, false);
    expect(collapsed).toMatch(/^M [\d.]+ 0 L [\d.]+ 0 Z$/);

    const open = buildDockNotchPath(360, 52, 1, 14, false);
    expect(open).toContain("C ");
    expect(open).toContain("A ");
    expect(open).toContain("52.00");

    const openVert = buildDockNotchPath(52, 360, 1, 14, true);
    expect(openVert).toContain("C ");
    expect(openVert).toContain("52.00");

    expect(dockNotchContentTransform(0, "bottom", 52)).toBe("translate3d(0, 52.00px, 0)");
    expect(dockNotchContentTransform(1, "bottom", 52)).toBe("translate3d(0, 0.00px, 0)");
    expect(dockNotchContentTransform(0, "top", 52)).toBe("translate3d(0, -52.00px, 0)");
  });

  it("derives light palette and high-contrast accent ink for windows-light", () => {
    const vars = deriveDockThemeVars({ ...defaultDock(), theme: "windows-light", customTheme: null });
    expect(vars["--dock-bg-rgb"]).toBe("243, 243, 243");
    expect(vars["--dock-ink"]).toBe("#1a1a1a");
    expect(vars["--dock-accent"]).toBe("#0067c0");
    expect(vars["--dock-accent-ink"]).toBe("#ffffff");
  });

  it("applies customTheme colors when provided", () => {
    const vars = deriveDockThemeVars({
      ...defaultDock(),
      theme: "windows",
      customTheme: { bg: "#18202c", ink: "#eef2ff", surface: "#273244", accent: "#60a5fa" },
    });
    expect(vars["--dock-bg-rgb"]).toBe("24, 32, 44");
    expect(vars["--dock-ink"]).toBe("#eef2ff");
    expect(vars["--dock-tile"]).toBe("#273244");
    expect(vars["--dock-accent"]).toBe("#60a5fa");
    expect(vars["--dock-sheen"]).toBeUndefined();
  });
});

describe("dock color picker math", () => {
  it("converts hex and rgb roundtrips accurately", () => {
    for (const [hex, rgb] of [
      ["#000000", { r: 0, g: 0, b: 0 }],
      ["#ffffff", { r: 255, g: 255, b: 255 }],
      ["#6b6b6b", { r: 107, g: 107, b: 107 }],
      ["#3b82f6", { r: 59, g: 130, b: 246 }],
      ["#eabb39", { r: 234, g: 187, b: 57 }],
    ] as const) {
      expect(hexToRgb(hex)).toEqual(rgb);
      expect(rgbToHex(rgb.r, rgb.g, rgb.b)).toBe(hex);
    }
  });

  it("roundtrips hex <-> hsv across neutrals and saturated colors", () => {
    for (const hex of ["#000000", "#ffffff", "#6b6b6b", "#ff0000", "#10b981", "#3b82f6", "#eabb39"]) {
      const hsv = hexToHsv(hex);
      expect(hsvToHex(hsv.h, hsv.s, hsv.v)).toBe(hex);
    }
  });
});

describe("flyout cache", () => {
  it("returns only hidden tray icons", () => {
    const visible = { id: "v1", tip: "Visible", icon: "", hidden: false };
    const hidden = { id: "h1", tip: "Hidden", icon: "", hidden: true };
    expect(selectTrayIcons([visible, hidden])).toEqual([hidden]);
    expect(selectTrayIcons([visible])).toEqual([]);
    expect(selectTrayIcons([])).toEqual([]);
  });

  it("stores, reads, and resets cached flyout snapshots", () => {
    resetFlyoutCache();
    expect(getCachedTray()).toBeNull();
    expect(getCachedLang()).toBeNull();
    expect(getCachedQuick()).toBeNull();
    expect(getCachedWifi()).toBeNull();
    expect(getCachedBt()).toBeNull();
    expect(getCachedOutputs()).toBeNull();
    expect(getCachedNotifs()).toBeNull();

    setCachedTray([{ id: "1", tip: "App", icon: "", hidden: true }]);
    setCachedLang([{ hkl: "0419", code: "РУС", name: "Русский", layoutName: "Русская", active: true }]);
    setCachedQuick({
      wifiAvailable: true,
      wifiEnabled: true,
      wifiSsid: "Home",
      btAvailable: true,
      btEnabled: false,
      btLabel: "Не подключено",
      nightLight: false,
      volume: 60,
      muted: false,
      outputName: "Speakers",
    });
    setCachedWifi([{ ssid: "Home", signal: 90, secured: true, connected: true, hasProfile: true }]);
    setCachedBt([{ id: "bt1", name: "Mouse", address: "11:22:33:44:55:66", connected: true, kind: "mouse", battery: 80 }]);
    setCachedOutputs([{ id: "out1", name: "Speakers", form: "speakers", selected: true }]);
    setCachedNotifs({ dnd: true, items: [] });

    expect(getCachedTray()).toHaveLength(1);
    expect(getCachedLang()).toHaveLength(1);
    expect(getCachedQuick()?.wifiSsid).toBe("Home");
    expect(getCachedWifi()).toHaveLength(1);
    expect(getCachedBt()).toHaveLength(1);
    expect(getCachedOutputs()).toHaveLength(1);
    expect(getCachedNotifs()?.dnd).toBe(true);

    resetFlyoutCache();
    expect(getCachedTray()).toBeNull();
    expect(getCachedQuick()).toBeNull();
    expect(getCachedNotifs()).toBeNull();
  });
});

describe("upsertDockTheme", () => {
  it("updates an existing custom dock theme in place when id is passed", () => {
    const store = new Map<string, string>();
    const prevWindow = (globalThis as { window?: unknown }).window;
    (globalThis as { window?: unknown }).window = {
      localStorage: {
        getItem: (key: string) => store.get(key) ?? null,
        setItem: (key: string, value: string) => {
          store.set(key, value);
        },
        removeItem: (key: string) => {
          store.delete(key);
        },
      },
    };
    try {
      const first = upsertDockTheme(
        "Ночь",
        { bg: "#101012", ink: "#f4f4f5", surface: "#202024", accent: "#aabbcc" },
        undefined,
        90,
      );
      const second = upsertDockTheme(
        "День",
        { bg: "#f3f3f3", ink: "#1a1a1a", surface: "#e2e2e2", accent: "#0067c0" },
        undefined,
        100,
      );
      expect(first).not.toBeNull();
      expect(second).not.toBeNull();

      const updated = upsertDockTheme(
        "Ночь v2",
        { bg: "#0d1117", ink: "#ffffff", surface: "#161b22", accent: "#58a6ff" },
        first!.id,
        82,
      );
      expect(updated).toEqual({
        id: first!.id,
        name: "Ночь v2",
        bg: "#0d1117",
        ink: "#ffffff",
        surface: "#161b22",
        accent: "#58a6ff",
        opacity: 82,
      });

      const list = readStoredDockThemes();
      expect(list).toHaveLength(2);
      expect(list[0]).toEqual(updated);
      expect(list[1]?.id).toBe(second!.id);
    } finally {
      if (prevWindow === undefined) {
        delete (globalThis as { window?: unknown }).window;
      } else {
        (globalThis as { window?: unknown }).window = prevWindow;
      }
    }
  });
});

function rect(left: number, top: number, width: number, height: number): RectLike {
  return { left, top, right: left + width, bottom: top + height, width, height };
}

describe("tray dnd math", () => {
  it("computes horizontal and vertical bar insertion indices", () => {
    const horizontal = [rect(10, 0, 30, 36), rect(42, 0, 30, 36), rect(74, 0, 30, 36)];
    expect(computeBarInsertIndex(horizontal, 12, 10, false)).toBe(0);
    expect(computeBarInsertIndex(horizontal, 35, 10, false)).toBe(1);
    expect(computeBarInsertIndex(horizontal, 60, 10, false)).toBe(2);
    expect(computeBarInsertIndex(horizontal, 95, 10, false)).toBe(3);
    expect(computeBarInsertIndex([], 10, 10, false)).toBe(0);

    const vertical = [rect(0, 10, 36, 30), rect(0, 42, 36, 30)];
    expect(computeBarInsertIndex(vertical, 10, 20, true)).toBe(0);
    expect(computeBarInsertIndex(vertical, 10, 50, true)).toBe(1);
    expect(computeBarInsertIndex(vertical, 10, 70, true)).toBe(2);
  });

  it("computes multi-row grid insertion indices", () => {
    expect(computeGridInsertIndex([], 20, 20)).toBe(0);
    const cells = [
      rect(10, 10, 42, 42),
      rect(56, 10, 42, 42),
      rect(102, 10, 42, 42),
      rect(148, 10, 42, 42),
      rect(194, 10, 42, 42),
      rect(10, 56, 42, 42),
      rect(56, 56, 42, 42),
    ];
    expect(computeGridInsertIndex(cells, 20, 25)).toBe(0);
    expect(computeGridInsertIndex(cells, 45, 25)).toBe(1);
    expect(computeGridInsertIndex(cells, 230, 25)).toBe(5);
    expect(computeGridInsertIndex(cells, 20, 70)).toBe(5);
    expect(computeGridInsertIndex(cells, 85, 70)).toBe(7);
    // Below bottom row still snaps to nearest bottom row cell
    expect(computeGridInsertIndex(cells, 120, 120)).toBe(7);
  });

  it("adjusts move index when reordering within the same list", () => {
    expect(adjustMoveIndex(3, 0)).toBe(2);
    expect(adjustMoveIndex(1, 3)).toBe(1);
    expect(adjustMoveIndex(2, -1)).toBe(2);
  });
});
