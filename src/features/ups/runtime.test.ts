import { describe, expect, it } from "vitest";

import type { UpsStatus } from "@shared/model/types";
import { estimateWinNutSeconds, formatRuntime } from "./runtime";

function status(patch: Partial<UpsStatus>): UpsStatus {
  return {
    charge: 100,
    online: true,
    onBattery: false,
    lowBattery: false,
    overload: false,
    voltage: 26.8,
    inputVoltage: 225,
    outputVoltage: 225,
    frequency: 50,
    load: 22,
    watts: 264,
    mfr: "ExeGate",
    model: "SpecialPro Smart LLB-2000",
    serial: "",
    firmware: "V3.65",
    ...patch,
  };
}

describe("ups runtime", () => {
  it("matches the WinNUT gauge at 225 V, 26.8 V and 22 %", () => {
    expect(estimateWinNutSeconds(status({}))).toBe(4093);
    expect(formatRuntime(4093)).toBe("1:08:13");
  });

  it("matches the earlier 219 V and 27 V reading", () => {
    const seconds = estimateWinNutSeconds(
      status({ outputVoltage: 219, voltage: 27, inputVoltage: 220 }),
    );
    expect(seconds).toBe(4236);
    expect(formatRuntime(4236)).toBe("1:10:36");
  });
});
