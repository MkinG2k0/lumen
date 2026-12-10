import { describe, expect, it } from "vitest";

import {
  CANVAS_H,
  CANVAS_W,
  FRAME_H,
  FRAME_W,
  decodeRgbBytes,
  ledCanvasPoint,
  renderPreviewFrameJs,
  sampleFrameAt,
} from "./model";

describe("rgb client model", () => {
  it("decodes base64 RGB triples accurately", () => {
    const raw = Uint8Array.from([255, 0, 128, 10, 20, 30]);
    const b64 = btoa(String.fromCharCode(...raw));
    expect(Array.from(decodeRgbBytes(b64))).toEqual([255, 0, 128, 10, 20, 30]);
  });

  it("maps rotated and clamped LED coordinates onto canvas", () => {
    const pt = ledCanvasPoint(
      { index: 0, name: "LED 1", lx: 1, ly: 0.5 },
      {
        deviceId: "fan1",
        x: 160,
        y: 100,
        width: 80,
        height: 40,
        scale: 1,
        rotationDeg: 90,
        flipX: false,
        flipY: false,
        enabled: true,
        brightness: 100,
        topologyOverride: null,
      },
    );
    expect(pt.x).toBeCloseTo(160, 2);
    expect(pt.y).toBeCloseTo(140, 2);
    expect(pt.x).toBeLessThanOrEqual(CANVAS_W);
    expect(pt.y).toBeLessThanOrEqual(CANVAS_H);
  });

  it("renders non-empty RGBA preview buffer in browser mode for every effect", () => {
    const rgba = new Uint8ClampedArray(FRAME_W * FRAME_H * 4);
    for (const kind of [
      "rainbow_wave",
      "aurora_plasma",
      "screen_ambilight",
      "thermal_pulse",
      "meteor_rain",
      "gradient_static",
      "solid_color",
    ] as const) {
      renderPreviewFrameJs(
        1.5,
        {
          kind,
          speed: 1,
          scale: 1,
          angleDeg: 45,
          primaryColor: [0, 229, 255],
          secondaryColor: [168, 85, 247],
          accentColor: [244, 63, 94],
          tempSource: "max",
          saturationBoost: 1.3,
          smoothing: 0.65,
        },
        54,
        rgba,
      );
      const [r, g, b] = sampleFrameAt(rgba, 120, 80, 1);
      expect(r + g + b).toBeGreaterThan(0);
      expect(rgba[3]).toBe(255);
    }
  });
});
