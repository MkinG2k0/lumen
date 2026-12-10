import type {
  RgbEffectKind,
  RgbEffectParams,
  RgbLedNode,
  RgbPlacement,
  RgbTopology,
} from "@shared/model/types";

export const CANVAS_W = 320;
export const CANVAS_H = 200;
export const FRAME_W = 80;
export const FRAME_H = 50;

export type EffectMeta = {
  id: RgbEffectKind;
  label: string;
  subtitle: string;
  reactive?: "screen" | "temp";
  previewGradient: string;
};

export const EFFECT_CATALOG: EffectMeta[] = [
  {
    id: "rainbow_wave",
    label: "Спиральная радуга",
    subtitle: "Классическая 2D-волна SignalRGB",
    previewGradient: "linear-gradient(135deg, #00e5ff, #a855f7, #f43f5e, #f59e0b)",
  },
  {
    id: "aurora_plasma",
    label: "Кибер-плазма",
    subtitle: "Интерференция 3 цветов",
    previewGradient: "linear-gradient(135deg, #06b6d4, #8b5cf6, #ec4899)",
  },
  {
    id: "screen_ambilight",
    label: "Ambilight",
    subtitle: "Повторяет цвета монитора",
    reactive: "screen",
    previewGradient: "linear-gradient(135deg, #3b82f6, #10b981, #f59e0b)",
  },
  {
    id: "thermal_pulse",
    label: "Термо-пульс",
    subtitle: "Цвет и ритм от CPU / GPU",
    reactive: "temp",
    previewGradient: "linear-gradient(135deg, #00beff, #f59e0b, #ef4444)",
  },
  {
    id: "meteor_rain",
    label: "Метеоры",
    subtitle: "Световые кометы по холсту",
    previewGradient: "linear-gradient(180deg, #0f172a, #00e5ff 65%, #a855f7)",
  },
  {
    id: "gradient_static",
    label: "Градиент",
    subtitle: "Спокойный рабочий свет",
    previewGradient: "linear-gradient(135deg, #0ea5e9, #a855f7)",
  },
  {
    id: "solid_color",
    label: "Один цвет",
    subtitle: "Ровный статический цвет",
    previewGradient: "linear-gradient(135deg, #00e5ff, #0284c7)",
  },
];

export const SOLID_COLOR_PRESETS: { label: string; color: [number, number, number] }[] = [
  { label: "Голубой", color: [0, 229, 255] },
  { label: "Белый", color: [255, 255, 255] },
  { label: "Тёплый", color: [255, 195, 130] },
  { label: "Фиолетовый", color: [168, 85, 247] },
  { label: "Алый", color: [244, 63, 94] },
  { label: "Изумруд", color: [16, 185, 129] },
];

export const PALETTE_PRESETS: {
  id: string;
  label: string;
  colors: [[number, number, number], [number, number, number], [number, number, number]];
}[] = [
  {
    id: "cyberpunk",
    label: "Киберпанк",
    colors: [
      [0, 229, 255],
      [168, 85, 247],
      [244, 63, 94],
    ],
  },
  {
    id: "aurora",
    label: "Аврора",
    colors: [
      [16, 185, 129],
      [6, 182, 212],
      [139, 92, 246],
    ],
  },
  {
    id: "sunset",
    label: "Закат",
    colors: [
      [251, 146, 60],
      [244, 63, 94],
      [124, 58, 237],
    ],
  },
  {
    id: "ice",
    label: "Лёд",
    colors: [
      [186, 230, 253],
      [56, 189, 248],
      [37, 99, 235],
    ],
  },
  {
    id: "lava",
    label: "Лава",
    colors: [
      [251, 191, 36],
      [239, 68, 68],
      [127, 29, 29],
    ],
  },
];

export function rgbToHex([r, g, b]: [number, number, number]): string {
  const hex = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0");
  return `#${hex(r)}${hex(g)}${hex(b)}`;
}

export function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "").trim();
  if (clean.length !== 6) return [0, 229, 255];
  const n = Number.parseInt(clean, 16);
  if (!Number.isFinite(n)) return [0, 229, 255];
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

export function decodeRgbBytes(b64: string): Uint8Array {
  if (!b64) return new Uint8Array(0);
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

export function generateTopologyNodes(
  count: number,
  topology: RgbTopology,
  cols?: number | null,
  rows?: number | null,
): RgbLedNode[] {
  if (count <= 0) return [];
  if (topology === "ring") {
    return Array.from({ length: count }, (_, i) => {
      const a = -Math.PI / 2 + (i / count) * Math.PI * 2;
      return {
        index: i,
        name: `Ring LED ${i + 1}`,
        lx: 0.5 + 0.42 * Math.cos(a),
        ly: 0.5 + 0.42 * Math.sin(a),
      };
    });
  }
  if (topology === "matrix") {
    const c = cols && cols > 0 ? cols : Math.max(1, Math.ceil(Math.sqrt(count)));
    const r = rows && rows > 0 ? rows : Math.max(1, Math.ceil(count / c));
    return Array.from({ length: count }, (_, i) => {
      const row = Math.floor(i / c);
      const col = i % c;
      return {
        index: i,
        name: `Zone ${row + 1}:${col + 1}`,
        lx: c <= 1 ? 0.5 : col / (c - 1),
        ly: r <= 1 ? 0.5 : Math.min(row, r - 1) / (r - 1),
      };
    });
  }
  return Array.from({ length: count }, (_, i) => ({
    index: i,
    name: `LED ${i + 1}`,
    lx: count <= 1 ? 0.5 : i / (count - 1),
    ly: 0.5,
  }));
}

export function ledCanvasPoint(
  node: RgbLedNode,
  placement: RgbPlacement,
): { x: number; y: number } {
  let nx = (Number.isFinite(node.lx) ? node.lx : 0.5) - 0.5;
  let ny = (Number.isFinite(node.ly) ? node.ly : 0.5) - 0.5;
  if (placement.flipX) nx = -nx;
  if (placement.flipY) ny = -ny;
  const scale = Number.isFinite(placement.scale)
    ? Math.max(0.25, Math.min(3, placement.scale))
    : 1;
  const sx = nx * Math.max(1, placement.width) * scale;
  const sy = ny * Math.max(1, placement.height) * scale;
  const rad = ((Number.isFinite(placement.rotationDeg) ? placement.rotationDeg : 0) * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const rx = sx * cos - sy * sin;
  const ry = sx * sin + sy * cos;
  return {
    x: Math.max(0, Math.min(CANVAS_W, placement.x + rx)),
    y: Math.max(0, Math.min(CANVAS_H, placement.y + ry)),
  };
}

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

function lerpRgb(
  a: [number, number, number],
  b: [number, number, number],
  t: number,
): [number, number, number] {
  const k = Math.max(0, Math.min(1, t));
  return [
    Math.round(lerp(a[0], b[0], k)),
    Math.round(lerp(a[1], b[1], k)),
    Math.round(lerp(a[2], b[2], k)),
  ];
}

function palette3(
  a: [number, number, number],
  b: [number, number, number],
  c: [number, number, number],
  t: number,
): [number, number, number] {
  const k = Math.max(0, Math.min(1, t));
  return k < 0.5 ? lerpRgb(a, b, k * 2) : lerpRgb(b, c, (k - 0.5) * 2);
}

function hsvToRgb(h: number, s: number, v: number): [number, number, number] {
  const hh = (((h % 1) + 1) % 1) * 6;
  const i = Math.floor(hh);
  const f = hh - i;
  const p = v * (1 - s);
  const q = v * (1 - f * s);
  const t = v * (1 - (1 - f) * s);
  const mod = ((i % 6) + 6) % 6;
  const [r, g, b] =
    mod === 0
      ? [v, t, p]
      : mod === 1
        ? [q, v, p]
        : mod === 2
          ? [p, v, t]
          : mod === 3
            ? [p, q, v]
            : mod === 4
              ? [t, p, v]
              : [v, p, q];
  return [Math.round(r * 255), Math.round(g * 255), Math.round(b * 255)];
}

export function renderPreviewFrameJs(
  timeSecs: number,
  params: RgbEffectParams,
  tempC: number | null,
  outRgba: Uint8ClampedArray,
): void {
  const angle = (params.angleDeg * Math.PI) / 180;
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  const speed = Math.max(0.1, Math.min(5, params.speed));
  const scale = Math.max(0.2, Math.min(4, params.scale));

  if (params.kind === "meteor_rain") {
    const bgR = Math.round(params.accentColor[0] * 0.08);
    const bgG = Math.round(params.accentColor[1] * 0.08);
    const bgB = Math.round(params.accentColor[2] * 0.08);
    for (let i = 0; i < FRAME_W * FRAME_H; i += 1) {
      const o = i * 4;
      outRgba[o] = bgR;
      outRgba[o + 1] = bgG;
      outRgba[o + 2] = bgB;
      outRgba[o + 3] = 255;
    }
    const tailLen = Math.max(0.12, Math.min(0.75, 0.35 / scale));
    const lanes = 14;
    for (let lane = 0; lane < lanes; lane += 1) {
      const seed = lane * 1.73205 + 0.37;
      const laneX = Math.max(0.02, Math.min(0.98, (lane + 0.5) / lanes + Math.sin(seed) * 0.02));
      const laneSpeed = (0.42 + ((lane * 7) % 5) * 0.14) * speed;
      const headY = (((timeSecs * laneSpeed + (seed % 1)) % 1.45) + 1.45) % 1.45 - 0.15;
      const col = lane % 2 === 0 ? params.primaryColor : params.secondaryColor;
      const cx = Math.round(laneX * (FRAME_W - 1));
      for (let y = 0; y < FRAME_H; y += 1) {
        const ny = y / (FRAME_H - 1);
        const dy = headY - ny;
        if (dy < 0 || dy > tailLen) continue;
        const intensity = Math.pow(1 - dy / tailLen, 2.1);
        for (let dx = -2; dx <= 2; dx += 1) {
          const x = cx + dx;
          if (x < 0 || x >= FRAME_W) continue;
          const gain = Math.max(0, Math.min(1, intensity * (1 - Math.abs(dx) / 2.6)));
          const o = (y * FRAME_W + x) * 4;
          outRgba[o] = Math.min(255, outRgba[o] + Math.round(col[0] * gain));
          outRgba[o + 1] = Math.min(255, outRgba[o + 1] + Math.round(col[1] * gain));
          outRgba[o + 2] = Math.min(255, outRgba[o + 2] + Math.round(col[2] * gain));
        }
      }
    }
    return;
  }

  for (let y = 0; y < FRAME_H; y += 1) {
    const ny = y / (FRAME_H - 1);
    const dy = ny - 0.5;
    for (let x = 0; x < FRAME_W; x += 1) {
      const nx = x / (FRAME_W - 1);
      const dx = nx - 0.5;
      let rgb: [number, number, number];
      if (params.kind === "rainbow_wave") {
        const proj = (dx * cos + dy * sin) * scale;
        const swirl = Math.hypot(dx, dy) * 0.65 * scale;
        rgb = hsvToRgb(proj + swirl - timeSecs * speed * 0.25, 0.95, 1);
      } else if (params.kind === "aurora_plasma") {
        const t = timeSecs * speed * 1.4;
        const v1 = Math.sin(nx * scale * 4.2 + t);
        const v2 = Math.sin(ny * scale * 3.4 - t * 0.72);
        const v3 = Math.sin((nx + ny) * scale * 3.8 + t * 0.55);
        const v4 = Math.sin(Math.hypot(dx, dy) * scale * 7.5 - t * 0.9);
        const norm = ((v1 + v2 + v3 + v4) * 0.25 + 1) * 0.5;
        rgb = palette3(params.primaryColor, params.secondaryColor, params.accentColor, norm);
      } else if (params.kind === "thermal_pulse") {
        const temp = Math.max(20, Math.min(105, tempC ?? 46));
        const heat = Math.max(0, Math.min(1, (temp - 35) / 50));
        const base = palette3([0, 190, 255], [255, 175, 25], [255, 32, 32], heat);
        const sec = palette3([20, 95, 255], [255, 110, 20], [180, 10, 40], heat);
        const wave = (Math.sin(Math.hypot(dx, dy) * 8 * scale - timeSecs * speed * 2.5) + 1) * 0.5;
        const mixed = lerpRgb(sec, base, wave);
        const boost = 0.72 + 0.28 * wave;
        rgb = [
          Math.min(255, Math.round(mixed[0] * boost)),
          Math.min(255, Math.round(mixed[1] * boost)),
          Math.min(255, Math.round(mixed[2] * boost)),
        ];
      } else if (params.kind === "screen_ambilight") {
        // В браузерном превью имитируем плавное свечение экрана
        const t = timeSecs * 0.55;
        const gx = (Math.sin(nx * 2.8 + t) + 1) * 0.5;
        const gy = (Math.cos(ny * 2.4 - t * 0.8) + 1) * 0.5;
        rgb = palette3([30, 130, 255], [16, 200, 165], [255, 135, 45], (gx + gy) * 0.5);
      } else if (params.kind === "solid_color") {
        rgb = params.primaryColor;
      } else {
        const t = Math.max(0, Math.min(1, dx * cos + dy * sin + 0.5));
        rgb = lerpRgb(params.primaryColor, params.secondaryColor, t);
      }
      const o = (y * FRAME_W + x) * 4;
      outRgba[o] = rgb[0];
      outRgba[o + 1] = rgb[1];
      outRgba[o + 2] = rgb[2];
      outRgba[o + 3] = 255;
    }
  }
}

export function sampleFrameAt(
  rgba: Uint8ClampedArray,
  cx: number,
  cy: number,
  brightnessScale: number,
): [number, number, number] {
  const x = Math.max(0, Math.min(FRAME_W - 1, Math.round((cx / CANVAS_W) * (FRAME_W - 1))));
  const y = Math.max(0, Math.min(FRAME_H - 1, Math.round((cy / CANVAS_H) * (FRAME_H - 1))));
  const o = (y * FRAME_W + x) * 4;
  const k = Math.max(0, Math.min(1, brightnessScale));
  return [
    Math.round((rgba[o] ?? 0) * k),
    Math.round((rgba[o + 1] ?? 0) * k),
    Math.round((rgba[o + 2] ?? 0) * k),
  ];
}
