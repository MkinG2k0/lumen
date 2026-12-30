import { describe, expect, it } from "vitest";

import { placeSelectMenu } from "./select-place";

describe("placeSelectMenu", () => {
  it("opens below the trigger when there is room", () => {
    const box = placeSelectMenu(
      { left: 40, top: 80, width: 240, height: 40 },
      { width: 600, height: 900 },
      88,
    );
    expect(box.left).toBe(40);
    expect(box.top).toBe(124);
    expect(box.width).toBe(240);
    expect(box.maxHeight).toBeGreaterThan(88);
  });

  it("opens above the trigger when the bottom edge is tight", () => {
    const box = placeSelectMenu(
      { left: 40, top: 820, width: 240, height: 40 },
      { width: 600, height: 900 },
      88,
    );
    expect(box.top).toBe(820 - 4 - 88);
    expect(box.maxHeight).toBeGreaterThanOrEqual(80);
  });

  it("keeps the menu inside the viewport horizontally", () => {
    const box = placeSelectMenu(
      { left: 520, top: 80, width: 240, height: 40 },
      { width: 600, height: 900 },
      88,
    );
    expect(box.left).toBe(600 - 240 - 8);
  });
});
