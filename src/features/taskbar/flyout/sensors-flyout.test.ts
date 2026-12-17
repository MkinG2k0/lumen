import { describe, expect, it } from "vitest";

import { sampleStats } from "@shared/api/mocks";
import { selectTopAppsForMetric } from "./sensors-flyout";

describe("selectTopAppsForMetric", () => {
  it("returns top by RAM when ram metric is selected", () => {
    const section = selectTopAppsForMetric("ram", sampleStats);
    expect(section).not.toBeNull();
    expect(section?.title).toBe("Топ по ОЗУ");
    expect(section?.items.length).toBeGreaterThan(0);
    expect(section?.items[0].name).toBe("Chrome");
    expect(section?.items[0].closable).toBe(true);
    expect(section?.items[0].sharePct).toBeCloseTo((4_200_000_000 / 32_000_000_000) * 100, 3);
  });

  it("returns top by CPU filtering < 1%", () => {
    const stats = {
      ...sampleStats,
      cpuTop: [
        { name: "Cursor", cpu: 24.4, memory: 0, gpu: 0, gpuMem: 0 },
        { name: "Tiny", cpu: 0.4, memory: 0, gpu: 0, gpuMem: 0 },
      ],
    };
    const section = selectTopAppsForMetric("cpu", stats);
    expect(section?.title).toBe("Топ по CPU");
    expect(section?.items).toEqual([
      { name: "Cursor", value: "24%", sharePct: 24.4, closable: true },
    ]);
  });

  it("returns top by GPU with GPU% and VRAM formatting", () => {
    const section = selectTopAppsForMetric("gpu", sampleStats);
    expect(section?.title).toBe("Топ по GPU");
    expect(section?.items[0].name).toBe("Chrome");
    expect(section?.items[0].value).toContain("14%");
    const desktopRow = section?.items.find((item) => item.name === "Рабочий стол");
    expect(desktopRow?.closable).toBe(false);
  });

  it("returns top by Disk with formatted transfer rate", () => {
    const section = selectTopAppsForMetric("disk", sampleStats);
    expect(section?.title).toBe("Топ по диску");
    expect(section?.items[0].name).toBe("Cursor");
    expect(section?.items[0].sharePct).toBe(100);
    expect(section?.items[0].value).toContain("/с");
  });

  it("returns null for network metric", () => {
    expect(selectTopAppsForMetric("net", sampleStats)).toBeNull();
  });

  it("marks Lumen and Рабочий стол as non-closable", () => {
    const stats = {
      ...sampleStats,
      ramTop: [
        { name: "Lumen", cpu: 0, memory: 300_000_000, gpu: 0, gpuMem: 0 },
        { name: "Рабочий стол", cpu: 0, memory: 200_000_000, gpu: 0, gpuMem: 0 },
        { name: "Chrome", cpu: 0, memory: 400_000_000, gpu: 0, gpuMem: 0 },
      ],
    };
    const section = selectTopAppsForMetric("ram", stats);
    expect(section?.items.map((i) => [i.name, i.closable])).toEqual([
      ["Lumen", false],
      ["Рабочий стол", false],
      ["Chrome", true],
    ]);
  });

  it("switches between CPU and RAM in combined mode", () => {
    expect(selectTopAppsForMetric(null, sampleStats, "cpu")?.title).toBe("Топ по CPU");
    expect(selectTopAppsForMetric(null, sampleStats, "ram")?.title).toBe("Топ по ОЗУ");
  });
});
