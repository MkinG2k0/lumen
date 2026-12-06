import { describe, expect, it } from "vitest";

import { formatUpdateBytes, formatUpdaterError, updatePercent } from "./updater";

describe("updater helpers", () => {
  it("computes clamped percentage only when total is positive", () => {
    expect(updatePercent(null)).toBeNull();
    expect(updatePercent({ downloaded: 100, total: null })).toBeNull();
    expect(updatePercent({ downloaded: 100, total: 0 })).toBeNull();
    expect(updatePercent({ downloaded: 50, total: 200 })).toBe(25);
    expect(updatePercent({ downloaded: 250, total: 200 })).toBe(100);
    expect(updatePercent({ downloaded: -10, total: 200 })).toBe(0);
  });

  it("formats downloaded byte counters in KB and MB", () => {
    expect(formatUpdateBytes(512)).toBe("1 КБ");
    expect(formatUpdateBytes(430_080)).toBe("420 КБ");
    expect(formatUpdateBytes(1_572_864)).toBe("1.5 МБ");
  });

  it("normalizes unknown and long updater errors", () => {
    expect(formatUpdaterError(new Error("network timeout"))).toBe("network timeout");
    expect(formatUpdaterError("404 Not Found")).toBe("404 Not Found");
    expect(formatUpdaterError(null)).toBe("Не удалось проверить обновления");
    expect(formatUpdaterError("   ")).toBe("Не удалось проверить обновления");
    const long = "x".repeat(200);
    expect(formatUpdaterError(long)).toBe(`${"x".repeat(177)}…`);
  });
});
