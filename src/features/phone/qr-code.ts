// ISO/IEC 18004 QR Code Version 4, Error Correction Level M (33x33, capacity 62 UTF-8 bytes).

const SIZE = 33;
const DATA_CODEWORDS_TOTAL = 64; // 2 blocks x 32 data bytes
const BLOCK_DATA_LEN = 32;
const BLOCK_EC_LEN = 18;
const ALIGNMENT_CENTER = 26;

// ISO/IEC 18004 Table C.1 format info for ECC Level M (00) + masks 0..7, pre-masked with 0x5412.
export const FORMAT_INFO_M: readonly number[] = [
  0x5412, 0x5125, 0x5e7c, 0x5b4b, 0x45f9, 0x40ce, 0x4f97, 0x4aa0,
];

export type QrMatrix = {
  size: number;
  modules: boolean[][];
  mask: number;
};

function gfMul(a: number, b: number): number {
  let x = a;
  let y = b;
  let out = 0;
  for (let i = 0; i < 8; i++) {
    if ((y & 1) !== 0) out ^= x;
    const hi = (x & 0x80) !== 0;
    x = (x << 1) & 0xff;
    if (hi) x ^= 0x1d; // x^8 + x^4 + x^3 + x^2 + 1 (0x11d)
    y >>= 1;
  }
  return out;
}

export function rsGeneratorPoly(degree: number): Uint8Array {
  let poly = new Uint8Array([1]);
  let root = 1;
  for (let i = 0; i < degree; i++) {
    const next = new Uint8Array(poly.length + 1);
    for (let j = 0; j < poly.length; j++) {
      next[j] ^= poly[j];
      next[j + 1] ^= gfMul(poly[j], root);
    }
    poly = next;
    root = gfMul(root, 2);
  }
  return poly;
}

export function rsComputeEc(data: Uint8Array, ecLen: number): Uint8Array {
  const gen = rsGeneratorPoly(ecLen);
  const rem = new Uint8Array(ecLen);
  for (let i = 0; i < data.length; i++) {
    const factor = data[i] ^ rem[0];
    rem.copyWithin(0, 1);
    rem[ecLen - 1] = 0;
    if (factor !== 0) {
      for (let j = 0; j < ecLen; j++) {
        rem[j] ^= gfMul(gen[j + 1], factor);
      }
    }
  }
  return rem;
}

export function encodeDataCodewordsV4M(text: string): Uint8Array {
  const payload = new TextEncoder().encode(text);
  if (payload.length > 62) {
    throw new Error(`QR payload too long (${payload.length} > 62 bytes)`);
  }

  const bits: number[] = [];
  const pushBits = (val: number, len: number) => {
    for (let i = len - 1; i >= 0; i--) {
      bits.push((val >> i) & 1);
    }
  };

  // Byte mode indicator (0100) + 8-bit length
  pushBits(0b0100, 4);
  pushBits(payload.length, 8);
  for (const byte of payload) {
    pushBits(byte, 8);
  }

  const maxBits = DATA_CODEWORDS_TOTAL * 8;
  const termLen = Math.min(4, maxBits - bits.length);
  pushBits(0, termLen);
  while (bits.length % 8 !== 0) {
    bits.push(0);
  }

  const codewords = new Uint8Array(DATA_CODEWORDS_TOTAL);
  const byteLen = bits.length / 8;
  for (let i = 0; i < byteLen; i++) {
    let val = 0;
    for (let b = 0; b < 8; b++) {
      val = (val << 1) | bits[i * 8 + b];
    }
    codewords[i] = val;
  }

  let padToggle = true;
  for (let i = byteLen; i < DATA_CODEWORDS_TOTAL; i++) {
    codewords[i] = padToggle ? 0xec : 0x11;
    padToggle = !padToggle;
  }

  return codewords;
}

function buildInterleavedBits(dataCodewords: Uint8Array): number[] {
  const block0 = dataCodewords.subarray(0, BLOCK_DATA_LEN);
  const block1 = dataCodewords.subarray(BLOCK_DATA_LEN, DATA_CODEWORDS_TOTAL);
  const ec0 = rsComputeEc(block0, BLOCK_EC_LEN);
  const ec1 = rsComputeEc(block1, BLOCK_EC_LEN);

  const interleaved: number[] = [];
  for (let i = 0; i < BLOCK_DATA_LEN; i++) {
    interleaved.push(block0[i], block1[i]);
  }
  for (let i = 0; i < BLOCK_EC_LEN; i++) {
    interleaved.push(ec0[i], ec1[i]);
  }

  const bits: number[] = [];
  for (const cw of interleaved) {
    for (let b = 7; b >= 0; b--) {
      bits.push((cw >> b) & 1);
    }
  }
  // Version 4 requires 7 remainder zero bits (800 + 7 = 807).
  for (let i = 0; i < 7; i++) {
    bits.push(0);
  }
  return bits;
}

function createBaseMatrix(): { modules: boolean[][]; isFunc: boolean[][] } {
  const modules = Array.from({ length: SIZE }, () => Array<boolean>(SIZE).fill(false));
  const isFunc = Array.from({ length: SIZE }, () => Array<boolean>(SIZE).fill(false));

  const setFunc = (r: number, c: number, dark: boolean) => {
    if (r < 0 || r >= SIZE || c < 0 || c >= SIZE) return;
    modules[r][c] = dark;
    isFunc[r][c] = true;
  };

  // Finder patterns + 1-module separators
  const drawFinder = (r0: number, c0: number) => {
    for (let dr = -1; dr <= 7; dr++) {
      for (let dc = -1; dc <= 7; dc++) {
        const inOuter = dr >= 0 && dr <= 6 && dc >= 0 && dc <= 6;
        const onOuterBorder = dr === 0 || dr === 6 || dc === 0 || dc === 6;
        const inCenter = dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4;
        setFunc(r0 + dr, c0 + dc, inOuter && (onOuterBorder || inCenter));
      }
    }
  };
  drawFinder(0, 0);
  drawFinder(0, SIZE - 7);
  drawFinder(SIZE - 7, 0);

  // Alignment pattern centered at (26, 26)
  for (let dr = -2; dr <= 2; dr++) {
    for (let dc = -2; dc <= 2; dc++) {
      const dist = Math.max(Math.abs(dr), Math.abs(dc));
      setFunc(ALIGNMENT_CENTER + dr, ALIGNMENT_CENTER + dc, dist !== 1);
    }
  }

  // Timing patterns
  for (let i = 8; i < SIZE - 8; i++) {
    const dark = i % 2 === 0;
    setFunc(6, i, dark);
    setFunc(i, 6, dark);
  }

  // Dark module (4*V + 9, 8) = (25, 8)
  setFunc(SIZE - 8, 8, true);

  // Reserve format info strips (values filled per mask later)
  for (let i = 0; i <= 8; i++) {
    if (i !== 6) {
      isFunc[8][i] = true;
      isFunc[i][8] = true;
    }
  }
  for (let r = SIZE - 7; r < SIZE; r++) {
    isFunc[r][8] = true;
  }
  for (let c = SIZE - 8; c < SIZE; c++) {
    isFunc[8][c] = true;
  }

  return { modules, isFunc };
}

function placeDataBits(modules: boolean[][], isFunc: boolean[][], bits: number[]): number {
  let idx = 0;
  let upward = true;
  for (let col = SIZE - 1; col >= 1; col -= 2) {
    if (col === 6) col = 5;
    for (let step = 0; step < SIZE; step++) {
      const r = upward ? SIZE - 1 - step : step;
      for (let dc = 0; dc < 2; dc++) {
        const c = col - dc;
        if (!isFunc[r][c]) {
          modules[r][c] = idx < bits.length ? bits[idx] === 1 : false;
          idx++;
        }
      }
    }
    upward = !upward;
  }
  return idx;
}

function maskMatches(mask: number, r: number, c: number): boolean {
  switch (mask) {
    case 0:
      return (r + c) % 2 === 0;
    case 1:
      return r % 2 === 0;
    case 2:
      return c % 3 === 0;
    case 3:
      return (r + c) % 3 === 0;
    case 4:
      return (Math.floor(r / 2) + Math.floor(c / 3)) % 2 === 0;
    case 5:
      return ((r * c) % 2) + ((r * c) % 3) === 0;
    case 6:
      return (((r * c) % 2) + ((r * c) % 3)) % 2 === 0;
    default:
      return (((r + c) % 2) + ((r * c) % 3)) % 2 === 0;
  }
}

function writeFormatInfo(modules: boolean[][], mask: number): void {
  const fmt = FORMAT_INFO_M[mask];
  const bit = (pos: number) => ((fmt >> pos) & 1) === 1;

  // Copy 1 (around top-left finder): bits 14..0
  const copy1: ReadonlyArray<readonly [number, number]> = [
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
  for (let i = 0; i < 15; i++) {
    const [r, c] = copy1[i];
    modules[r][c] = bit(14 - i);
  }

  // Copy 2 (bottom-left col 8 bottom->top for 14..8, top-right row 8 left->right for 7..0)
  for (let i = 0; i < 7; i++) {
    modules[SIZE - 1 - i][8] = bit(14 - i);
  }
  for (let i = 0; i < 8; i++) {
    modules[8][SIZE - 8 + i] = bit(7 - i);
  }
}

function penaltyScore(modules: boolean[][]): number {
  let score = 0;

  // N1: 5+ same-color modules in row/col
  const evalRun = (line: boolean[]) => {
    let run = 1;
    for (let i = 1; i < line.length; i++) {
      if (line[i] === line[i - 1]) {
        run++;
      } else {
        if (run >= 5) score += 3 + (run - 5);
        run = 1;
      }
    }
    if (run >= 5) score += 3 + (run - 5);
  };

  for (let r = 0; r < SIZE; r++) {
    evalRun(modules[r]);
  }
  for (let c = 0; c < SIZE; c++) {
    const col: boolean[] = [];
    for (let r = 0; r < SIZE; r++) col.push(modules[r][c]);
    evalRun(col);
  }

  // N2: 2x2 same-color blocks
  for (let r = 0; r < SIZE - 1; r++) {
    for (let c = 0; c < SIZE - 1; c++) {
      const v = modules[r][c];
      if (modules[r][c + 1] === v && modules[r + 1][c] === v && modules[r + 1][c + 1] === v) {
        score += 3;
      }
    }
  }

  // N3: finder-like 1:1:3:1:1 patterns with 4 light modules on either side
  const isPattern = (line: boolean[], start: number) => {
    const a =
      line[start] &&
      !line[start + 1] &&
      line[start + 2] &&
      line[start + 3] &&
      line[start + 4] &&
      !line[start + 5] &&
      line[start + 6] &&
      !line[start + 7] &&
      !line[start + 8] &&
      !line[start + 9] &&
      !line[start + 10];
    const b =
      !line[start] &&
      !line[start + 1] &&
      !line[start + 2] &&
      !line[start + 3] &&
      line[start + 4] &&
      !line[start + 5] &&
      line[start + 6] &&
      line[start + 7] &&
      line[start + 8] &&
      !line[start + 9] &&
      line[start + 10];
    return a || b;
  };
  for (let r = 0; r < SIZE; r++) {
    for (let c = 0; c <= SIZE - 11; c++) {
      if (isPattern(modules[r], c)) score += 40;
    }
  }
  for (let c = 0; c < SIZE; c++) {
    const col: boolean[] = [];
    for (let r = 0; r < SIZE; r++) col.push(modules[r][c]);
    for (let r = 0; r <= SIZE - 11; r++) {
      if (isPattern(col, r)) score += 40;
    }
  }

  // N4: dark/light balance
  let dark = 0;
  for (let r = 0; r < SIZE; r++) {
    for (let c = 0; c < SIZE; c++) {
      if (modules[r][c]) dark++;
    }
  }
  const percent = (dark * 100) / (SIZE * SIZE);
  const k = Math.floor(Math.abs(percent - 50) / 5);
  score += k * 10;

  return score;
}

export function encodeQrVersion4M(text: string): QrMatrix {
  const dataCodewords = encodeDataCodewordsV4M(text);
  const bits = buildInterleavedBits(dataCodewords);
  const { modules: base, isFunc } = createBaseMatrix();
  const placed = placeDataBits(base, isFunc, bits);
  if (placed !== bits.length) {
    throw new Error(`Internal QR layout mismatch: placed ${placed}, expected ${bits.length}`);
  }

  let bestMask = 0;
  let bestScore = Number.POSITIVE_INFINITY;
  let bestModules = base;

  for (let mask = 0; mask < 8; mask++) {
    const candidate = base.map((row, r) =>
      row.map((val, c) => (!isFunc[r][c] && maskMatches(mask, r, c) ? !val : val)),
    );
    writeFormatInfo(candidate, mask);
    const score = penaltyScore(candidate);
    if (score < bestScore) {
      bestScore = score;
      bestMask = mask;
      bestModules = candidate;
    }
  }

  return { size: SIZE, modules: bestModules, mask: bestMask };
}

export function qrToSvgPath(modules: boolean[][], quietZone = 4): string {
  const parts: string[] = [];
  for (let r = 0; r < modules.length; r++) {
    const row = modules[r];
    for (let c = 0; c < row.length; c++) {
      if (row[c]) {
        parts.push(`M${c + quietZone},${r + quietZone}h1v1h-1z`);
      }
    }
  }
  return parts.join("");
}
