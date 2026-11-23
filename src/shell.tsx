import { useEffect, useState, type ReactNode } from "react";

import type { Mode } from "./types";

const NAV: { id: Mode; label: string }[] = [
  { id: "clipboard", label: "Буфер" },
  { id: "load", label: "Нагрузка" },
  { id: "translate", label: "Перевод" },
  { id: "capture", label: "Снимок" },
  { id: "notes", label: "Заметки" },
  { id: "tools", label: "Ещё" },
  { id: "cursor", label: "Cursor" },
  { id: "settings", label: "Настройки" },
];

type Props = {
  mode: Mode;
  cpu: number;
  toast: string;
  shortcutError: string | null;
  onMode: (mode: Mode) => void;
  onHide: () => void;
  children: ReactNode;
};

export function Shell({ mode, cpu, toast, shortcutError, onMode, onHide, children }: Props) {
  const [time, setTime] = useState(() => formatTime(new Date()));

  useEffect(() => {
    const id = window.setInterval(() => setTime(formatTime(new Date())), 15_000);
    return () => window.clearInterval(id);
  }, []);

  return (
    <section className="visor">
      <div className="slit" aria-hidden="true">
        <i style={{ width: `${Math.max(2, Math.min(100, cpu))}%` }} />
      </div>
      <header className="flex items-center gap-3 px-4 pt-3 pb-2">
        <button className="text-[13px] font-medium tracking-tight" onClick={() => onMode("home")}>
          Lumen
        </button>
        <span className="text-[12px] text-faint" data-tauri-drag-region>
          рабочий слой
        </span>
        <time className="ml-auto font-mono text-[11px] text-muted" data-tauri-drag-region>
          {time}
        </time>
        <button className="quiet" onClick={onHide}>
          Скрыть
        </button>
      </header>
      <div className="stage">{children}</div>
      <nav className="flex gap-0.5 overflow-x-auto px-2 pb-1 [scrollbar-width:none]">
        {NAV.map((item) => (
          <button
            key={item.id}
            className="nav-btn"
            aria-current={mode === item.id ? "page" : undefined}
            onClick={() => onMode(item.id)}
          >
            {item.label}
          </button>
        ))}
      </nav>
      <footer className="flex items-center gap-2 border-t border-line px-4 py-2.5 text-[11px] text-faint">
        <Key name="alt" />
        <Key name="x" />
        <span>скрыть</span>
        <span className="mx-1 text-faint">/</span>
        <Key name="alt" />
        <Key name="v" />
        <span>буфер</span>
        <span className="ml-auto truncate text-muted">{toast || shortcutError || ""}</span>
      </footer>
    </section>
  );
}

function Key({ name }: { name: string }) {
  return <span className="keycap">{name}</span>;
}

function formatTime(date: Date) {
  return date.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
}
