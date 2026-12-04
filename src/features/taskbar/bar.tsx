import { Fragment, useEffect, useState, type Ref } from "react";

import { dockParts, formatDockDate, formatDockTime, type DockPrefs, type DockSnapshot } from "./model";

type Props = {
  prefs: DockPrefs;
  snapshot: DockSnapshot;
  interactive: boolean;
  showHidden: boolean;
  role?: "apps" | "tools";
  side?: boolean;
  barRef?: Ref<HTMLDivElement>;
  onActivate?: (hwnd: string, active: boolean) => void;
  onLaunch?: (path: string) => void;
  onClose?: (hwnd: string) => void;
  onStart?: () => void;
  onSearch?: () => void;
  onTray?: (id: string) => void;
  onToggleHidden?: () => void;
};

export function DockBar({
  prefs,
  snapshot,
  interactive,
  showHidden,
  role = "apps",
  side = false,
  barRef,
  onActivate,
  onLaunch,
  onClose,
  onStart,
  onSearch,
  onTray,
  onToggleHidden,
}: Props) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);
  const tray = snapshot.tray.filter((icon) => showHidden || prefs.trayHidden || !icon.hidden);
  const parts = dockParts(prefs, snapshot.apps.length).filter((part) =>
    role === "apps" ? part === "start" || part === "apps" : part === "tray" || part === "clock",
  );
  if (role === "apps" && prefs.search && !parts.includes("start")) parts.unshift("start");

  return (
    <div
      ref={barRef}
      className={`dock${prefs.blur ? " is-blur" : ""}${interactive ? "" : " is-preview"}${side ? " is-side" : ""}`}
      style={{
        ["--dock-h" as string]: `${prefs.height}px`,
        ["--dock-icon" as string]: `${prefs.icon}px`,
        ["--dock-radius" as string]: `${prefs.radius}px`,
        ["--dock-gap" as string]: `${prefs.gap}px`,
        ["--dock-alpha" as string]: String(prefs.opacity / 100),
      }}
    >
      {parts.map((part, index) => (
        <Fragment key={part}>
          {index > 0 ? <i className="dock-sep" /> : null}
          {part === "start" ? (
            <span className="dock-apps">
              {prefs.start ? (
                <button type="button" className="dock-start" title="Пуск" aria-label="Пуск" onClick={onStart}>
                  <WinMark />
                </button>
              ) : null}
              {prefs.search ? (
                <button type="button" className="dock-start" title="Поиск" aria-label="Поиск" onClick={onSearch}>
                  <SearchMark />
                </button>
              ) : null}
            </span>
          ) : null}
          {part === "apps" ? (
            <div className="dock-apps">
              {snapshot.apps.map((app) => (
                <button
                  key={app.hwnd}
                  type="button"
                  className="dock-app"
                  title={app.title}
                  aria-label={app.title}
                  onClick={() => {
                    if (app.hwnd.startsWith("pin:")) onLaunch?.(app.launch ?? "");
                    else onActivate?.(app.hwnd, app.active);
                  }}
                  onAuxClick={(event) => {
                    if (event.button === 1 && !app.hwnd.startsWith("pin:")) onClose?.(app.hwnd);
                  }}
                >
                  {app.icon ? (
                    <img src={app.icon} alt="" draggable={false} />
                  ) : (
                    <span className="dock-fallback">{app.title.slice(0, 1)}</span>
                  )}
                </button>
              ))}
            </div>
          ) : null}
          {part === "tray" ? (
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
              {prefs.network ? (
                <span className="dock-sys" title={snapshot.online ? "Сеть есть" : "Сеть нет"}>
                  <Wifi on={snapshot.online} />
                </span>
              ) : null}
              {prefs.volume ? (
                <span className="dock-sys" title={snapshot.muted ? "Звук выключен" : `Звук ${snapshot.volume}%`}>
                  <Speaker level={snapshot.volume} muted={snapshot.muted} />
                </span>
              ) : null}
            </div>
          ) : null}
          {part === "clock" ? (
            <div className="dock-clock">
              <b>{formatDockTime(now, prefs.hour24, prefs.seconds)}</b>
              {prefs.date ? <small>{formatDockDate(now)}</small> : null}
            </div>
          ) : null}
        </Fragment>
      ))}
    </div>
  );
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

function SearchMark() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="7" cy="7" r="4.2" fill="none" stroke="currentColor" strokeWidth="1.6" />
      <path d="M10.2 10.2 13.4 13.4" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
    </svg>
  );
}

function Chevron() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M3.2 9.4 8 4.6l4.8 4.8" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function Wifi({ on }: { on: boolean }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" opacity={on ? 1 : 0.45}>
      <path d="M1.15 6.15a10.2 10.2 0 0 1 13.7 0" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <path d="M3.15 8.45a7 7 0 0 1 9.7 0" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <path d="M5.15 10.7a3.9 3.9 0 0 1 5.7 0" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <circle cx="8" cy="13.15" r="1.05" fill="currentColor" />
    </svg>
  );
}

function Speaker({ level, muted }: { level: number; muted: boolean }) {
  const waves = muted || level <= 0 ? 0 : level < 34 ? 1 : level < 67 ? 2 : 3;
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.1 6.15h2.15L7.7 3.35v9.3L4.25 9.85H2.1Z" fill="currentColor" />
      {waves > 0 ? <path d="M9.35 6.35a2.7 2.7 0 0 1 0 3.3" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
      {waves > 1 ? <path d="M10.85 4.85a5 5 0 0 1 0 6.3" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
      {waves > 2 ? <path d="M12.35 3.4a7.2 7.2 0 0 1 0 9.2" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
      {muted ? <path d="M9.4 5.3 14 10.7M14 5.3 9.4 10.7" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
    </svg>
  );
}
