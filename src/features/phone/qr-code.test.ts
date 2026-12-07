import { describe, expect, it } from "vitest";

import {
  FORMAT_INFO_M,
  encodeDataCodewordsV4M,
  encodeQrVersion4M,
  qrToSvgPath,
  rsComputeEc,
} from "./qr-code";

function gfMul(a: number, b: number): number {
  let x = a;
  let y = b;
  let out = 0;
  for (let i = 0; i < 8; i++) {
    if ((y & 1) !== 0) out ^= x;
    const hi = (x & 0x80) !== 0;
    x = (x << 1) & 0xff;
    if (hi) x ^= 0x1d;
    y >>= 1;
  }
  return out;
}

function gfPow2(exp: number): number {
  let v = 1;
  for (let i = 0; i < exp; i++) {
    v = gfMul(v, 2);
  }
  return v;
}

function rsSyndrome(codeword: Uint8Array, rootExp: number): number {
  const x = gfPow2(rootExp);
  let acc = 0;
  for (let i = 0; i < codeword.length; i++) {
    acc = gfMul(acc, x) ^ codeword[i];
  }
  return acc;
}

describe("QR Version 4-M encoder", () => {
  it("produces valid zero-syndrome Reed-Solomon blocks for ADB Wi-Fi QR payload", () => {
    const payload = "WIFI:T:ADB;S:lumen-a1b2c3d4e5;P:AbCdEf123456;;";
    const data = encodeDataCodewordsV4M(payload);
    expect(data.length).toBe(64);

    for (const offset of [0, 32]) {
      const block = data.subarray(offset, offset + 32);
      const ec = rsComputeEc(block, 18);
      expect(ec.length).toBe(18);
      const full = new Uint8Array(50);
      full.set(block, 0);
      full.set(ec, 32);
      for (let root = 0; root < 18; root++) {
        expect(rsSyndrome(full, root)).toBe(0);
      }
    }
  });

  it("writes finder, alignment, timing, dark module, and both ISO format copies accurately", () => {
    const payload = "WIFI:T:ADB;S:lumen-a1b2c3d4e5;P:AbCdEf123456;;";
    const qr = encodeQrVersion4M(payload);
    expect(qr.size).toBe(33);
    expect(qr.modules.length).toBe(33);
    expect(qr.mask).toBeGreaterThanOrEqual(0);
    expect(qr.mask).toBeLessThan(8);

    // Dark module at (25, 8)
    expect(qr.modules[25][8]).toBe(true);

    // Top-left finder center and separator
    expect(qr.modules[0][0]).toBe(true);
    expect(qr.modules[3][3]).toBe(true);
    expect(qr.modules[1][1]).toBe(false);
    expect(qr.modules[7][0]).toBe(false);

    // Alignment pattern centered at (26, 26)
    expect(qr.modules[26][26]).toBe(true);
    expect(qr.modules[25][26]).toBe(false);
    expect(qr.modules[24][24]).toBe(true);

    // Timing patterns
    for (let i = 8; i <= 24; i++) {
      expect(qr.modules[6][i]).toBe(i % 2 === 0);
      expect(qr.modules[i][6]).toBe(i % 2 === 0);
    }

    // Read back both 15-bit format info copies and compare to ISO 18004 Table C.1
    const expectedFmt = FORMAT_INFO_M[qr.mask];
    const copy1Coords: ReadonlyArray<readonly [number, number]> = [
      [8, 0],
      [8, 1],
      [8, 2],
      [8, 3],
      [8, 4],
      [8, 5],
      [8, 7],
      [8, 8],
      [7, 8],
      [5, 8],
      [4, 8],
      [3, 8],
      [2, 8],
      [1, 8],
      [0, 8],
    ];
    let read1 = 0;
    for (const [r, c] of copy1Coords) {
      read1 = (read1 << 1) | (qr.modules[r][c] ? 1 : 0);
    }
    expect(read1).toBe(expectedFmt);

    let read2 = 0;
    for (let i = 0; i < 7; i++) {
      read2 = (read2 << 1) | (qr.modules[32 - i][8] ? 1 : 0);
    }
    for (let i = 0; i < 8; i++) {
      read2 = (read2 << 1) | (qr.modules[8][25 + i] ? 1 : 0);
    }
    expect(read2).toBe(expectedFmt);

    const path = qrToSvgPath(qr.modules);
    expect(path.startsWith("M4,4h1v1h-1z")).toBe(true);
  });

  it("rejects payloads exceeding Version 4-M byte capacity", () => {
    expect(() => encodeQrVersion4M("x".repeat(63))).toThrow(/too long/i);
  });
});
