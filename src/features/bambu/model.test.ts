import { describe, expect, it } from "vitest";
import { freshPrint, stateLabel, duration, trayActive, completionClock, speedLabel } from "./model";
import type { BambuSnapshot } from "@shared/api/bambu";

const fixture: BambuSnapshot = {
  connection: "online", message: null, updatedAt: 1_000,
  print: { pct: 42, left: 90, leftUpdatedAt: 1_000, name: "test", state: "run", layer: 21, layers: 50,
    nozzle: 210, nozzleTarget: 215, bed: 59, bedTarget: 60, chamber: null,
    speedLevel: 2, printError: null, hms: [], ams: [], external: null, activeTray: 255 },
};

describe("Bambu monitor", () => {
  it("only exposes fresh connected telemetry", () => {
    expect(freshPrint(fixture, 5_000)?.pct).toBe(42);
    expect(freshPrint(fixture, 36_001)).toBeNull();
    expect(freshPrint({ ...fixture, connection: "offline" }, 5_000)).toBeNull();
  });
  it("does not claim unknown or paused printing is active", () => {
    expect(stateLabel("unsupported")).toBe("Статус не получен");
    expect(stateLabel("unknown")).toBe("Неизвестный статус");
    expect(completionClock({ ...fixture, print: { ...fixture.print!, state: "pause" } }, 5_000)).toBeNull();
    expect(completionClock(fixture, 5_000)).toMatch(/\d{2}:\d{2}/);
    expect(duration(null)).toBe("—");
    expect(duration(90)).toBe("1 ч 30 мин");
    expect(speedLabel(999)).toBe("—");
  });
  it("anchors ETA to the estimate report, not unrelated newer telemetry", () => {
    const start = Date.UTC(2026, 11, 22, 12, 0, 50);
    const first = { ...fixture, updatedAt: start, print: { ...fixture.print!, left: 10, leftUpdatedAt: start } };
    const next = { ...first, updatedAt: start + 20_000, print: { ...first.print!, nozzle: 215 } };
    const expected = new Date(start + 600_000).toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
    expect(completionClock(first, start)).toBe(expected);
    expect(completionClock(next, start + 20_000)).toBe(expected);
    const explicit = { ...next, print: { ...next.print!, leftUpdatedAt: start + 20_000 } };
    expect(completionClock(explicit, start + 20_000)).not.toBe(expected);
    expect(completionClock({ ...next, print: { ...next.print!, leftUpdatedAt: null } }, start + 20_000)).toBeNull();
  });
  it("distinguishes no active tray from external and AMS", () => {
    expect(trayActive(255, 0, 0, false)).toBe(false);
    expect(trayActive(254, null, 254, false)).toBe(true);
    expect(trayActive(5, 1, 1, false)).toBe(true);
    expect(trayActive(5, 1, 1, true)).toBe(false);
    expect(trayActive(null, 0, 0, null)).toBe(false);
  });
});
