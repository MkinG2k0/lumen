import { describe, expect, it } from "vitest";

import {
  MEDIA_PAGE_SIZE,
  buildPaginationTokens,
  clampPage,
  getTotalPages,
  sliceMediaPage,
} from "./media-pagination";

describe("media pagination", () => {
  it("uses 12 items per page by default", () => {
    expect(MEDIA_PAGE_SIZE).toBe(12);
  });

  it("computes total pages with a minimum of 1", () => {
    expect(getTotalPages(0)).toBe(1);
    expect(getTotalPages(1)).toBe(1);
    expect(getTotalPages(12)).toBe(1);
    expect(getTotalPages(13)).toBe(2);
    expect(getTotalPages(4308)).toBe(359);
  });

  it("clamps invalid and out-of-range page numbers", () => {
    expect(clampPage(-5, 10)).toBe(1);
    expect(clampPage(0, 10)).toBe(1);
    expect(clampPage(Number.NaN, 10)).toBe(1);
    expect(clampPage(2.9, 10)).toBe(2);
    expect(clampPage(99, 10)).toBe(10);
  });

  it("slices pages cleanly including empty, partial last page, and out-of-range clamp", () => {
    expect(sliceMediaPage([], 2)).toEqual({
      items: [],
      page: 1,
      totalPages: 1,
      start: 0,
      end: 0,
    });

    const items = Array.from({ length: 28 }, (_, i) => `item-${i + 1}`);

    expect(sliceMediaPage(items, 1)).toEqual({
      items: items.slice(0, 12),
      page: 1,
      totalPages: 3,
      start: 1,
      end: 12,
    });

    expect(sliceMediaPage(items, 2)).toEqual({
      items: items.slice(12, 24),
      page: 2,
      totalPages: 3,
      start: 13,
      end: 24,
    });

    expect(sliceMediaPage(items, 3)).toEqual({
      items: items.slice(24, 28),
      page: 3,
      totalPages: 3,
      start: 25,
      end: 28,
    });

    expect(sliceMediaPage(items, 10)).toEqual({
      items: items.slice(24, 28),
      page: 3,
      totalPages: 3,
      start: 25,
      end: 28,
    });
  });

  it("builds compact pagination tokens for small and large page counts", () => {
    expect(buildPaginationTokens(1, 1)).toEqual([1]);
    expect(buildPaginationTokens(3, 6)).toEqual([1, 2, 3, 4, 5, 6]);

    expect(buildPaginationTokens(1, 7)).toEqual([1, 2, 3, 4, "ellipsis-right", 7]);
    expect(buildPaginationTokens(4, 7)).toEqual([
      1,
      "ellipsis-left",
      3,
      4,
      5,
      "ellipsis-right",
      7,
    ]);
    expect(buildPaginationTokens(6, 7)).toEqual([1, "ellipsis-left", 4, 5, 6, 7]);

    expect(buildPaginationTokens(2, 10)).toEqual([1, 2, 3, 4, "ellipsis-right", 10]);
    expect(buildPaginationTokens(5, 10)).toEqual([
      1,
      "ellipsis-left",
      4,
      5,
      6,
      "ellipsis-right",
      10,
    ]);
    expect(buildPaginationTokens(9, 10)).toEqual([1, "ellipsis-left", 7, 8, 9, 10]);

    expect(buildPaginationTokens(1, 359)).toEqual([1, 2, 3, 4, "ellipsis-right", 359]);
    expect(buildPaginationTokens(180, 359)).toEqual([
      1,
      "ellipsis-left",
      179,
      180,
      181,
      "ellipsis-right",
      359,
    ]);
    expect(buildPaginationTokens(358, 359)).toEqual([1, "ellipsis-left", 356, 357, 358, 359]);
  });
});
