import { describe, expect, it } from "vitest";

import { stepClipIndex } from "./nav";

describe("stepClipIndex", () => {
  it("returns -1 for empty lists", () => {
    expect(stepClipIndex(0, 0, "down", 1)).toBe(-1);
    expect(stepClipIndex(-1, 0, "up", 2)).toBe(-1);
  });

  it("navigates 1-column list with up and down and ignores left/right", () => {
    expect(stepClipIndex(-1, 4, "down", 1)).toBe(0);
    expect(stepClipIndex(-1, 4, "up", 1)).toBe(3);
    expect(stepClipIndex(0, 4, "down", 1)).toBe(1);
    expect(stepClipIndex(3, 4, "down", 1)).toBe(3);
    expect(stepClipIndex(0, 4, "up", 1)).toBe(0);
    expect(stepClipIndex(2, 4, "left", 1)).toBe(2);
    expect(stepClipIndex(2, 4, "right", 1)).toBe(2);
  });

  it("navigates multi-column grid in 2D including partial last row", () => {
    // 5 items in 2 columns:
    // [0] [1]
    // [2] [3]
    // [4]
    expect(stepClipIndex(0, 5, "right", 2)).toBe(1);
    expect(stepClipIndex(1, 5, "left", 2)).toBe(0);
    expect(stepClipIndex(0, 5, "down", 2)).toBe(2);
    expect(stepClipIndex(1, 5, "down", 2)).toBe(3);
    expect(stepClipIndex(3, 5, "down", 2)).toBe(4);
    expect(stepClipIndex(4, 5, "down", 2)).toBe(4);
    expect(stepClipIndex(4, 5, "up", 2)).toBe(2);
    expect(stepClipIndex(1, 5, "up", 2)).toBe(1);
    expect(stepClipIndex(4, 5, "left", 2)).toBe(3);
  });
});
