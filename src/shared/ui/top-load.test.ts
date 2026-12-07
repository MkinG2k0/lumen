import { describe, expect, it } from "vitest";

import type { LoadHit } from "@shared/model/types";
import { cpuItems, gpuItems, memItems } from "./top-load";

function hit(overrides: Partial<LoadHit> & { name: string }): LoadHit {
  return {
    cpu: 0,
    memory: 0,
    gpu: 0,
    gpuMem: 0,
    ...overrides,
  };
}

describe("top-load formatters", () => {
  it("keeps more than 4 cpu items while filtering sub-1% rows", () => {
    const rows = [
      hit({ name: "App1", cpu: 14.4 }),
      hit({ name: "App2", cpu: 10.6 }),
      hit({ name: "App3", cpu: 7 }),
      hit({ name: "App4", cpu: 5 }),
      hit({ name: "App5", cpu: 3 }),
      hit({ name: "App6", cpu: 1.2 }),
      hit({ name: "IdleApp", cpu: 0.4 }),
    ];

    expect(cpuItems(rows)).toEqual([
      { name: "App1", value: "14%" },
      { name: "App2", value: "11%" },
      { name: "App3", value: "7%" },
      { name: "App4", value: "5%" },
      { name: "App5", value: "3%" },
      { name: "App6", value: "1%" },
    ]);
  });

  it("keeps more than 4 memory items", () => {
    const rows = Array.from({ length: 6 }, (_, index) =>
      hit({ name: `Mem${index + 1}`, memory: (index + 1) * 1024 * 1024 }),
    );

    const result = memItems(rows);
    expect(result).toHaveLength(6);
    expect(result[4]).toEqual({ name: "Mem5", value: "5.0 МБ" });
    expect(result[5]).toEqual({ name: "Mem6", value: "6.0 МБ" });
  });

  it("keeps more than 4 gpu items while filtering empty rows", () => {
    const rows = [
      hit({ name: "Gpu1", gpu: 20, gpuMem: 1024 * 1024 * 1024 }),
      hit({ name: "Gpu2", gpu: 12, gpuMem: 0 }),
      hit({ name: "Gpu3", gpu: 0, gpuMem: 512 * 1024 * 1024 }),
      hit({ name: "Gpu4", gpu: 4, gpuMem: 256 * 1024 * 1024 }),
      hit({ name: "Gpu5", gpu: 2, gpuMem: 128 * 1024 * 1024 }),
      hit({ name: "Gpu6", gpu: 1.4, gpuMem: 64 * 1024 * 1024 }),
      hit({ name: "EmptyGpu", gpu: 0.3, gpuMem: 0 }),
    ];

    const result = gpuItems(rows);
    expect(result).toHaveLength(6);
    expect(result[0]?.name).toBe("Gpu1");
    expect(result[4]).toEqual({ name: "Gpu5", value: "2% · 128 МБ" });
    expect(result[5]).toEqual({ name: "Gpu6", value: "1% · 64 МБ" });
  });
});
