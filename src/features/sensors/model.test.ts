import { describe, expect, it } from "vitest";

import { sampleHwMon } from "@shared/api/mocks";
import {
  createSeedBlocksFromSimple,
  filterHardwareForView,
  formatCompactNumber,
  formatSensorValue,
  resolveCustomProfileNodes,
  tempToneClass,
} from "./model";

describe("sensors model", () => {
  it("formats values by sensor type", () => {
    expect(formatSensorValue(54.25, "Temperature", "°C")).toBe("54.3 °C");
    expect(formatSensorValue(812.4, "Fan", "RPM")).toBe("812 RPM");
    expect(formatSensorValue(1.2856, "Voltage", "V")).toBe("1.286 V");
    expect(formatSensorValue(null, "Temperature", "°C")).toBe("—");
    expect(formatCompactNumber(62.4, "Temperature")).toBe("62.4°");
  });

  it("assigns thermal tone thresholds", () => {
    expect(tempToneClass(50)).toBe("text-ink");
    expect(tempToneClass(74)).toBe("text-mid");
    expect(tempToneClass(88)).toBe("text-warn");
  });

  it("filters simple view to key sensors and keeps all in all view", () => {
    const simple = filterHardwareForView(sampleHwMon.hardware, "simple", "", "all");
    const simpleIds = simple.flatMap((hw) => hw.sensors.map((s) => s.id));
    expect(simpleIds).toContain("/intelcpu/0/temperature/24");
    expect(simpleIds).not.toContain("/intelcpu/0/temperature/2");
    expect(simpleIds).not.toContain("/lpc/nct6687d/temperature/0");
    expect(simpleIds).toContain("/lpc/nct6687d/temperature/1");
    expect(simpleIds).not.toContain("/lpc/nct6687d/fan/0");

    const all = filterHardwareForView(sampleHwMon.hardware, "all", "", "all");
    const allIds = all.flatMap((hw) => hw.sensors.map((s) => s.id));
    expect(allIds).toContain("/intelcpu/0/temperature/2");
    expect(allIds.length).toBeGreaterThan(simpleIds.length);
  });

  it("supports search and type filtering", () => {
    const fans = filterHardwareForView(sampleHwMon.hardware, "advanced", "", "Fan");
    expect(fans.every((hw) => hw.sensors.every((s) => s.sensorType === "Fan"))).toBe(true);

    const byName = filterHardwareForView(sampleHwMon.hardware, "simple", "Core #1", "all");
    expect(byName.flatMap((hw) => hw.sensors.map((s) => s.id))).toEqual([
      "/intelcpu/0/temperature/2",
    ]);
  });

  it("seeds and resolves custom block profiles with aliases", () => {
    const seeded = createSeedBlocksFromSimple(sampleHwMon.hardware);
    expect(seeded.length).toBeGreaterThan(0);

    const resolved = resolveCustomProfileNodes(
      {
        id: "p1",
        name: "Игры",
        blocks: [
          {
            id: "b1",
            title: "Главное",
            items: [
              { sensorId: "/intelcpu/0/temperature/24", alias: "Проц" },
              { sensorId: "/gpu-nvidia/0/temperature/0" },
            ],
          },
        ],
      },
      sampleHwMon.hardware,
      "",
      "all",
    );
    expect(resolved).toHaveLength(1);
    expect(resolved[0].sensors.map((s) => s.name)).toEqual(["Проц", "GPU Core"]);
  });
});
