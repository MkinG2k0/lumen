import { useEffect, useState, type ReactNode } from "react";

import { api, desktop } from "./api";
import { HideIcon, ModeIcon, PinIcon } from "./icons";
import { modeAllowed, type Features, type Mode } from "./types";

const NAV: { id: Mode; label: string }[] = [
  { id: "chat", label: "Чат" },
  { id: "clipboard", label: "Буфер" },
  { id: "load", label: "Нагрузка" },
  { id: "devices", label: "Устройства" },
  { id: "dispatcher", label: "Диспетчер" },
  { id: "translate", label: "Перевод" },
  { id: "capture", label: "Снимок" },
  { id: "notes", label: "Заметки" },
  { id: "tools", label: "Ещё" },
  { id: "cursor", label: "Cursor" },
  { id: "panel", label: "Панель" },
  { id: "settings", label: "Настройки" },
];

type Props = {
  mode: Mode;
  pinned: boolean;
  features: Features;
  hotkeyHints: boolean;
  toast: string;
  shortcutError: string | null;
  onMode: (mode: Mode) => void;
  onHide: () => void;
  onPin: () => void;
  onDrag: () => void;
  children: ReactNode;
};

export function Shell({
  mode,
  pinned,
  features,
  hotkeyHints,
  toast,
  shortcutError,
  onMode,
  onHide,
  onPin,
  onDrag,
  children,
}: Props) {
  const [time, setTime] = useState(() => formatTime(new Date()));
  const status = toast || shortcutError || "";

  useEffect(() => {
    const id = window.setInterval(() => setTime(formatTime(new Date())), 15_000);
    return () => window.clearInterval(id);
  }, []);

  return (
    <section
      className="visor"
      onMouseDown={() => {
        if (desktop()) void api.focusWindow();
      }}
    >
      <header className="flex items-center gap-3 px-4 pt-3 pb-2">
        <button className="text-[13px] font-medium tracking-tight" onClick={() => onMode("home")}>
          Lumen
        </button>
        <div
          className={`drag-fill flex items-center gap-3${pinned ? "" : " is-locked"}`}
          onMouseDown={(event) => {
            if (!pinned || event.button !== 0) return;
            onDrag();
          }}
        >
          <span className="text-[12px] text-faint">рабочий слой</span>
          <time className="ml-auto font-mono text-[11px] text-muted">{time}</time>
        </div>
        <div className="flex items-center">
          <button
            className="icon-btn"
            title={pinned ? "Открепить" : "Закрепить"}
            aria-label={pinned ? "Открепить" : "Закрепить"}
            aria-pressed={pinned}
            onClick={onPin}
          >
            <PinIcon filled={pinned} />
          </button>
          <button className="icon-btn" title="Скрыть" aria-label="Скрыть" onClick={onHide}>
            <HideIcon />
          </button>
        </div>
      </header>
      <div className={mode === "chat" ? "stage stage-lock" : "stage"}>{children}</div>
      <nav className={`flex items-center justify-between px-3${hotkeyHints ? " pb-1" : " pb-3"}`}>
        {NAV.filter((item) => modeAllowed(item.id, features)).map((item) => (
          <button
            key={item.id}
            className="nav-btn"
            title={item.label}
            aria-label={item.label}
            aria-current={mode === item.id ? "page" : undefined}
            onClick={() => onMode(item.id)}
          >
            <ModeIcon mode={item.id} />
          </button>
        ))}
      </nav>
      {hotkeyHints && (
        <footer className="flex items-center gap-2 border-t border-line px-4 py-2.5 text-[11px] text-faint">
          <Key name="alt" />
          <Key name="x" />
          <span>скрыть</span>
          {features.clipboard && (
            <>
              <span className="mx-1 text-faint">/</span>
              <Key name="alt" />
              <Key name="v" />
              <span>буфер</span>
            </>
          )}
          {status ? <span className="ml-auto truncate text-muted">{status}</span> : null}
        </footer>
      )}
      {!hotkeyHints && status ? (
        <p className="px-4 pb-2.5 text-right text-[11px] text-muted">{status}</p>
      ) : null}
    </section>
  );
}

function Key({ name }: { name: string }) {
  return <span className="keycap">{name}</span>;
}

function formatTime(date: Date) {
  return date.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
}
