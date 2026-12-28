import { describe, expect, it } from "vitest";

import type { HwMonSnapshot, HwSensor } from "@shared/model/types";
import {
  EMPTY_DOCK_LOAD_HISTORY,
  MAX_HISTORY_POINTS,
  appendDockLoadHistory,
  extractDockLoadSummary,
} from "./sensors-summary";

function sensor(partial: Partial<HwSensor> & Pick<HwSensor, "id" | "name" | "sensorType" | "hardwareType" | "value">): HwSensor {
  return {
    hardwareId: "/hw",
    hardwareName: "HW",
    unit: "",
    index: 0,
    defaultHidden: false,
    min: partial.value,
    max: partial.value,
    avg: partial.value,
    sampleCount: 1,
    hasControl: false,
    controlId: null,
    controlMin: null,
    controlMax: null,
    controlMode: null,
    softwareValue: null,
    ...partial,
  };
}

describe("extractDockLoadSummary", () => {
  it("extracts CPU, RAM, Disk, Network, and GPU metrics from hwmon snapshot", () => {
    const snap: HwMonSnapshot = {
      ts: 1,
      connected: true,
      elevated: true,
      helperFound: true,
      motherboardDetected: true,
      error: null,
      hardware: [
        {
          id: "/cpu/0",
          parentId: null,
          name: "CPU",
          hardwareType: "Cpu",
          sensors: [
            sensor({ id: "/cpu/load", name: "CPU Total", sensorType: "Load", hardwareType: "Cpu", value: 46.2, min: 10, avg: 32, max: 81 }),
            sensor({ id: "/cpu/core1", name: "CPU Core #1", sensorType: "Load", hardwareType: "Cpu", value: 62 }),
            sensor({ id: "/cpu/core2", name: "CPU Core #2", sensorType: "Load", hardwareType: "Cpu", value: 30 }),
            sensor({ id: "/cpu/temp", name: "CPU Package", sensorType: "Temperature", hardwareType: "Cpu", value: 58.4, max: 71 }),
            sensor({ id: "/cpu/pwr", name: "CPU Package", sensorType: "Power", hardwareType: "Cpu", value: 104.3 }),
            sensor({ id: "/cpu/volt", name: "CPU Core", sensorType: "Voltage", hardwareType: "Cpu", value: 1.245 }),
            sensor({ id: "/cpu/clk", name: "CPU Core #1", sensorType: "Clock", hardwareType: "Cpu", value: 4170 }),
          ],
        },
        {
          id: "/ram/0",
          parentId: null,
          name: "Generic Memory",
          hardwareType: "Memory",
          sensors: [
            sensor({ id: "/ram/load", name: "Memory", sensorType: "Load", hardwareType: "Memory", value: 86.6 }),
            sensor({ id: "/ram/used", name: "Memory Used", sensorType: "Data", hardwareType: "Memory", value: 27.5 }),
            sensor({ id: "/ram/avail", name: "Memory Available", sensorType: "Data", hardwareType: "Memory", value: 4.3 }),
          ],
        },
        {
          id: "/nvme/0",
          parentId: null,
          name: "NVMe",
          hardwareType: "Storage",
          sensors: [
            sensor({ id: "/nvme/read", name: "Read Rate", sensorType: "Throughput", hardwareType: "Storage", value: 4 * 1_048_576 }),
            sensor({ id: "/nvme/write", name: "Write Rate", sensorType: "Throughput", hardwareType: "Storage", value: 0.9 * 1_048_576 }),
            sensor({ id: "/nvme/act", name: "Total Activity", sensorType: "Load", hardwareType: "Storage", value: 1.2 }),
          ],
        },
        {
          id: "/nic/0",
          parentId: null,
          name: "Ethernet",
          hardwareType: "Network",
          sensors: [
            sensor({ id: "/nic/down", name: "Download Speed", sensorType: "Throughput", hardwareType: "Network", value: 16 * 1024 }),
            sensor({ id: "/nic/up", name: "Upload Speed", sensorType: "Throughput", hardwareType: "Network", value: 15 * 1024 }),
          ],
        },
        {
          id: "/gpu/0",
          parentId: null,
          name: "RTX 4080",
          hardwareType: "GpuNvidia",
          sensors: [
            sensor({ id: "/gpu/load", name: "GPU Core", sensorType: "Load", hardwareType: "GpuNvidia", value: 45 }),
            sensor({ id: "/gpu/temp", name: "GPU Core", sensorType: "Temperature", hardwareType: "GpuNvidia", value: 36 }),
            sensor({ id: "/gpu/hot", name: "GPU Hot Spot", sensorType: "Temperature", hardwareType: "GpuNvidia", value: 47 }),
            sensor({ id: "/gpu/pwr", name: "GPU Package", sensorType: "Power", hardwareType: "GpuNvidia", value: 69 }),
            sensor({ id: "/gpu/vram-used", name: "GPU Memory Used", sensorType: "SmallData", hardwareType: "GpuNvidia", value: 4096 }),
            sensor({ id: "/gpu/vram-total", name: "GPU Memory Total", sensorType: "SmallData", hardwareType: "GpuNvidia", value: 16384 }),
          ],
        },
      ],
    };

    const metrics = extractDockLoadSummary(snap);
    expect(metrics.map((m) => m.id)).toEqual(["cpu", "ram", "disk", "net", "gpu"]);
    expect(metrics[0]).toMatchObject({ primary: "46", unit: "%", subline: "58° · 104W" });
    expect(metrics[1]).toMatchObject({ primary: "27.5", unit: "GB", subline: "87%" });
    expect(metrics[2]).toMatchObject({ primary: "4.9", unit: "MB/s", subline: "Акт. 1%" });
    expect(metrics[3]).toMatchObject({ primary: "31", unit: "KB/s", subline: "↓16K ↑15K" });
    expect(metrics[4]).toMatchObject({ primary: "45", unit: "%", subline: "36° · 69W" });
    expect(metrics[0].cores).toEqual([62, 30]);
    expect(metrics[0].sessionRange).toEqual({ min: "10%", avg: "32%", max: "81%" });
    expect(metrics[0].stats?.some((s) => s.label === "Напряжение" && s.value === "1.245 V")).toBe(true);
    expect(metrics[1].bars?.[0]?.label).toBe("Физическая ОЗУ");
    expect(metrics[2].stats?.some((s) => s.label === "Чтение")).toBe(true);
    expect(metrics[2].stats?.some((s) => s.label === "Запись")).toBe(true);
    expect(metrics[4].bars?.[0]).toMatchObject({
      label: "Видеопамять (VRAM)",
      value: "4.0 / 16.0 GB",
      percent: 25,
    });
  });

  it("caps history length per metric", () => {
    const snap: HwMonSnapshot = {
      ts: 1,
      connected: true,
      elevated: true,
      helperFound: true,
      motherboardDetected: true,
      error: null,
      hardware: [
        {
          id: "/cpu/0",
          parentId: null,
          name: "CPU",
          hardwareType: "Cpu",
          sensors: [
            sensor({ id: "/cpu/load", name: "CPU Total", sensorType: "Load", hardwareType: "Cpu", value: 50 }),
          ],
        },
      ],
    };
    const metrics = extractDockLoadSummary(snap);
    let history = EMPTY_DOCK_LOAD_HISTORY;
    for (let i = 0; i < MAX_HISTORY_POINTS + 20; i++) {
      history = appendDockLoadHistory(history, metrics);
    }
    expect(history.cpu.length).toBe(MAX_HISTORY_POINTS);
    expect(history.cpu[history.cpu.length - 1]).toBe(50);
  });

  it("marks disk available when only Used Space sensor is reported", () => {
    const snap: HwMonSnapshot = {
      ts: 1,
      connected: true,
      elevated: true,
      helperFound: true,
      motherboardDetected: true,
      error: null,
      hardware: [
        {
          id: "/nvme/0",
          parentId: null,
          name: "Samsung SSD",
          hardwareType: "Storage",
          sensors: [
            sensor({
              id: "/nvme/used",
              name: "Used Space",
              sensorType: "Load",
              hardwareType: "Storage",
              value: 64.4,
            }),
          ],
        },
      ],
    };
    const metrics = extractDockLoadSummary(snap);
    const disk = metrics.find((m) => m.id === "disk");
    expect(disk).toBeDefined();
    expect(disk).toMatchObject({ primary: "64", unit: "%", subline: "Занято", available: true });
  });
});
