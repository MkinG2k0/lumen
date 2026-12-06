import { describe, expect, it } from "vitest";

import { UPS_METRICS, visibleUpsMetrics } from "./metrics";

describe("visibleUpsMetrics", () => {
  it("hides temperature by default", () => {
    const metrics = visibleUpsMetrics(false);
    expect(metrics).toHaveLength(6);
    expect(metrics.some((metric) => metric.id === "temperature")).toBe(false);
  });

  it("includes temperature when enabled", () => {
    const metrics = visibleUpsMetrics(true);
    expect(metrics).toHaveLength(UPS_METRICS.length);
    expect(metrics.some((metric) => metric.id === "temperature")).toBe(true);
  });
});
