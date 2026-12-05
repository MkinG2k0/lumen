export type CalendarCell = {
  key: string;
  year: number;
  month: number;
  day: number;
  inMonth: boolean;
  isToday: boolean;
};

export const WEEKDAYS_SHORT = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"] as const;

const WEEKDAYS_FULL = [
  "воскресенье",
  "понедельник",
  "вторник",
  "среда",
  "четверг",
  "пятница",
  "суббота",
] as const;

const MONTHS_NOMINATIVE = [
  "Январь",
  "Февраль",
  "Март",
  "Апрель",
  "Май",
  "Июнь",
  "Июль",
  "Август",
  "Сентябрь",
  "Октябрь",
  "Ноябрь",
  "Декабрь",
] as const;

const MONTHS_GENITIVE = [
  "января",
  "февраля",
  "марта",
  "апреля",
  "мая",
  "июня",
  "июля",
  "августа",
  "сентября",
  "октября",
  "ноября",
  "декабря",
] as const;

export function formatCalendarHeaderDate(date: Date): string {
  const weekday = WEEKDAYS_FULL[date.getDay()] ?? "";
  const month = MONTHS_GENITIVE[date.getMonth()] ?? "";
  return `${weekday}, ${date.getDate()} ${month}`;
}

export function formatCalendarMonthYear(year: number, month: number): string {
  const norm = new Date(year, month, 1);
  const name = MONTHS_NOMINATIVE[norm.getMonth()] ?? "";
  return `${name} ${norm.getFullYear()}`;
}

export function shiftCalendarMonth(
  year: number,
  month: number,
  delta: number,
): { year: number; month: number } {
  const shifted = new Date(year, month + delta, 1);
  return { year: shifted.getFullYear(), month: shifted.getMonth() };
}

export function cellKey(year: number, month: number, day: number): string {
  return `${year}-${String(month + 1).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

export function buildMonthGrid(
  year: number,
  month: number,
  today: Date = new Date(),
): CalendarCell[] {
  const first = new Date(year, month, 1);
  const lead = (first.getDay() + 6) % 7;
  const start = new Date(year, month, 1 - lead);
  const todayY = today.getFullYear();
  const todayM = today.getMonth();
  const todayD = today.getDate();

  const cells: CalendarCell[] = [];
  for (let i = 0; i < 42; i += 1) {
    const cur = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i);
    const cy = cur.getFullYear();
    const cm = cur.getMonth();
    const cd = cur.getDate();
    cells.push({
      key: cellKey(cy, cm, cd),
      year: cy,
      month: cm,
      day: cd,
      inMonth: cy === first.getFullYear() && cm === first.getMonth(),
      isToday: cy === todayY && cm === todayM && cd === todayD,
    });
  }
  return cells;
}
