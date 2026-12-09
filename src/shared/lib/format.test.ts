import { describe, expect, it } from "vitest";

import { clock, formatBytes, formatRate, percent } from "./format";

describe("format", () => {
  it("formats bytes, rates, and percents", () => {
    expect(formatBytes(0)).toBe("0 Б");
    expect(formatBytes(1536)).toBe("1.5 КБ");
    expect(formatRate(0)).toBe("0 КБ/с");
    expect(formatRate(512)).toBe("512 Б/с");
    expect(formatRate(1_572_864)).toBe("1.5 МБ/с");
    expect(percent(0, 0)).toBe(0);
    expect(percent(50, 200)).toBe(25);
    expect(percent(500, 100)).toBe(100);
  });

  it("formats a clock", () => {
    expect(clock(0)).toBe("00:00");
    expect(clock(65)).toBe("01:05");
  });
});
