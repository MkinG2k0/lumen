import { describe, expect, it } from "vitest";

import { sampleFansLive, sampleHwMon } from "@shared/api/mocks";
import {
  buildTempSourceOptions,
  evaluateCurveLocal,
  formatCurvePoints,
  makeDefaultCurve,
  parseCurvePoints,
} from "./model";

describe("fans model", () => {
  it("parses and formats curve points sorted by temperature", () => {
    const pts = parseCurvePoints(["80,75", "40,20", "60,40"]);
    expect(pts).toEqual([
      [40, 20],
      [60, 40],
      [80, 75],
    ]);
    expect(formatCurvePoints(pts)).toEqual(["40,20", "60,40", "80,75"]);
  });

  it("evaluates linear and stepped curves cleanly", () => {
    const curve = makeDefaultCurve("Test");
    curve.Points = ["40,20", "80,80"];
    expect(evaluateCurveLocal(curve, 60)).toBe(50);

    curve.CommandMode = 1;
    expect(evaluateCurveLocal(curve, 60)).toBe(20);
  });

  it("builds temp source options from custom sensors and hwmon temperatures", () => {
    const opts = buildTempSourceOptions(
      sampleHwMon,
      sampleFansLive.config.Main.CustomSensors,
      sampleFansLive.customSensors,
    );
    expect(opts.some((o) => o.id === "Time/Time Average")).toBe(true);
    expect(opts.some((o) => o.id === "/intelcpu/0/temperature/24")).toBe(true);
  });
});
