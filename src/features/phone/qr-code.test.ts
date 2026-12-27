import { describe, expect, it } from "vitest";
import { buildQrSvgPath, formatPairCode } from "./qr-code";

describe("phone qr-code", () => {
  it("formats 6-digit pairing codes with a space", () => {
    expect(formatPairCode("482917")).toBe("482 917");
    expect(formatPairCode("482-917")).toBe("482 917");
    expect(formatPairCode("123")).toBe("123");
    expect(formatPairCode(null)).toBe("");
  });

  it("builds a valid QR SVG path for a pairing URI", () => {
    const res = buildQrSvgPath(
      "lumen://pair?v=1&h=192.168.1.10&p=18767&c=482917&n=Lumen%20PC",
    );
    expect(res).not.toBeNull();
    expect(res!.size).toBeGreaterThanOrEqual(21);
    expect(res!.path).toContain("M0,0h7v1h-7z");
  });

  it("returns null for empty input", () => {
    expect(buildQrSvgPath("   ")).toBeNull();
  });
});
