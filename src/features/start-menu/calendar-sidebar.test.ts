import { describe, expect, it } from "vitest";
import { formatRelativeDayLabel } from "./calendar-sidebar";

describe("formatRelativeDayLabel", () => {
  const today = new Date(2026, 11, 21, 16, 0, 0);

  it("handles today, tomorrow, and yesterday", () => {
    expect(formatRelativeDayLabel(new Date(2026, 11, 21), today)).toBe("Сегодня");
    expect(formatRelativeDayLabel(new Date(2026, 11, 22), today)).toBe("Завтра");
    expect(formatRelativeDayLabel(new Date(2026, 11, 20), today)).toBe("Вчера");
  });

  it("uses Russian pluralization for future dates", () => {
    expect(formatRelativeDayLabel(new Date(2026, 11, 23), today)).toBe("Через 2 дня");
    expect(formatRelativeDayLabel(new Date(2026, 11, 24), today)).toBe("Через 3 дня");
    expect(formatRelativeDayLabel(new Date(2026, 11, 26), today)).toBe("Через 5 дней");
    expect(formatRelativeDayLabel(new Date(2027, 0, 1), today)).toBe("Через 11 дней");
    expect(formatRelativeDayLabel(new Date(2027, 0, 11), today)).toBe("Через 21 день");
  });

  it("uses Russian pluralization for past dates", () => {
    expect(formatRelativeDayLabel(new Date(2026, 11, 19), today)).toBe("2 дня назад");
    expect(formatRelativeDayLabel(new Date(2026, 11, 16), today)).toBe("5 дней назад");
    expect(formatRelativeDayLabel(new Date(2026, 11, 10), today)).toBe("11 дней назад");
    expect(formatRelativeDayLabel(new Date(2026, 10, 30), today)).toBe("21 день назад");
  });
});
