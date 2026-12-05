import { describe, expect, it } from "vitest";

import {
  buildMonthGrid,
  formatCalendarHeaderDate,
  formatCalendarMonthYear,
  shiftCalendarMonth,
} from "./calendar-grid";

describe("calendar grid", () => {
  it("builds a 42-cell Monday-first grid for December 2026 matching Windows 11", () => {
    const today = new Date(2026, 11, 5);
    const cells = buildMonthGrid(2026, 11, today);
    expect(cells).toHaveLength(42);
    expect(cells[0]).toMatchObject({ year: 2026, month: 10, day: 30, inMonth: false, isToday: false });
    expect(cells[1]).toMatchObject({ year: 2026, month: 11, day: 1, inMonth: true, isToday: false });
    expect(cells[5]).toMatchObject({ year: 2026, month: 11, day: 5, inMonth: true, isToday: true });
    expect(cells[31]).toMatchObject({ year: 2026, month: 11, day: 31, inMonth: true, isToday: false });
    expect(cells[32]).toMatchObject({ year: 2027, month: 0, day: 1, inMonth: false, isToday: false });
  });

  it("formats Russian header date and month/year title", () => {
    expect(formatCalendarHeaderDate(new Date(2026, 11, 5))).toBe("суббота, 5 декабря");
    expect(formatCalendarMonthYear(2026, 11)).toBe("Декабрь 2026");
  });

  it("wraps years when shifting months", () => {
    expect(shiftCalendarMonth(2026, 0, -1)).toEqual({ year: 2025, month: 11 });
    expect(shiftCalendarMonth(2026, 11, 1)).toEqual({ year: 2027, month: 0 });
  });
});
