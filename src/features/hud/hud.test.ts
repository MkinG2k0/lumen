import { describe, expect, it } from "vitest";

import { sampleHwMon } from "@shared/api/mocks";
import {
  activeSceneOf,
  addWidgetToScene,
  createBuiltinScenes,
  createDefaultHudConfig,
  createSceneInConfig,
  deleteActiveScene,
  duplicateActiveScene,
  formatHudSensorValue,
  importSceneJson,
  moveWidgetInScene,
  normalizeLpcSensorId,
  removeWidgetFromScene,
  renameActiveScene,
  resizeWidgetInScene,
  resolveHudSensor,
} from "./model";

describe("hud model & presets", () => {
  it("provides 3 built-in FPS Monitor presets out of the box", () => {
    const scenes = createBuiltinScenes();
    expect(scenes.map((s) => s.preset)).toEqual(["compact", "classic", "full"]);
    expect(scenes[0]!.name).toBe("Компактная строка");
    expect(scenes[1]!.name).toBe("Классический FPS Monitor");
    expect(scenes[2]!.name).toBe("Полный разбор");
    for (const scene of scenes) {
      expect(scene.widgets.length).toBeGreaterThanOrEqual(4);
      expect(scene.widgets.some((w) => w.kind === "fps")).toBe(true);
    }
  });

  it("supports designer widget operations: add, move with snap, resize, remove", () => {
    const base = createDefaultHudConfig();
    const initialCount = activeSceneOf(base).widgets.length;

    const { config: added, widgetId } = addWidgetToScene(base, "graph");
    expect(activeSceneOf(added).widgets.length).toBe(initialCount + 1);

    const moved = moveWidgetInScene(added, widgetId, 27, 43, true);
    const movedWidget = activeSceneOf(moved).widgets.find((w) => w.id === widgetId);
    expect(movedWidget?.x).toBe(24);
    expect(movedWidget?.y).toBe(40);

    const resized = resizeWidgetInScene(moved, widgetId, 305, 83, true);
    const resizedWidget = activeSceneOf(resized).widgets.find((w) => w.id === widgetId);
    expect(resizedWidget?.w).toBe(304);
    expect(resizedWidget?.h).toBe(80);

    const removed = removeWidgetFromScene(resized, widgetId);
    expect(activeSceneOf(removed).widgets.length).toBe(initialCount);
  });

  it("manages scenes: create, duplicate, rename, delete, import/export JSON", () => {
    let cfg = createDefaultHudConfig();
    cfg = createSceneInConfig(cfg, "Киберпанк");
    expect(cfg.scenes.length).toBe(4);
    expect(activeSceneOf(cfg).name).toBe("Киберпанк");

    cfg = renameActiveScene(cfg, "Киберпанк 4K");
    expect(activeSceneOf(cfg).name).toBe("Киберпанк 4K");

    cfg = duplicateActiveScene(cfg);
    expect(cfg.scenes.length).toBe(5);
    expect(activeSceneOf(cfg).name).toBe("Киберпанк 4K (копия)");

    const exported = JSON.stringify(activeSceneOf(cfg));
    cfg = importSceneJson(cfg, exported);
    expect(cfg.scenes.length).toBe(6);

    cfg = deleteActiveScene(cfg);
    expect(cfg.scenes.length).toBe(5);
  });

  it("resolves hwmon sensors by exact id, normalized /lpc/... id, and autoRole", () => {
    expect(normalizeLpcSensorId("/lpc/nct6687d/0/fan/0")).toBe("/lpc/nct6687d/fan/0");
    expect(normalizeLpcSensorId("/lpc/nct6687d/fan/0")).toBe("/lpc/nct6687d/fan/0");

    // Normalized /lpc/... lookup against sampleHwMon (which holds /lpc/nct6687d/fan/0 = 810 RPM)
    const byLegacyLpc = resolveHudSensor({ sensorId: "/lpc/nct6687d/0/fan/0" }, sampleHwMon);
    expect(byLegacyLpc?.name).toBe("CPU Fan");
    expect(formatHudSensorValue(byLegacyLpc, true)).toBe("810 RPM");

    const byAutoCpuTemp = resolveHudSensor({ autoRole: "cpu_temp" }, sampleHwMon);
    expect(byAutoCpuTemp?.sensorType).toBe("Temperature");

    const byAutoGpuTemp = resolveHudSensor({ autoRole: "gpu_temp" }, sampleHwMon);
    expect(byAutoGpuTemp?.sensorType).toBe("Temperature");

    const byAutoCpuFan = resolveHudSensor({ autoRole: "cpu_fan" }, sampleHwMon);
    expect(byAutoCpuFan?.id).toBe("/lpc/nct6687d/fan/0");
  });
});
