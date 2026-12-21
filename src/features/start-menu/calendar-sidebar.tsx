import { type CSSProperties, useEffect, useMemo, useState } from "react";

import {
  buildMonthGrid,
  cellKey,
  formatCalendarHeaderDate,
  formatCalendarMonthYear,
  shiftCalendarMonth,
  WEEKDAYS_SHORT,
} from "@features/taskbar/calendar-grid";
import type { DockPrefs, StartMenuPrefs } from "@shared/model/types";
import { deriveStartMenuThemeVars } from "./themes";

type Props = {
  prefs: StartMenuPrefs;
  dockPrefs: DockPrefs;
  open: boolean;
  width?: number;
  height?: number;
  showClock?: boolean;
  hour24?: boolean;
  seconds?: boolean;
  showTodayButton?: boolean;
  compact?: boolean;
};

function pluralDaysRu(n: number): string {
  const abs = Math.abs(n);
  const mod100 = abs % 100;
  const mod10 = abs % 10;
  if (mod100 >= 11 && mod100 <= 14) return "дней";
  if (mod10 === 1) return "день";
  if (mod10 >= 2 && mod10 <= 4) return "дня";
  return "дней";
}

export function formatRelativeDayLabel(selectedDate: Date, todayDate: Date): string {
  const selUtc = Date.UTC(
    selectedDate.getFullYear(),
    selectedDate.getMonth(),
    selectedDate.getDate(),
  );
  const todayUtc = Date.UTC(
    todayDate.getFullYear(),
    todayDate.getMonth(),
    todayDate.getDate(),
  );
  const diffDays = Math.round((selUtc - todayUtc) / 86_400_000);
  if (diffDays === 0) return "Сегодня";
  if (diffDays === 1) return "Завтра";
  if (diffDays === -1) return "Вчера";
  if (diffDays > 1) return `Через ${diffDays} ${pluralDaysRu(diffDays)}`;
  const past = Math.abs(diffDays);
  return `${past} ${pluralDaysRu(past)} назад`;
}

function formatLiveTime(date: Date, hour24: boolean, seconds: boolean): string {
  return date.toLocaleTimeString("ru-RU", {
    hour: "2-digit",
    minute: "2-digit",
    ...(seconds ? { second: "2-digit" } : {}),
    hour12: !hour24,
  });
}

function parseCellDate(key: string): Date | null {
  const parts = key.split("-");
  if (parts.length !== 3) return null;
  const year = Number(parts[0]);
  const month = Number(parts[1]) - 1;
  const day = Number(parts[2]);
  if (!Number.isFinite(year) || !Number.isFinite(month) || !Number.isFinite(day)) {
    return null;
  }
  return new Date(year, month, day);
}

export function StartMenuCalendarSidebar({
  prefs,
  dockPrefs,
  open,
  width,
  height,
  showClock = true,
  hour24 = true,
  seconds = false,
  showTodayButton = true,
  compact = false,
}: Props) {
  const [now, setNow] = useState(() => new Date());
  const [viewYear, setViewYear] = useState(() => now.getFullYear());
  const [viewMonth, setViewMonth] = useState(() => now.getMonth());
  const [selectedKey, setSelectedKey] = useState(() =>
    cellKey(now.getFullYear(), now.getMonth(), now.getDate()),
  );
  const [wasOpen, setWasOpen] = useState(open);

  useEffect(() => {
    if (open && !wasOpen) {
      const fresh = new Date();
      setNow(fresh);
      setViewYear(fresh.getFullYear());
      setViewMonth(fresh.getMonth());
      setSelectedKey(cellKey(fresh.getFullYear(), fresh.getMonth(), fresh.getDate()));
    }
    setWasOpen(open);
  }, [open, wasOpen]);

  useEffect(() => {
    if (!open) return;
    const intervalMs = showClock ? 1000 : 30_000;
    const id = window.setInterval(() => {
      setNow(new Date());
    }, intervalMs);
    return () => window.clearInterval(id);
  }, [open, showClock]);

  const todayKey = cellKey(now.getFullYear(), now.getMonth(), now.getDate());
  const isCurrentMonth = viewYear === now.getFullYear() && viewMonth === now.getMonth();
  const isTodaySelected = selectedKey === todayKey;

  const cells = useMemo(
    () => buildMonthGrid(viewYear, viewMonth, now),
    [viewYear, viewMonth, todayKey],
  );

  const selectedDate = useMemo(() => parseCellDate(selectedKey) ?? now, [selectedKey, now]);
  const relativeLabel = formatRelativeDayLabel(selectedDate, now);
  const rawHeaderDate = formatCalendarHeaderDate(now);
  const headerDate = rawHeaderDate.charAt(0).toUpperCase() + rawHeaderDate.slice(1);
  const rawSelectedDate = formatCalendarHeaderDate(selectedDate);
  const selectedDateLabel = rawSelectedDate.charAt(0).toUpperCase() + rawSelectedDate.slice(1);

  const goToday = () => {
    const fresh = new Date();
    setNow(fresh);
    setViewYear(fresh.getFullYear());
    setViewMonth(fresh.getMonth());
    setSelectedKey(cellKey(fresh.getFullYear(), fresh.getMonth(), fresh.getDate()));
  };

  const shiftMonth = (delta: number) => {
    const next = shiftCalendarMonth(viewYear, viewMonth, delta);
    setViewYear(next.year);
    setViewMonth(next.month);
  };

  const isCompact = compact || (height !== undefined && height < 275);
  const showFooter = !isCompact;

  const themeVars = deriveStartMenuThemeVars(prefs, dockPrefs);
  const rootStyle = {
    ...themeVars,
    ...({
      "--sm-h": `${height ?? prefs.height}px`,
    } as Record<string, string>),
    ...(width ? { width: `${width}px`, minWidth: `${width}px` } : { width: "100%" }),
    ...(height ? { height: `${height}px` } : { height: "100%" }),
  } as CSSProperties;

  return (
    <aside
      className={`sm-phone-shell${prefs.blur ? " is-blur" : ""}`}
      style={rootStyle}
      aria-label="Календарь"
    >
      <div className="sm-phone-body justify-between gap-2 overflow-hidden">
        {/* Header */}
        <div className="flex items-start justify-between gap-2">
          <div className="min-w-0">
            {showClock ? (
              <div className="font-mono text-[22px] font-semibold leading-none tracking-[-0.02em] tabular-nums">
                {formatLiveTime(now, hour24, seconds)}
              </div>
            ) : null}
            <div
              className={`truncate text-[11.5px] opacity-70 ${
                showClock ? "mt-1" : "font-semibold opacity-90"
              }`}
            >
              {headerDate}
            </div>
          </div>
          {showTodayButton && (!isCurrentMonth || !isTodaySelected) ? (
            <button
              type="button"
              onClick={goToday}
              className="shrink-0 rounded-lg border border-white/12 bg-white/8 px-2 py-1 text-[10.5px] font-medium transition-colors enabled:hover:bg-white/14"
            >
              Сегодня
            </button>
          ) : null}
        </div>

        {/* Month Navigation */}
        <div className="flex items-center justify-between gap-2 border-t border-white/10 pt-2">
          <button
            type="button"
            onClick={goToday}
            title="Перейти к текущему месяцу"
            className="min-w-0 truncate rounded-md px-1 py-0.5 text-left text-[12.5px] font-semibold transition-colors enabled:hover:bg-white/8"
          >
            {formatCalendarMonthYear(viewYear, viewMonth)}
          </button>
          <div className="flex shrink-0 items-center gap-1">
            <button
              type="button"
              aria-label="Предыдущий месяц"
              onClick={() => shiftMonth(-1)}
              className="flex h-6 w-6 items-center justify-center rounded-lg border border-white/10 bg-white/5 text-current/80 transition-colors enabled:hover:bg-white/14 enabled:hover:text-current"
            >
              <svg viewBox="0 0 16 16" className="h-3.5 w-3.5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
                <path d="M10 3.5 5.5 8 10 12.5" />
              </svg>
            </button>
            <button
              type="button"
              aria-label="Следующий месяц"
              onClick={() => shiftMonth(1)}
              className="flex h-6 w-6 items-center justify-center rounded-lg border border-white/10 bg-white/5 text-current/80 transition-colors enabled:hover:bg-white/14 enabled:hover:text-current"
            >
              <svg viewBox="0 0 16 16" className="h-3.5 w-3.5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
                <path d="M6 3.5 10.5 8 6 12.5" />
              </svg>
            </button>
          </div>
        </div>

        {/* Weekdays */}
        <div className="grid grid-cols-7 gap-0.5 text-center">
          {WEEKDAYS_SHORT.map((wd, idx) => (
            <span
              key={wd}
              className={`text-[10px] font-medium ${
                idx >= 5 ? "text-[var(--sm-accent)]/85" : "opacity-50"
              }`}
            >
              {wd}
            </span>
          ))}
        </div>

        {/* Calendar Grid */}
        <div className="grid flex-1 grid-cols-7 grid-rows-6 gap-0.5 min-h-0">
          {cells.map((cell, idx) => {
            const isSelected = cell.key === selectedKey;
            const isWeekend = idx % 7 >= 5;
            const cellClass = cell.isToday
              ? "bg-[var(--sm-accent)] font-semibold text-[#111214]"
              : isSelected
                ? "border border-[var(--sm-accent)]/70 bg-[color-mix(in_srgb,var(--sm-accent)_18%,transparent)] font-medium text-current"
                : cell.inMonth
                  ? isWeekend
                    ? "text-[var(--sm-accent)]/85 enabled:hover:bg-white/10"
                    : "text-current/90 enabled:hover:bg-white/10"
                  : "text-current/30 enabled:hover:bg-white/8 enabled:hover:text-current/60";
            return (
              <button
                key={cell.key}
                type="button"
                aria-label={`${cell.day}.${String(cell.month + 1).padStart(2, "0")}.${cell.year}`}
                aria-pressed={isSelected}
                aria-current={cell.isToday ? "date" : undefined}
                onClick={() => {
                  setSelectedKey(cell.key);
                  if (!cell.inMonth) {
                    setViewYear(cell.year);
                    setViewMonth(cell.month);
                  }
                }}
                className={`flex h-full min-h-[22px] w-full items-center justify-center rounded-lg text-[11px] leading-none tabular-nums transition-colors ${cellClass}`}
              >
                {cell.day}
              </button>
            );
          })}
        </div>

        {/* Selected-day Footer */}
        {showFooter ? (
          <div className="flex items-center justify-between gap-2 rounded-xl border border-white/10 bg-white/5 px-2.5 py-1.5 text-[10.5px]">
            <span className="min-w-0 truncate opacity-85">{selectedDateLabel}</span>
            <span className="shrink-0 font-medium text-[var(--sm-accent)]">{relativeLabel}</span>
          </div>
        ) : null}
      </div>
    </aside>
  );
}
