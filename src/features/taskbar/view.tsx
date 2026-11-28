import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";

import { api, desktop } from "../../api";
import { DockBar } from "./bar";
import {
  SAMPLE_DOCK,
  clampDock,
  type DockPrefs,
  type DockSnapshot,
} from "./model";

export function TaskbarView({
  shown,
  busy,
  onShown,
  menu,
  menuBusy,
  onMenu,
  dock,
  onDock,
}: {
  shown: boolean;
  busy: boolean;
  onShown: (value: boolean) => void;
  menu: boolean;
  menuBusy: boolean;
  onMenu: (value: boolean) => void;
  dock: DockPrefs;
  onDock: (value: DockPrefs) => void;
}) {
  const [snap, setSnap] = useState<DockSnapshot>(SAMPLE_DOCK);
  const [hidden, setHidden] = useState(false);
  const locked = shown;

  useEffect(() => {
    if (!desktop()) return;
    let stop = false;
    const tick = () => {
      void api.dockSnapshot().then((next) => {
        if (!stop) setSnap(next);
      });
    };
    tick();
    const id = window.setInterval(tick, 900);
    return () => {
      stop = true;
      window.clearInterval(id);
    };
  }, []);

  const set = (patch: Partial<DockPrefs>) => onDock(clampDock({ ...dock, ...patch }));

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <ToggleRow
        pressed={shown}
        busy={busy}
        title="Панель задач Windows"
        detail="Включить — системная панель на месте. Выключить — она прячется, и снизу по центру встаёт свой тулбар. При выходе Windows-панель возвращается."
        onToggle={() => onShown(!shown)}
      />
      <ToggleRow
        pressed={menu}
        busy={menuBusy}
        title="Меню «Пуск»"
        detail="Выключить — клавиша Win не открывает меню, и когда Lumen только в трее. Кнопка Пуск на своём тулбаре по-прежнему открывает меню. Сочетания Win+клавиша остаются."
        onToggle={() => onMenu(!menu)}
      />

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-1.5">
        <FitPreview>
          <DockBar
            prefs={dock}
            snapshot={snap}
            interactive={false}
            showHidden={hidden || dock.trayHidden}
          />
        </FitPreview>
        <p className="px-2.5 pt-2 text-[12px] leading-relaxed text-faint">
          {locked
            ? "Свой тулбар появится на нижнем крае по центру, когда панель Windows выключена."
            : "Тулбар на нижнем крае, по центру. Показывает открытые окна, трей, язык, сеть, звук и часы. Календарь и панели сети со звуком пока не открываются."}
        </p>
        <fieldset disabled={locked} className="m-0 min-w-0 border-0 p-0 disabled:opacity-45">
          <Flag label="Свой тулбар" on={dock.enabled} onToggle={() => set({ enabled: !dock.enabled })} />
          <p className="px-2.5 pt-1 text-[11px] text-faint">Форма</p>
          <Slider label="Высота" value={dock.height} min={40} max={72} onChange={(height) => set({ height })} />
          <Slider label="Иконки" value={dock.icon} min={16} max={32} onChange={(icon) => set({ icon })} />
          <Slider label="Скругление" value={dock.radius} min={0} max={36} onChange={(radius) => set({ radius })} />
          <Slider label="Плотность" value={dock.opacity} min={40} max={100} suffix="%" onChange={(opacity) => set({ opacity })} />
          <Slider label="Отступ снизу" value={dock.margin} min={0} max={32} onChange={(margin) => set({ margin })} />
          <Slider label="Промежуток" value={dock.gap} min={0} max={16} onChange={(gap) => set({ gap })} />
          <Slider label="Длина подписи" value={dock.labelLen} min={4} max={36} onChange={(labelLen) => set({ labelLen })} />
          <Flag label="Размытие фона" on={dock.blur} onToggle={() => set({ blur: !dock.blur })} />
          <p className="px-2.5 pt-2 text-[11px] text-faint">Что показывать</p>
          <Flag label="Кнопка Пуск" on={dock.start} onToggle={() => set({ start: !dock.start })} />
          <Flag label="Подпись активного окна" on={dock.label} onToggle={() => set({ label: !dock.label })} />
          <Flag label="Дата" on={dock.date} onToggle={() => set({ date: !dock.date })} />
          <Flag label="Секунды" on={dock.seconds} onToggle={() => set({ seconds: !dock.seconds })} />
          <Flag label="Всегда 24 часа" on={dock.hour24} onToggle={() => set({ hour24: !dock.hour24 })} />
          <Flag label="Язык" on={dock.lang} onToggle={() => set({ lang: !dock.lang })} />
          <Flag label="Сеть" on={dock.network} onToggle={() => set({ network: !dock.network })} />
          <Flag label="Звук" on={dock.volume} onToggle={() => set({ volume: !dock.volume })} />
          <Flag label="Иконки трея" on={dock.tray} onToggle={() => set({ tray: !dock.tray })} />
          <Flag label="Скрытые иконки трея" on={dock.trayHidden} onToggle={() => set({ trayHidden: !dock.trayHidden })} />
          <p className="px-2.5 pt-2 text-[11px] text-faint">Поведение</p>
          <Flag
            label="Клик по активному сворачивает"
            on={dock.minimizeActive}
            onToggle={() => set({ minimizeActive: !dock.minimizeActive })}
          />
          <Flag
            label="Поверх полноэкранных"
            on={dock.overFullscreen}
            onToggle={() => set({ overFullscreen: !dock.overFullscreen })}
          />
          <div className="flex items-center gap-2 px-2.5 py-1.5">
            <span className="w-[148px] shrink-0 text-[12px] text-ink">Монитор</span>
            <div className="flex gap-1">
              <Pick pressed={dock.monitor === "primary"} label="Основной" onClick={() => set({ monitor: "primary" })} />
              <Pick pressed={dock.monitor === "cursor"} label="Под курсором" onClick={() => set({ monitor: "cursor" })} />
            </div>
          </div>
          <Flag
            label="Цвет полоски из Windows"
            on={dock.accentSystem}
            onToggle={() => set({ accentSystem: !dock.accentSystem })}
          />
          <label className="flex items-center gap-3 px-2.5 py-1.5">
            <span className="w-[148px] shrink-0 text-[12px] text-ink">Свой цвет</span>
            <input
              type="color"
              value={dock.accent}
              disabled={dock.accentSystem}
              aria-label="Свой цвет полоски"
              className="h-6 w-8 cursor-pointer border-0 bg-transparent p-0"
              onChange={(event) => set({ accent: event.target.value })}
            />
            <span className="font-mono text-[11px] text-muted">{dock.accent}</span>
          </label>
        </fieldset>
        {locked ? null : (
          <button
            type="button"
            className="mx-2.5 mb-1 mt-1 text-[11px] text-faint"
            onClick={() => setHidden((open) => !open)}
          >
            {hidden ? "В превью спрятать лишние значки" : "В превью показать скрытые значки"}
          </button>
        )}
      </section>
    </div>
  );
}

function FitPreview({ children }: { children: ReactNode }) {
  const host = useRef<HTMLDivElement>(null);
  const inner = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState({ scale: 1, height: 52 });

  useLayoutEffect(() => {
    const hostEl = host.current;
    const innerEl = inner.current;
    if (!hostEl || !innerEl) return;
    const measure = () => {
      const available = hostEl.clientWidth;
      const natural = innerEl.scrollWidth;
      const height = innerEl.offsetHeight;
      const scale = natural > 0 && available > 0 ? Math.min(1, available / natural) : 1;
      const nextHeight = Math.ceil(height * scale);
      setFit((prev) =>
        Math.abs(prev.scale - scale) < 0.01 && prev.height === nextHeight
          ? prev
          : { scale, height: nextHeight },
      );
    };
    measure();
    const obs = new ResizeObserver(measure);
    obs.observe(hostEl);
    obs.observe(innerEl);
    return () => obs.disconnect();
  }, []);

  return (
    <div className="w-full overflow-hidden rounded-[12px] bg-black px-3 py-4">
      <div ref={host} className="w-full overflow-hidden">
        <div style={{ height: fit.height }}>
          <div
            ref={inner}
            className="w-max"
            style={{ transform: `scale(${fit.scale})`, transformOrigin: "left top" }}
          >
            {children}
          </div>
        </div>
      </div>
    </div>
  );
}

function ToggleRow({
  pressed,
  busy,
  title,
  detail,
  onToggle,
}: {
  pressed: boolean;
  busy: boolean;
  title: string;
  detail: string;
  onToggle: () => void;
}) {
  return (
    <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-1.5">
      <button
        type="button"
        className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)] disabled:cursor-default"
        aria-pressed={pressed}
        disabled={busy}
        onClick={onToggle}
      >
        <span className="min-w-0">
          <span className="block text-[13px] text-ink">{title}</span>
          <span className="mt-1 block text-[12px] leading-relaxed text-faint">{detail}</span>
        </span>
        <span
          className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${pressed ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}
        >
          {pressed ? "вкл" : "выкл"}
        </span>
      </button>
    </section>
  );
}

function Flag({ label, on, onToggle }: { label: string; on: boolean; onToggle: () => void }) {
  return (
    <button
      type="button"
      className="flex w-full items-center justify-between gap-3 border-0 bg-transparent px-2.5 py-1.5 text-left text-[12px] text-ink enabled:hover:bg-[var(--color-hover)]"
      aria-pressed={on}
      onClick={onToggle}
    >
      <span>{label}</span>
      <span className={on ? "text-signal" : "text-muted"}>{on ? "вкл" : "выкл"}</span>
    </button>
  );
}

function Slider({
  label,
  value,
  min,
  max,
  suffix = "",
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  suffix?: string;
  onChange: (value: number) => void;
}) {
  return (
    <label className="flex items-center gap-3 px-2.5 py-1">
      <span className="w-[148px] shrink-0 text-[12px] text-ink">{label}</span>
      <input
        type="range"
        className="dock-range min-w-0 flex-1"
        min={min}
        max={max}
        value={value}
        aria-label={label}
        onChange={(event) => onChange(Number(event.target.value))}
      />
      <span className="w-10 text-right font-mono text-[11px] text-muted">
        {value}
        {suffix}
      </span>
    </label>
  );
}

function Pick({ pressed, label, onClick }: { pressed: boolean; label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      className={`rounded-full border-0 px-2 py-0.5 text-[11px] ${pressed ? "bg-[color-mix(in_srgb,var(--color-signal)_18%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}
      aria-pressed={pressed}
      onClick={onClick}
    >
      {label}
    </button>
  );
}
