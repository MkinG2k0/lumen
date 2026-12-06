import { describe, expect, it } from "vitest";

import type { UpsStatus } from "@shared/model/types";
import {
  estimatePeukertSeconds,
  estimateWinNutSeconds,
  formatRuntime,
  remainingSeconds,
} from "./runtime";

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
    temperature: 20.8,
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

  it("estimates realistic Peukert runtime across loads and charge", () => {
    const base = {
      batteryVoltageNominal: 24,
      capacityAh: 9,
      charge: 100,
    };

    const at300w = estimatePeukertSeconds(status({ ...base, watts: 300 }));
    expect(at300w).not.toBeNull();
    expect(at300w!).toBeGreaterThanOrEqual(900);
    expect(at300w!).toBeLessThanOrEqual(980);

    const at240w = estimatePeukertSeconds(status({ ...base, watts: 240 }));
    expect(at240w).not.toBeNull();
    expect(at240w!).toBeGreaterThanOrEqual(1150);
    expect(at240w!).toBeLessThanOrEqual(1250);

    const at600w = estimatePeukertSeconds(status({ ...base, watts: 600 }));
    expect(at600w).not.toBeNull();
    expect(at600w!).toBeGreaterThanOrEqual(390);
    expect(at600w!).toBeLessThanOrEqual(450);

    const at1200w = estimatePeukertSeconds(status({ ...base, watts: 1200 }));
    expect(at1200w).not.toBeNull();
    expect(at1200w!).toBeGreaterThanOrEqual(160);
    expect(at1200w!).toBeLessThanOrEqual(210);

    const halfCharge = estimatePeukertSeconds(status({ ...base, watts: 300, charge: 50 }));
    expect(halfCharge).not.toBeNull();
    expect(Math.abs(halfCharge! - at300w! / 2)).toBeLessThanOrEqual(1);
  });

  it("prefers reported runtimeSeconds, then Peukert, then WinNUT fallback", () => {
    expect(remainingSeconds(status({ runtimeSeconds: 777, watts: 300 }))).toBe(777);

    const peukert = remainingSeconds(
      status({ batteryVoltageNominal: 24, capacityAh: 9, watts: 300 }),
    );
    expect(peukert).toBeGreaterThanOrEqual(900);
    expect(peukert).toBeLessThanOrEqual(980);

    expect(remainingSeconds(status({ watts: null, realpowerNominal: null }))).toBe(4093);
  });
});
