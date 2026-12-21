import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import { api, desktop } from "@shared/api";
import type { DockNotificationsSnapshot } from "@shared/model/types";
import {
  WEEKDAYS_SHORT,
  buildMonthGrid,
  cellKey,
  formatCalendarHeaderDate,
  formatCalendarMonthYear,
  shiftCalendarMonth,
} from "../calendar-grid";
import { getCachedNotifs, setCachedNotifs } from "./cache";
import { FlyoutCard } from "./shell";

export const CALENDAR_FLYOUT_WIDTH = 336;
export const CALENDAR_FLYOUT_DEFAULT_HEIGHT = 476;

function formatNotifTime(ts: number): string {
  if (!ts || ts <= 0) return "";
  try {
    return new Intl.DateTimeFormat(undefined, {
      hour: "2-digit",
      minute: "2-digit",
    }).format(new Date(ts));
  } catch {
    return "";
  }
}

export function CalendarFlyout({ seq }: { seq: number }) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const [now, setNow] = useState(() => new Date());
  const [view, setView] = useState(() => {
    const d = new Date();
    return { year: d.getFullYear(), month: d.getMonth() };
  });
  const [selectedKey, setSelectedKey] = useState(() => {
    const d = new Date();
    return cellKey(d.getFullYear(), d.getMonth(), d.getDate());
  });
  const [collapsed, setCollapsed] = useState(false);
  const [notifs, setNotifs] = useState<DockNotificationsSnapshot>(
    () => getCachedNotifs() ?? { dnd: false, items: [] },
  );
  const notifGenRef = useRef(0);

  const applyNotifs = (snap: DockNotificationsSnapshot) => {
    setCachedNotifs(snap);
    setNotifs(snap);
  };

  const runNotifMutation = (
    action: () => Promise<DockNotificationsSnapshot>,
    optimistic?: DockNotificationsSnapshot,
  ) => {
    const gen = ++notifGenRef.current;
    if (optimistic) applyNotifs(optimistic);
    void action()
      .then((snap) => {
        if (notifGenRef.current === gen) applyNotifs(snap);
      })
      .catch(() => undefined);
  };

  useEffect(() => {
    const d = new Date();
    setNow(d);
    setView({ year: d.getFullYear(), month: d.getMonth() });
    setSelectedKey(cellKey(d.getFullYear(), d.getMonth(), d.getDate()));
  }, [seq]);

  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);

  useEffect(() => {
    if (!desktop()) return;
    let stop = false;
    const pull = () => {
      const gen = notifGenRef.current;
      void api
        .dockNotificationsList()
        .then((snap) => {
          if (!stop && notifGenRef.current === gen) applyNotifs(snap);
        })
        .catch(() => undefined);
    };
    pull();
    const id = window.setInterval(pull, 3000);
    return () => {
      stop = true;
      window.clearInterval(id);
    };
  }, [seq]);

  useLayoutEffect(() => {
    const el = wrapRef.current;
    if (!el || !desktop()) return;
    const h = Math.min(720, Math.max(220, el.offsetHeight));
    void api.dockFlyoutResize(CALENDAR_FLYOUT_WIDTH, h);
  }, [collapsed, notifs.items.length, seq]);

  const cells = useMemo(() => buildMonthGrid(view.year, view.month, now), [view, now]);

  return (
    <div ref={wrapRef} className="flyout-cal-stack" style={{ width: CALENDAR_FLYOUT_WIDTH }}>
      <FlyoutCard className="flyout-notif-card">
        <div className="flyout-notif-head">
          <span className="flyout-title">Уведомления</span>
          <div className="flyout-notif-actions">
            {notifs.items.length > 0 ? (
              <button
                type="button"
                className="flyout-clear-btn"
                onClick={() =>
                  runNotifMutation(
                    () => api.dockNotificationsClear(),
                    { ...notifs, items: [] },
                  )
                }
              >
                Очистить все
              </button>
            ) : null}
            <button
              type="button"
              className={`flyout-icon-btn${notifs.dnd ? " is-accent" : ""}`}
              title={notifs.dnd ? "Не беспокоить: вкл" : "Не беспокоить"}
              aria-label="Не беспокоить"
              aria-pressed={notifs.dnd}
              onClick={() => runNotifMutation(() => api.dockDndSet(!notifs.dnd))}
            >
              <BellDndIcon />
            </button>
          </div>
        </div>

        {notifs.items.length === 0 ? (
          <div className="flyout-notif-empty">
            {notifs.dnd ? "Режим «Не беспокоить» включён" : "Новых уведомлений нет"}
          </div>
        ) : (
          <div className="flyout-notif-list">
            {notifs.items.map((item) => (
              <div key={item.id} className="flyout-notif-item">
                <div className="flyout-notif-meta">
                  <span className="flyout-notif-app">{item.app}</span>
                  <span className="flyout-notif-time">{formatNotifTime(item.arrivedAt)}</span>
                  <button
                    type="button"
                    className="flyout-notif-dismiss"
                    title="Скрыть уведомление"
                    aria-label="Скрыть уведомление"
                    onClick={() => runNotifMutation(() => api.dockNotificationDismiss(item.id))}
                  >
                    ×
                  </button>
                </div>
                {item.title ? <div className="flyout-notif-title">{item.title}</div> : null}
                {item.body ? <div className="flyout-notif-body">{item.body}</div> : null}
              </div>
            ))}
          </div>
        )}
      </FlyoutCard>

      <FlyoutCard className="flyout-cal-card">
        <div className={`flyout-cal-top${collapsed ? " is-collapsed" : ""}`}>
          <span className="flyout-cal-date">{formatCalendarHeaderDate(now)}</span>
          <button
            type="button"
            className="flyout-icon-btn"
            title={collapsed ? "Развернуть календарь" : "Свернуть календарь"}
            aria-label={collapsed ? "Развернуть календарь" : "Свернуть календарь"}
            aria-expanded={!collapsed}
            onClick={() => setCollapsed((c) => !c)}
          >
            <CollapseChevron collapsed={collapsed} />
          </button>
        </div>

        {!collapsed ? (
          <div className="flyout-cal-body">
            <div className="flyout-cal-month-row">
              <button
                type="button"
                className="flyout-cal-month-btn"
                title="Перейти к сегодняшнему дню"
                onClick={() => {
                  const d = new Date();
                  setView({ year: d.getFullYear(), month: d.getMonth() });
                  setSelectedKey(cellKey(d.getFullYear(), d.getMonth(), d.getDate()));
                }}
              >
                {formatCalendarMonthYear(view.year, view.month)}
              </button>
              <div className="flyout-cal-nav">
                <button
                  type="button"
                  className="flyout-nav-btn"
                  title="Предыдущий месяц"
                  aria-label="Предыдущий месяц"
                  onClick={() => setView((v) => shiftCalendarMonth(v.year, v.month, -1))}
                >
                  <NavTriangle up />
                </button>
                <button
                  type="button"
                  className="flyout-nav-btn"
                  title="Следующий месяц"
                  aria-label="Следующий месяц"
                  onClick={() => setView((v) => shiftCalendarMonth(v.year, v.month, 1))}
                >
                  <NavTriangle up={false} />
                </button>
              </div>
            </div>

            <div className="flyout-cal-weekdays">
              {WEEKDAYS_SHORT.map((day) => (
                <span key={day}>{day}</span>
              ))}
            </div>

            <div key={`${view.year}-${view.month}`} className="flyout-cal-grid flyout-cal-grid-anim">
              {cells.map((cell) => {
                const selected = cell.key === selectedKey;
                return (
                  <button
                    key={cell.key}
                    type="button"
                    className={`flyout-cal-day${cell.inMonth ? "" : " is-out"}${cell.isToday ? " is-today" : ""}${selected && !cell.isToday ? " is-selected" : ""}`}
                    onClick={() => {
                      setSelectedKey(cell.key);
                      if (!cell.inMonth) {
                        setView({ year: cell.year, month: cell.month });
                      }
                    }}
                  >
                    {cell.day}
                  </button>
                );
              })}
            </div>
          </div>
        ) : null}
      </FlyoutCard>
    </div>
  );
}

function BellDndIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M8 2.2a3.7 3.7 0 0 0-3.7 3.7v2.45L3 10.65v.75h10v-.75l-1.3-2.3V5.9A3.7 3.7 0 0 0 8 2.2Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.2"
        strokeLinejoin="round"
      />
      <path d="M6.4 12.6a1.6 1.6 0 0 0 3.2 0" fill="none" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
      <path d="M10.8 2.6h2.7l-2.6 2.8h2.7" fill="none" stroke="currentColor" strokeWidth="1.1" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function CollapseChevron({ collapsed }: { collapsed: boolean }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 16 16"
      aria-hidden="true"
      style={{
        transform: collapsed ? "rotate(180deg)" : "rotate(0deg)",
        transition: "transform 160ms cubic-bezier(0.16, 1, 0.3, 1)",
      }}
    >
      <path
        d="M3.5 5.8 8 10.3l4.5-4.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function NavTriangle({ up }: { up: boolean }) {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
      {up ? (
        <path d="M5 2.5 8.5 7H1.5Z" fill="currentColor" />
      ) : (
        <path d="M5 7.5 8.5 3H1.5Z" fill="currentColor" />
      )}
    </svg>
  );
}
