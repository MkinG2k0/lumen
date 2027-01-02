import { describe, expect, it } from "vitest";

import {
  canPlaceWidget,
  findFreeSlot,
  moveWidgetOnGrid,
  rectsOverlap,
  reflowWidgetsForGrid,
  resizeWidgetOnGrid,
} from "./grid";
import { createWidget } from "./model";

describe("phone-panel grid", () => {
  it("detects overlapping and adjacent rects accurately", () => {
    expect(rectsOverlap({ col: 0, row: 0, w: 4, h: 2 }, { col: 3, row: 1, w: 2, h: 2 })).toBe(true);
    expect(rectsOverlap({ col: 0, row: 0, w: 4, h: 2 }, { col: 4, row: 0, w: 2, h: 2 })).toBe(false);
    expect(rectsOverlap({ col: 0, row: 0, w: 4, h: 2 }, { col: 0, row: 2, w: 4, h: 2 })).toBe(false);
  });

  it("finds the first free slot and shrinks when grid is crowded", () => {
    const a = { ...createWidget("fps", 0, 0, 6, 4), id: "a" };
    const b = { ...createWidget("cpu", 6, 0, 6, 4), id: "b" };
    const slot = findFreeSlot([a, b], 4, 2, 12, 6);
    expect(slot).toEqual({ col: 0, row: 4, w: 4, h: 2 });

    // Only a 2x2 corner left
    const c = { ...createWidget("media", 0, 4, 10, 2), id: "c" };
    const tight = findFreeSlot([a, b, c], 4, 2, 12, 6);
    expect(tight).toEqual({ col: 10, row: 4, w: 2, h: 2 });
  });

  it("moves and resizes widgets without overlapping neighbors", () => {
    const a = { ...createWidget("fps", 0, 0, 4, 2), id: "a" };
    const b = { ...createWidget("cpu", 4, 0, 4, 2), id: "b" };

    // Blocked move into b keeps original position
    const blocked = moveWidgetOnGrid([a, b], "a", 3, 0, 12, 6);
    expect(blocked[0].col).toBe(0);

    // Valid move below b succeeds
    const moved = moveWidgetOnGrid([a, b], "a", 4, 2, 12, 6);
    expect(moved[0]).toMatchObject({ col: 4, row: 2, w: 4, h: 2 });

    // Resize blocked by neighbor keeps old width, valid resize expands height
    const blockedResize = resizeWidgetOnGrid([a, b], "a", 6, 2, 12, 6, 2, 2);
    expect(blockedResize[0].w).toBe(4);
    const taller = resizeWidgetOnGrid([a, b], "a", 4, 4, 12, 6, 2, 2);
    expect(taller[0].h).toBe(4);
  });

  it("reflows landscape widgets cleanly when switching to portrait grid", () => {
    const widgets = [
      { ...createWidget("fps", 0, 0, 6, 4), id: "a" },
      { ...createWidget("cpu", 6, 0, 3, 2), id: "b" },
      { ...createWidget("gpu", 9, 0, 3, 2), id: "c" },
    ];
    const portrait = reflowWidgetsForGrid(widgets, 6, 12);
    expect(portrait).toHaveLength(3);
    for (let i = 0; i < portrait.length; i++) {
      expect(canPlaceWidget(portrait, portrait[i], 6, 12, portrait[i].id)).toBe(true);
    }
  });
});
