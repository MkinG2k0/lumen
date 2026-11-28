import { useEffect, useState, type ReactNode } from "react";

import { FeatureIcon, HideIcon, ModeIcon, PinIcon, SettingsIcon } from "./icons";
import { featureLabel, formatHotkey, resolveHotkey, type Hotkeys } from "./lib/hotkeys";
import { FEATURES, modeAllowed, type FeatureId, type Features, type Mode } from "./types";

const NAV: { id: Mode; label: string }[] = [
  { id: "chat", label: "Чат" },
  { id: "clipboard", label: "Буфер" },
  { id: "load", label: "Нагрузка" },
  { id: "devices", label: "Устройства" },
  { id: "dispatcher", label: "Диспетчер" },
  { id: "translate", label: "Перевод" },
  { id: "capture", label: "Снимок" },
  { id: "notes", label: "Заметки" },
  { id: "obsidian", label: "Obsidian" },
  { id: "tools", label: "Ещё" },
  { id: "cursor", label: "Cursor" },
  { id: "debug", label: "Debug" },
  { id: "taskbar", label: "Тулбар" },
  { id: "panel", label: "Панель" },
  { id: "settings", label: "Настройки" },
];

type Props = {
  mode: Mode;
  pinned: boolean;
  features: Features;
  hotkeyHints: boolean;
  hotkeys?: Hotkeys;
  toast: string;
  shortcutError: string | null;
  onMode: (mode: Mode) => void;
  onHide: () => void;
  onPin: () => void;
  onDrag: () => void;
  onFeatureSettings: (id: FeatureId) => void;
  children: ReactNode;
};

export function Shell({
  mode,
  pinned,
  features,
  hotkeyHints,
  hotkeys = {},
  toast,
  shortcutError,
  onMode,
  onHide,
  onPin,
  onDrag,
  onFeatureSettings,
  children,
}: Props) {
  const [time, setTime] = useState(() => formatTime(new Date()));
  const [toolMenu, setToolMenu] = useState(false);
  const status = toast || shortcutError || "";
  const gear = gearTarget(mode, features);

  useEffect(() => {
    const id = window.setInterval(() => setTime(formatTime(new Date())), 15_000);
    return () => window.clearInterval(id);
  }, []);

  useEffect(() => {
    setToolMenu(false);
  }, [mode]);

  return (
    <section className="fixed inset-0 overflow-hidden rounded-[18px] border-0 bg-panel motion-safe:animate-[rise_180ms_ease-out]">
      <div className="absolute inset-0 flex min-h-0 flex-col overflow-hidden rounded-[inherit] bg-panel">
      <header className="flex items-center gap-3 px-4 pt-3.5 pb-2">
        <button
          className="text-[13px] font-medium tracking-tight text-ink"
          onClick={() => onMode("home")}
        >
          Lumen
        </button>
        <div
          className={`min-w-0 flex-1 select-none flex items-center gap-3 ${pinned ? "cursor-grab" : "cursor-default"}`}
          onMouseDown={(event) => {
            if (!pinned || event.button !== 0) return;
            onDrag();
          }}
        >
          <span className="text-[12px] text-faint">{modeSubtitle(mode)}</span>
          <time className="ml-auto font-mono text-[11px] tabular-nums text-muted">{time}</time>
        </div>
        <div className="relative flex items-center gap-0.5">
          {gear ? (
            <button
              className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
              title={gear.length === 1 ? `Настройки: ${featureLabel(gear[0])}` : "Настройки раздела"}
              aria-label={gear.length === 1 ? `Настройки: ${featureLabel(gear[0])}` : "Настройки раздела"}
              aria-expanded={gear.length > 1 ? toolMenu : undefined}
              aria-pressed={gear.length > 1 ? toolMenu : undefined}
              onClick={() => {
                if (gear.length === 1) {
                  setToolMenu(false);
                  onFeatureSettings(gear[0]);
                  return;
                }
                setToolMenu((open) => !open);
              }}
            >
              <SettingsIcon />
            </button>
          ) : null}
          {toolMenu && gear && gear.length > 1 ? (
            <div className="absolute top-8 right-0 z-20 flex min-w-36 flex-col gap-0.5 rounded-xl border border-line bg-panel p-1 shadow-[0_12px_32px_rgba(0,0,0,0.35)]">
              {gear.map((id) => (
                <button
                  key={id}
                  className="flex items-center gap-2 rounded-lg border-0 bg-transparent px-2 py-1.5 text-left text-[12px] text-ink hover:bg-[var(--color-hover)]"
                  onClick={() => {
                    setToolMenu(false);
                    onFeatureSettings(id);
                  }}
                >
                  <FeatureIcon id={id} />
                  {featureLabel(id)}
                </button>
              ))}
            </div>
          ) : null}
          <button
            className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
            title={pinned ? "Открепить" : "Закрепить"}
            aria-label={pinned ? "Открепить" : "Закрепить"}
            aria-pressed={pinned}
            onClick={onPin}
          >
            <PinIcon filled={pinned} />
          </button>
          <button className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink" title="Скрыть" aria-label="Скрыть" onClick={onHide}>
            <HideIcon />
          </button>
        </div>
      </header>
      <div className={mode === "chat" ? "flex min-h-0 flex-1 flex-col overflow-hidden px-[14px] pt-1 pb-3 [&>*]:min-h-0 [&>*]:flex-1" : "min-h-0 flex-1 overflow-auto px-[14px] pt-1 pb-3"}>{children}</div>
      <nav className={`flex items-center justify-between overflow-x-auto px-2.5${hotkeyHints ? " pb-1" : " pb-2.5"}`}>
        {NAV.filter((item) => modeAllowed(item.id, features)).map((item) => (
          <button
            key={item.id}
            className="inline-flex h-9 w-10 shrink-0 items-center justify-center rounded-[10px] border-0 bg-transparent p-0 text-muted [&_svg]:size-5 aria-[current=page]:bg-[var(--color-hover-strong)] aria-[current=page]:text-ink"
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
          <HotkeyHint value={resolveHotkey(hotkeys, "panel.toggle")} label="скрыть" />
          {features.clipboard ? (
            <HotkeyHint
              value={resolveHotkey(hotkeys, "clipboard.open")}
              label="буфер"
              prefix="/"
            />
          ) : null}
          {status ? <span className="ml-auto truncate text-muted">{status}</span> : null}
        </footer>
      )}
      {!hotkeyHints && status ? (
        <p className="px-4 pb-2.5 text-right text-[11px] text-muted">{status}</p>
      ) : null}
      </div>
    </section>
  );
}

function gearTarget(mode: Mode, features: Features): FeatureId[] | null {
  if (mode === "taskbar") return null;
  if (FEATURES.some((item) => item.id === mode)) return [mode as FeatureId];
  if (mode !== "tools") return null;
  const tools = (["timer", "dropper", "units"] as const).filter((id) => features[id]);
  return tools.length > 0 ? [...tools] : null;
}

function modeSubtitle(mode: Mode) {
  if (mode === "home") return "рабочий слой";
  return NAV.find((item) => item.id === mode)?.label.toLowerCase() ?? "рабочий слой";
}

function HotkeyHint({
  value,
  label,
  prefix,
}: {
  value: string;
  label: string;
  prefix?: string;
}) {
  if (!value) return null;
  const parts = formatHotkey(value).split("+");
  return (
    <>
      {prefix ? <span className="mx-1 text-faint">{prefix}</span> : null}
      {parts.map((part) => (
        <span key={`${label}-${part}`} className="inline-flex min-w-4 items-center justify-center rounded-[5px] border border-[#34343a] bg-gradient-to-b from-[#222226] to-[#161618] px-[5px] py-px font-mono text-[10px] tracking-[0.04em] text-[#d4d4d8] shadow-[inset_0_-1px_0_rgba(0,0,0,0.55),0_1px_0_rgba(255,255,255,0.04)]">
          {part.toLowerCase()}
        </span>
      ))}
      <span>{label}</span>
    </>
  );
}

function formatTime(date: Date) {
  return date.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
}
