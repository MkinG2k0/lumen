export const MEDIA_PAGE_SIZE = 12;

export type PaginationToken = number | "ellipsis-left" | "ellipsis-right";

export type MediaPageSlice<T> = {
  items: T[];
  page: number;
  totalPages: number;
  start: number;
  end: number;
};

/** Computes total number of pages (at least 1) for the given item count and page size. */
export function getTotalPages(totalItems: number, pageSize = MEDIA_PAGE_SIZE): number {
  const safeSize = Math.max(1, Math.floor(pageSize) || MEDIA_PAGE_SIZE);
  const safeTotal = Math.max(0, Math.floor(totalItems) || 0);
  return Math.max(1, Math.ceil(safeTotal / safeSize));
}

/** Clamps a page number to the valid 1-based range `1..totalPages`. */
export function clampPage(page: number, totalPages: number): number {
  const safeMax = Math.max(1, Math.floor(totalPages) || 1);
  if (!Number.isFinite(page) || page < 1) return 1;
  return Math.min(Math.floor(page), safeMax);
}

/** Returns the 12-item (by default) slice and 1-based range metadata for the requested page. */
export function sliceMediaPage<T>(
  items: readonly T[],
  page: number,
  pageSize = MEDIA_PAGE_SIZE,
): MediaPageSlice<T> {
  const safeSize = Math.max(1, Math.floor(pageSize) || MEDIA_PAGE_SIZE);
  const totalPages = getTotalPages(items.length, safeSize);
  const safePage = clampPage(page, totalPages);
  const fromIdx = (safePage - 1) * safeSize;
  const sliced = items.slice(fromIdx, fromIdx + safeSize);
  const start = sliced.length === 0 ? 0 : fromIdx + 1;
  const end = sliced.length === 0 ? 0 : fromIdx + sliced.length;
  return {
    items: sliced,
    page: safePage,
    totalPages,
    start,
    end,
  };
}

/** Builds compact numbered pagination tokens with ellipses around the current page. */
export function buildPaginationTokens(currentPage: number, totalPages: number): PaginationToken[] {
  const safeTotal = Math.max(1, Math.floor(totalPages) || 1);
  const page = clampPage(currentPage, safeTotal);

  if (safeTotal <= 6) {
    return Array.from({ length: safeTotal }, (_, i) => i + 1);
  }
  if (page <= 3) {
    return [1, 2, 3, 4, "ellipsis-right", safeTotal];
  }
  if (page >= safeTotal - 2) {
    return [1, "ellipsis-left", safeTotal - 3, safeTotal - 2, safeTotal - 1, safeTotal];
  }
  return [1, "ellipsis-left", page - 1, page, page + 1, "ellipsis-right", safeTotal];
}
