import { describe, expect, it } from "vitest";

import type { DetectTarget } from "@shared/model/types";
import {
  applyHandleResize,
  constrainSquareRect,
  exportBounds,
  findTargetAt,
  hitTestHandle,
  snapArrowEnd,
  targetStackAt,
} from "./geometry";

const SAMPLE_TARGETS: DetectTarget[] = [
  { x: 100, y: 100, width: 800, height: 600, kind: "window", zIndex: 0 },
  { x: 120, y: 150, width: 240, height: 120, kind: "block", zIndex: 0 },
  { x: 130, y: 160, width: 90, height: 32, kind: "block", zIndex: 0 },
  { x: 50, y: 50, width: 1000, height: 700, kind: "window", zIndex: 1 },
  { x: 130, y: 160, width: 120, height: 40, kind: "block", zIndex: 1 },
];

describe("screenshot overlay geometry", () => {
  it("picks smallest block in front-most window and cycles via depthOffset", () => {
    const stack = targetStackAt(SAMPLE_TARGETS, 150, 175, 1920, 1080);
    expect(stack.map((t) => [t.kind, t.width, t.height])).toEqual([
      ["block", 90, 32],
      ["block", 240, 120],
      ["window", 800, 600],
      ["screen", 1920, 1080],
    ]);
    expect(findTargetAt(SAMPLE_TARGETS, 150, 175, 1920, 1080, 0).width).toBe(90);
    expect(findTargetAt(SAMPLE_TARGETS, 150, 175, 1920, 1080, 1).width).toBe(240);
    expect(findTargetAt(SAMPLE_TARGETS, 150, 175, 1920, 1080, 2).width).toBe(800);
    expect(findTargetAt(SAMPLE_TARGETS, 150, 175, 1920, 1080, 99).kind).toBe("screen");
  });

  it("falls back to screen target on bare desktop", () => {
    const target = findTargetAt(SAMPLE_TARGETS, 1800, 900, 1920, 1080, 0);
    expect(target).toEqual({
      x: 0,
      y: 0,
      width: 1920,
      height: 1080,
      kind: "screen",
      zIndex: 9999,
    });
  });

  it("hits handles and resizes/moves selection within bounds", () => {
    const rect = { x: 100, y: 100, width: 300, height: 200 };
    expect(hitTestHandle(rect, 102, 103)).toBe("nw");
    expect(hitTestHandle(rect, 400, 300)).toBe("se");
    expect(hitTestHandle(rect, 250, 200)).toBe("move");
    expect(hitTestHandle(rect, 20, 20)).toBeNull();

    const resized = applyHandleResize(rect, "nw", 40, 50, 1920, 1080);
    expect(resized).toEqual({ x: 140, y: 150, width: 260, height: 150 });

    const moved = applyHandleResize(rect, "move", 2000, -300, 1920, 1080);
    expect(moved).toEqual({ x: 1620, y: 0, width: 300, height: 200 });
  });

  it("constrains square, snaps arrow angle, and computes export bounds", () => {
    expect(constrainSquareRect({ x: 100, y: 100 }, 160, 120)).toEqual({
      x: 100,
      y: 100,
      width: 60,
      height: 60,
    });
    const snapped = snapArrowEnd({ x: 0, y: 0 }, 100, 4);
    expect(snapped).toEqual({ x: 100, y: 0 });
    expect(exportBounds(null, 1920, 1080)).toEqual({ x: 0, y: 0, width: 1920, height: 1080 });
    expect(exportBounds({ x: -10, y: 50, width: 300, height: 200 }, 1920, 1080)).toEqual({
      x: 0,
      y: 50,
      width: 300,
      height: 200,
    });
  });
});
