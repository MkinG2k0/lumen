import { describe, expect, it } from "vitest";

import {
  decodeBase64Utf8,
  decodeJwtToken,
  encodeBase64Utf8,
  formatJsonText,
  generateHexSecret,
  generateUuidV4,
  looksLikeJwt,
  minifyJsonText,
  parseTimestampInput,
} from "./dev-tools";

describe("dev-tools", () => {
  it("formats and minifies json", () => {
    const formatted = formatJsonText('{"a":1,"b":[2,3]}');
    expect(formatted).toEqual({ ok: true, text: '{\n  "a": 1,\n  "b": [\n    2,\n    3\n  ]\n}' });

    const minified = minifyJsonText('{\n  "a": 1,\n  "b": true\n}');
    expect(minified).toEqual({ ok: true, text: '{"a":1,"b":true}' });

    expect(formatJsonText("{bad").ok).toBe(false);
  });

  it("roundtrips utf-8 base64 and decodes jwt", () => {
    const encoded = encodeBase64Utf8("Привет Lumen");
    expect(decodeBase64Utf8(encoded)).toEqual({ ok: true, text: "Привет Lumen" });

    const header = encodeBase64Utf8('{"alg":"HS256","typ":"JWT"}').replace(/=+$/, "");
    const payload = encodeBase64Utf8('{"sub":"42","iat":1700000000,"exp":1800000000}').replace(/=+$/, "");
    const token = `${header}.${payload}.sig`;
    expect(looksLikeJwt(token)).toBe(true);

    const decoded = decodeJwtToken(token, 1750000000 * 1000);
    expect(decoded.ok).toBe(true);
    if (decoded.ok) {
      expect(decoded.jwt.payload.sub).toBe("42");
      expect(decoded.jwt.expired).toBe(false);
      expect(decoded.jwt.expiresAt).toBe("2027-01-15T08:00:00.000Z");
    }
  });

  it("parses seconds, milliseconds, and iso timestamps", () => {
    const sec = parseTimestampInput("1700000000");
    expect(sec.ok).toBe(true);
    if (sec.ok) {
      expect(sec.value.unixSec).toBe(1700000000);
      expect(sec.value.unixMs).toBe(1700000000000);
      expect(sec.value.isoUtc).toBe("2023-11-14T22:13:20.000Z");
    }

    const iso = parseTimestampInput("2026-01-01T00:00:00Z");
    expect(iso.ok).toBe(true);
    if (iso.ok) {
      expect(iso.value.unixSec).toBe(1767225600);
    }
  });

  it("generates valid uuid v4 and hex secrets", () => {
    const uuid = generateUuidV4();
    expect(uuid).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i);
    expect(generateHexSecret(16)).toMatch(/^[0-9a-f]{32}$/);
  });
});
