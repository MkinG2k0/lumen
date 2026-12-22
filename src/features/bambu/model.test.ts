import { describe, expect, it } from "vitest";
import { freshPrint, stateLabel, duration, trayActive, completionClock, speedLabel } from "./model";
import type { BambuSnapshot } from "@shared/api/bambu";

const fixture: BambuSnapshot = {
  connection: "online", message: null, updatedAt: 1_000,
  print: { pct: 42, left: 90, name: "test", state: "run", layer: 21, layers: 50,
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
  it("distinguishes no active tray from external and AMS", () => {
    expect(trayActive(255, 0, 0, false)).toBe(false);
    expect(trayActive(254, null, 254, false)).toBe(true);
    expect(trayActive(5, 1, 1, false)).toBe(true);
    expect(trayActive(5, 1, 1, true)).toBe(false);
    expect(trayActive(null, 0, 0, null)).toBe(false);
  });
});
