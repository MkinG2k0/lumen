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
import { deriveDockThemeVars } from "./themes";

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
  ["minimizeActive", false],
  ["preview", false],
  ["overFullscreen", true],
  ["autoHide", true],
  ["showMs", 480],
  ["hideMs", 720],
  ["revealZone", 96],
  ["peek", 6],
  ["monitor", "cursor"],
  ["search", true],
  ["appsEdge", "left"],
  ["toolsPlace", "above"],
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
    expect(vars["--dock-ink"]).toBe("#f3f3f3");
    expect(vars["--dock-accent"]).toBe("#c6c6c6");
    expect(vars["--dock-accent-ink"]).toBe("#161616");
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
  it("prefers hidden tray icons when present and falls back to all icons otherwise", () => {
    const visible = { id: "v1", tip: "Visible", icon: "", hidden: false };
    const hidden = { id: "h1", tip: "Hidden", icon: "", hidden: true };
    expect(selectTrayIcons([visible, hidden])).toEqual([hidden]);
    expect(selectTrayIcons([visible])).toEqual([visible]);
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
