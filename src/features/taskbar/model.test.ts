import { describe, expect, it } from "vitest";

import { clampDock, defaultDock, dockFace, dockParts, dockPrefsKey, formatDockDate, formatDockTime, shortTitle, type DockPrefs } from "./model";

describe("dock title", () => {
  it("keeps the folder name from an explorer caption", () => {
    expect(shortTitle("mk - File Explorer", 18)).toBe("mk");
    expect(shortTitle("mk — Проводник", 18)).toBe("mk");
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
      margin: -4,
    });
    expect(next.start).toBe(false);
    expect(next.date).toBe(false);
    expect(next.lang).toBe(false);
    expect(next.network).toBe(false);
    expect(next.volume).toBe(false);
    expect(next.tray).toBe(false);
    expect(next.height).toBe(72);
    expect(next.margin).toBe(0);
  });

  it("keeps auto-hide timings inside the slider range", () => {
    const next = clampDock({ ...defaultDock(), autoHide: true, showMs: 4000, hideMs: -20 });
    expect(next.autoHide).toBe(true);
    expect(next.showMs).toBe(1500);
    expect(next.hideMs).toBe(0);
    expect(clampDock({ ...defaultDock(), revealZone: 4 }).revealZone).toBe(8);
    expect(clampDock({ ...defaultDock(), revealZone: 800 }).revealZone).toBe(240);
    expect(defaultDock().peek).toBe(0);
    expect(clampDock({ ...defaultDock(), peek: -3 }).peek).toBe(0);
    expect(clampDock({ ...defaultDock(), peek: 40 }).peek).toBe(24);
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

  it("clamps sliders and keeps a valid accent", () => {
    const next = clampDock({ ...defaultDock(), height: 4, opacity: 200, accent: "gold", monitor: "cursor" });
    expect(next.height).toBe(40);
    expect(next.opacity).toBe(100);
    expect(next.accent).toBe("#EABB39");
    expect(next.monitor).toBe("cursor");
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
