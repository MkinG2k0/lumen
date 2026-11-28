import { useEffect, useState, type Ref } from "react";

import { shortTitle, type DockPrefs, type DockSnapshot } from "./model";

type Props = {
  prefs: DockPrefs;
  snapshot: DockSnapshot;
  interactive: boolean;
  showHidden: boolean;
  barRef?: Ref<HTMLDivElement>;
  onActivate?: (hwnd: string, active: boolean) => void;
  onClose?: (hwnd: string) => void;
  onStart?: () => void;
  onTray?: (id: string) => void;
  onToggleHidden?: () => void;
};

export function DockBar({
  prefs,
  snapshot,
  interactive,
  showHidden,
  barRef,
  onActivate,
  onClose,
  onStart,
  onTray,
  onToggleHidden,
}: Props) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);
  const accent = prefs.accentSystem ? snapshot.accent || prefs.accent : prefs.accent;
  const tray = snapshot.tray.filter((icon) => showHidden || prefs.trayHidden || !icon.hidden);

  return (
    <div
      ref={barRef}
      className={`dock${prefs.blur ? " is-blur" : ""}${interactive ? "" : " is-preview"}`}
      style={{
        ["--dock-h" as string]: `${prefs.height}px`,
        ["--dock-icon" as string]: `${prefs.icon}px`,
        ["--dock-radius" as string]: `${prefs.radius}px`,
        ["--dock-gap" as string]: `${prefs.gap}px`,
        ["--dock-alpha" as string]: String(prefs.opacity / 100),
      }}
    >
      {prefs.start ? (
        <>
          <button type="button" className="dock-start" title="Пуск" aria-label="Пуск" onClick={onStart}>
            <WinMark />
          </button>
          <i className="dock-sep" />
        </>
      ) : null}
      <div className="dock-apps">
        {snapshot.apps.map((app) => {
          const active = app.active;
          const caption = shortTitle(app.title, prefs.labelLen);
          return (
            <button
              key={app.hwnd}
              type="button"
              className={active ? "dock-app is-active" : "dock-app"}
              title={app.title}
              aria-label={app.title}
              aria-pressed={active}
              onClick={() => onActivate?.(app.hwnd, active)}
              onAuxClick={(event) => {
                if (event.button === 1) onClose?.(app.hwnd);
              }}
            >
              {app.icon ? (
                <img src={app.icon} alt="" draggable={false} />
              ) : (
                <span className="dock-fallback">{caption.slice(0, 1)}</span>
              )}
              {active && prefs.label ? (
                <span className="dock-label" style={{ maxWidth: `${prefs.labelLen}ch` }}>
                  {caption}
                </span>
              ) : null}
              {active ? <i className="dock-accent" style={{ background: accent }} /> : null}
            </button>
          );
        })}
      </div>
      <i className="dock-sep" />
      <div className="dock-tray">
        {prefs.tray ? (
          <button
            type="button"
            className="dock-sys"
            title="Скрытые значки"
            aria-label="Скрытые значки"
            aria-pressed={showHidden || prefs.trayHidden}
            onClick={onToggleHidden}
          >
            <Chevron />
          </button>
        ) : null}
        {prefs.tray
          ? tray.map((icon) => (
              <button
                key={icon.id}
                type="button"
                className="dock-tray-btn"
                title={icon.tip || "Значок"}
                aria-label={icon.tip || "Значок"}
                onClick={() => onTray?.(icon.id)}
              >
                {icon.icon ? <img src={icon.icon} alt="" draggable={false} /> : <span className="dock-dot" />}
              </button>
            ))
          : null}
        {prefs.lang ? <span className="dock-lang">{snapshot.lang || "—"}</span> : null}
        {prefs.network ? <span className="dock-sys" title={snapshot.online ? "Сеть есть" : "Сеть нет"}><Wifi on={snapshot.online} /></span> : null}
        {prefs.volume ? (
          <span className="dock-sys" title={snapshot.muted ? "Звук выключен" : `Звук ${snapshot.volume}%`}>
            <Speaker level={snapshot.volume} muted={snapshot.muted} />
          </span>
        ) : null}
      </div>
      <i className="dock-sep" />
      <div className="dock-clock">
        <b>{formatTime(now, prefs.hour24, prefs.seconds)}</b>
        {prefs.date ? <small>{formatDate(now)}</small> : null}
      </div>
    </div>
  );
}

function formatDate(date: Date) {
  const day = String(date.getDate()).padStart(2, "0");
  const month = String(date.getMonth() + 1).padStart(2, "0");
  return `${day}.${month}.${date.getFullYear()}`;
}

function formatTime(date: Date, hour24: boolean, seconds: boolean) {
  if (!hour24) {
    return new Intl.DateTimeFormat(undefined, {
      hour: "numeric",
      minute: "2-digit",
      second: seconds ? "2-digit" : undefined,
    }).format(date);
  }
  const hours = String(date.getHours()).padStart(2, "0");
  const minutes = String(date.getMinutes()).padStart(2, "0");
  const tail = seconds ? `:${String(date.getSeconds()).padStart(2, "0")}` : "";
  return `${hours}:${minutes}${tail}`;
}

function WinMark() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <rect x="0" y="0" width="7" height="7" rx="0.6" fill="#0682E4" />
      <rect x="9" y="0" width="7" height="7" rx="0.6" fill="#0682E4" />
      <rect x="0" y="9" width="7" height="7" rx="0.6" fill="#0682E4" />
      <rect x="9" y="9" width="7" height="7" rx="0.6" fill="#0682E4" />
    </svg>
  );
}

function Chevron() {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
      <path d="M2.2 7.4 6 3.6l3.8 3.8" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
    </svg>
  );
}

function Wifi({ on }: { on: boolean }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2 6.2a9 9 0 0 1 12 0" fill="none" stroke="currentColor" strokeWidth="1.3" opacity={on ? 1 : 0.35} />
      <path d="M4.2 8.6a5.6 5.6 0 0 1 7.6 0" fill="none" stroke="currentColor" strokeWidth="1.3" opacity={on ? 1 : 0.35} />
      <path d="M6.3 11a2.6 2.6 0 0 1 3.4 0" fill="none" stroke="currentColor" strokeWidth="1.3" />
      <circle cx="8" cy="13" r="1" fill="currentColor" />
      {on ? null : <path d="M3 13.2 13 3.2" stroke="currentColor" strokeWidth="1.3" />}
    </svg>
  );
}

function Speaker({ level, muted }: { level: number; muted: boolean }) {
  const waves = muted || level <= 0 ? 0 : level < 35 ? 1 : level < 70 ? 2 : 3;
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.5 6.2h2.2L8 3.6v8.8L4.7 9.8H2.5z" fill="currentColor" />
      {waves > 0 ? <path d="M9.4 6.2a2.6 2.6 0 0 1 0 3.6" fill="none" stroke="currentColor" strokeWidth="1.2" /> : null}
      {waves > 1 ? <path d="M11 4.6a5 5 0 0 1 0 6.8" fill="none" stroke="currentColor" strokeWidth="1.2" /> : null}
      {waves > 2 ? <path d="M12.6 3.2a7.2 7.2 0 0 1 0 9.6" fill="none" stroke="currentColor" strokeWidth="1.2" /> : null}
      {muted ? <path d="M10 5.2 14.2 10.8M14.2 5.2 10 10.8" stroke="currentColor" strokeWidth="1.2" /> : null}
    </svg>
  );
}
