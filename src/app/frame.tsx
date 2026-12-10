import { useEffect, useRef, useState, type ReactNode } from "react";
import { NavLink } from "react-router";

import { FEATURES, NAV, visibleNav } from "@entities/feature";
import { featureLabel, formatHotkey, resolveHotkey, type Hotkeys } from "@shared/lib/hotkeys";
import type { FeatureId, Features, Mode } from "@shared/model/types";
import { FeatureIcon, HideIcon, ModeIcon, PinIcon, ReloadButton, SettingsIcon, StoreIcon } from "@shared/ui";
import { tabPath } from "./paths";

type Props = {
  mode: Mode;
  pinned: boolean;
  features: Features;
  hotkeyHints: boolean;
  hotkeys?: Hotkeys;
  onHide: () => void;
  onPin: () => void;
  onDrag: () => void;
  onFeatureSettings: (id: FeatureId) => void;
  navOrder: Mode[];
  navHidden?: Mode[];
  updateAvailable?: boolean;
  children: ReactNode;
};

export function Shell({
  mode,
  pinned,
  features,
  hotkeyHints,
  hotkeys = {},
  onHide,
  onPin,
  onDrag,
  onFeatureSettings,
  navOrder,
  navHidden = [],
  updateAvailable = false,
  children,
}: Props) {
  const [time, setTime] = useState(() => formatTime(new Date()));
  const [toolMenu, setToolMenu] = useState(false);
  const navRef = useRef<HTMLElement>(null);
  const gear = gearTarget(mode, features);

  useEffect(() => {
    const id = window.setInterval(() => setTime(formatTime(new Date())), 15_000);
    return () => window.clearInterval(id);
  }, []);

  useEffect(() => {
    setToolMenu(false);
  }, [mode]);

  useEffect(() => {
    const active = navRef.current?.querySelector<HTMLElement>('[aria-current="page"]');
    if (!active) return;
    const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    active.scrollIntoView({
      inline: "nearest",
      block: "nearest",
      behavior: reduced ? "auto" : "smooth",
    });
  }, [mode, navOrder, navHidden, features]);

  return (
    <section className="lumen-shell fixed inset-0 overflow-hidden rounded-[18px] border-0 bg-panel motion-safe:animate-[rise_180ms_ease-out]">
      <div className="lumen-shell-inner absolute inset-0 flex min-h-0 flex-col overflow-hidden rounded-[inherit]">
        <header className="lumen-header flex items-center gap-3 px-4 pt-3.5 pb-2">
          <NavLink
            to={tabPath("home")}
            className="text-[13px] font-medium tracking-tight text-ink no-underline"
          >
            Lumen
          </NavLink>
          <div
            className={`min-w-0 flex-1 select-none flex items-center gap-3 ${pinned ? "cursor-grab" : "cursor-default"}`}
            onMouseDown={(event) => {
              if (!pinned || event.button !== 0) return;
              onDrag();
            }}
          >
            <span className="text-[12px] text-signal">{modeSubtitle(mode)}</span>
            <time className="ml-auto font-mono text-[11px] tabular-nums text-muted">{time}</time>
          </div>
          <div className="relative flex items-center gap-0.5">
            {gear ? (
              <button
                className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
                title={
                  gear.length === 1 ? `Настройки: ${featureLabel(gear[0])}` : "Настройки раздела"
                }
                aria-label={
                  gear.length === 1 ? `Настройки: ${featureLabel(gear[0])}` : "Настройки раздела"
                }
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
              <div className="lumen-menu absolute top-8 right-0 z-20 flex min-w-36 flex-col gap-0.5 rounded-xl border border-line bg-panel p-1 shadow-[0_12px_32px_rgba(0,0,0,0.35)]">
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
            <NavLink
              to={mode === "store" ? tabPath("home") : tabPath("store")}
              className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted no-underline hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
              title="Магазин расширений"
              aria-label="Магазин расширений"
              aria-pressed={mode === "store"}
            >
              <StoreIcon />
            </NavLink>
            <ReloadButton />
            <button
              className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
              title={pinned ? "Открепить" : "Закрепить"}
              aria-label={pinned ? "Открепить" : "Закрепить"}
              aria-pressed={pinned}
              onClick={onPin}
            >
              <PinIcon filled={pinned} />
            </button>
            <button
              className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
              title="Скрыть"
              aria-label="Скрыть"
              onClick={onHide}
            >
              <HideIcon />
            </button>
          </div>
        </header>
        <div
          className={
            mode === "chat"
              ? "flex min-h-0 flex-1 flex-col overflow-hidden px-[14px] pt-1 pb-3 [&>*]:min-h-0 [&>*]:flex-1"
              : "min-h-0 flex-1 overflow-auto px-2 pt-1 pb-3"
          }
        >
          {children}
        </div>
        <nav
          ref={navRef}
          className={`lumen-nav flex w-full min-w-0 items-stretch px-1.5${hotkeyHints ? " pb-1" : " pb-2.5"}`}
          onWheel={(event) => {
            const el = event.currentTarget;
            if (el.scrollWidth <= el.clientWidth) return;
            if (Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return;
            el.scrollLeft += event.deltaY;
          }}
        >
          {visibleNav(features, navOrder, navHidden).map((item) => (
            <NavButton
              key={item.id}
              id={item.id}
              label={item.label}
              dot={item.id === "settings" && updateAvailable}
            />
          ))}
        </nav>
        {hotkeyHints && (
          <footer className="lumen-footer flex items-center gap-2 border-t border-line px-4 py-2.5 text-[11px] text-faint">
            <HotkeyHint value={resolveHotkey(hotkeys, "panel.toggle")} label="скрыть" />
            {features.clipboard ? (
              <HotkeyHint
                value={resolveHotkey(hotkeys, "clipboard.open")}
                label="буфер"
                prefix="/"
              />
            ) : null}
            {features.audio ? (
              <HotkeyHint
                value={resolveHotkey(hotkeys, "audio.open")}
                label="аудио"
                prefix="/"
              />
            ) : null}
          </footer>
        )}
      </div>
    </section>
  );
}

function NavButton({ id, label, dot = false }: { id: Mode; label: string; dot?: boolean }) {
  return (
    <NavLink
      to={tabPath(id)}
      end
      className="lumen-nav-btn relative inline-flex h-9 min-w-10 flex-[1_0_2.5rem] cursor-pointer items-center justify-center rounded-[10px] border-0 bg-transparent p-0 text-muted no-underline [&_svg]:size-5 aria-[current=page]:bg-[color-mix(in_srgb,var(--color-signal)_34%,transparent)] aria-[current=page]:text-signal"
      title={label}
      aria-label={label}
    >
      <ModeIcon mode={id} />
      {dot ? (
        <span
          aria-hidden="true"
          className="absolute top-1.5 right-1.5 size-1.5 rounded-full bg-signal"
        />
      ) : null}
    </NavLink>
  );
}

function gearTarget(mode: Mode, features: Features): FeatureId[] | null {
  if (mode === "taskbar") return null;
  if (FEATURES.some((item) => item.id === mode)) return [mode as FeatureId];
  if (mode !== "tools") return null;
  const tools = (["timer", "units"] as const).filter((id) => features[id]);
  return tools.length > 0 ? [...tools] : null;
}

function modeSubtitle(mode: Mode) {
  if (mode === "home") return "рабочий слой";
  if (mode === "store") return "магазин";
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
        <span
          key={`${label}-${part}`}
          className="inline-flex min-w-4 items-center justify-center rounded-[5px] border border-line bg-gradient-to-b from-raised to-glyph px-[5px] py-px font-mono text-[10px] tracking-[0.04em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)]"
        >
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
