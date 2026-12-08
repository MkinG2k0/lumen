import { useEffect, useRef, useState } from "react";

import {
  applyAutostart,
  applyCloseOutside,
  applyHotkeyHints,
  applyRememberLastMode,
  applyWindowPlacement,
  applyWindowSize,
  useMainState,
} from "@entities/app";
import {
  MAX_WINDOW_MARGIN,
  MIN_WINDOW_MARGIN,
  WINDOW_MONITORS,
  WINDOW_POSITIONS,
  type WindowPosition,
} from "@shared/model/types";
import { ExpandIcon } from "@shared/ui";
import { rowButtonClass, SettingToggle, settingsCardClass, settingsInputClass } from "./controls";

const MIN_W = 420;
const MIN_H = 520;
const MAX_W = 1200;
const MAX_H = 1200;

const GRID_POSITIONS: {
  id: Exclude<WindowPosition, "cursor">;
  label: string;
  alignClass: string;
}[] = [
  { id: "top-left", label: "Сверху слева", alignClass: "items-start justify-start" },
  { id: "top-center", label: "Сверху по центру", alignClass: "items-start justify-center" },
  { id: "top-right", label: "Сверху справа", alignClass: "items-start justify-end" },
  { id: "center-left", label: "Слева по центру", alignClass: "items-center justify-start" },
  { id: "center", label: "По центру", alignClass: "items-center justify-center" },
  { id: "center-right", label: "Справа по центру", alignClass: "items-center justify-end" },
  { id: "bottom-left", label: "Снизу слева", alignClass: "items-end justify-start" },
  { id: "bottom-center", label: "Снизу по центру", alignClass: "items-end justify-center" },
  { id: "bottom-right", label: "Снизу справа", alignClass: "items-end justify-end" },
];

export function WindowSection({ run }: { run: (action: () => Promise<void>) => void }) {
  const state = useMainState();
  const [behaviorOpen, setBehaviorOpen] = useState(false);
  const [geometryOpen, setGeometryOpen] = useState(false);
  const [widthDraft, setWidthDraft] = useState(String(state.windowWidth));
  const [heightDraft, setHeightDraft] = useState(String(state.windowHeight));
  const [marginDraft, setMarginDraft] = useState(String(state.windowMargin));
  const sizeFocus = useRef<"w" | "h" | null>(null);
  const marginFocus = useRef(false);

  useEffect(() => {
    if (sizeFocus.current !== "w") setWidthDraft(String(state.windowWidth));
    if (sizeFocus.current !== "h") setHeightDraft(String(state.windowHeight));
  }, [state.windowWidth, state.windowHeight]);

  useEffect(() => {
    if (!marginFocus.current) setMarginDraft(String(state.windowMargin));
  }, [state.windowMargin]);

  const applySize = (widthText: string, heightText: string, clamp: boolean) => {
    const width = Number(widthText);
    const height = Number(heightText);
    if (!Number.isFinite(width) || !Number.isFinite(height)) {
      if (clamp) {
        setWidthDraft(String(state.windowWidth));
        setHeightDraft(String(state.windowHeight));
      }
      return;
    }
    const roundedW = Math.round(width);
    const roundedH = Math.round(height);
    const inRange =
      roundedW >= MIN_W && roundedW <= MAX_W && roundedH >= MIN_H && roundedH <= MAX_H;
    if (!inRange && !clamp) return;
    const nextW = Math.min(MAX_W, Math.max(MIN_W, roundedW));
    const nextH = Math.min(MAX_H, Math.max(MIN_H, roundedH));
    if (clamp) {
      setWidthDraft(String(nextW));
      setHeightDraft(String(nextH));
    }
    if (nextW === state.windowWidth && nextH === state.windowHeight) return;
    run(() => applyWindowSize(state, nextW, nextH));
  };

  const applyMargin = (text: string, clamp: boolean) => {
    const parsed = Number(text);
    if (!Number.isFinite(parsed)) {
      if (clamp) setMarginDraft(String(state.windowMargin));
      return;
    }
    const rounded = Math.round(parsed);
    const inRange = rounded >= MIN_WINDOW_MARGIN && rounded <= MAX_WINDOW_MARGIN;
    if (!inRange && !clamp) return;
    const nextMargin = Math.min(MAX_WINDOW_MARGIN, Math.max(MIN_WINDOW_MARGIN, rounded));
    if (clamp) setMarginDraft(String(nextMargin));
    if (nextMargin === state.windowMargin) return;
    run(() => applyWindowPlacement(state, { margin: nextMargin }));
  };

  const positionLabel =
    WINDOW_POSITIONS.find((item) => item.id === state.windowPosition)?.label ?? "Сверху по центру";
  const isCursor = state.windowPosition === "cursor";
  const marginDisabled = isCursor || state.windowPosition === "center";
  const enabledBehaviorCount = [
    state.autostart,
    state.closeOutside,
    state.rememberLastMode,
    state.hotkeyHints,
  ].filter(Boolean).length;

  return (
    <>
      <section className={`${settingsCardClass} !p-1.5`}>
        <button
          type="button"
          className={rowButtonClass}
          aria-expanded={behaviorOpen}
          onClick={() => setBehaviorOpen((open) => !open)}
        >
          <span className="shrink-0 text-[13px] tracking-tight text-ink">Поведение окна</span>
          <span className="flex min-w-0 items-center gap-2">
            <span className="truncate text-[11px] text-faint">{enabledBehaviorCount} / 4</span>
            <span className="inline-flex shrink-0">
              <ExpandIcon open={behaviorOpen} />
            </span>
          </span>
        </button>
        {behaviorOpen ? (
          <div className="mt-1 border-t border-line pt-1">
            <SettingToggle
              label="Автозапуск"
              hint="Стартует вместе с Windows и остаётся в трее, не открывая панель."
              on={state.autostart}
              onToggle={() => run(() => applyAutostart(state, !state.autostart))}
            />
            <SettingToggle
              label="Закрывать при клике вне области"
              hint="Окно прячется, если нажать мимо него. Буфер прячется и без этой настройки. Закреплённое остаётся на месте."
              on={state.closeOutside}
              onToggle={() => run(() => applyCloseOutside(state, !state.closeOutside))}
            />
            <SettingToggle
              label="Открывать последний раздел"
              hint="Alt+X и трей возвращают к тому экрану, где была панель. Выкл — всегда на Главной."
              on={state.rememberLastMode}
              onToggle={() => run(() => applyRememberLastMode(state, !state.rememberLastMode))}
            />
            <SettingToggle
              label="Подсказки горячих клавиш"
              hint="Строка внизу с текущими сочетаниями панели и буфера. Выключи, если уже помнишь."
              on={state.hotkeyHints}
              onToggle={() => run(() => applyHotkeyHints(state, !state.hotkeyHints))}
            />
          </div>
        ) : null}
      </section>

      <section className={`${settingsCardClass} !p-1.5`}>
        <button
          type="button"
          className={rowButtonClass}
          aria-expanded={geometryOpen}
          onClick={() => setGeometryOpen((open) => !open)}
        >
          <span className="shrink-0 text-[13px] tracking-tight text-ink">
            Размер и положение окна
          </span>
          <span className="flex min-w-0 items-center gap-2">
            <span className="truncate text-[11px] text-faint">
              {state.windowWidth}×{state.windowHeight} · {positionLabel}
            </span>
            <span className="inline-flex shrink-0">
              <ExpandIcon open={geometryOpen} />
            </span>
          </span>
        </button>

        {geometryOpen ? (
          <div className="flex flex-col gap-3 px-2.5 pt-1 pb-2.5">
            <div>
              <span className="block text-[13px] tracking-tight text-ink">Размер</span>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                Ширина и высота меняются сразу.
              </span>
              <div className="mt-3 flex items-center gap-3">
                <label className="flex min-w-0 flex-1 flex-col gap-1">
                  <span className="font-mono text-[11px] text-muted">ширина</span>
                  <input
                    className={settingsInputClass}
                    type="number"
                    inputMode="numeric"
                    min={MIN_W}
                    max={MAX_W}
                    step={10}
                    value={widthDraft}
                    onFocus={() => {
                      sizeFocus.current = "w";
                    }}
                    onChange={(event) => {
                      const value = event.target.value;
                      setWidthDraft(value);
                      applySize(value, heightDraft, false);
                    }}
                    onBlur={(event) => {
                      sizeFocus.current = null;
                      applySize(event.currentTarget.value, heightDraft, true);
                    }}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") event.currentTarget.blur();
                    }}
                  />
                </label>
                <label className="flex min-w-0 flex-1 flex-col gap-1">
                  <span className="font-mono text-[11px] text-muted">высота</span>
                  <input
                    className={settingsInputClass}
                    type="number"
                    inputMode="numeric"
                    min={MIN_H}
                    max={MAX_H}
                    step={10}
                    value={heightDraft}
                    onFocus={() => {
                      sizeFocus.current = "h";
                    }}
                    onChange={(event) => {
                      const value = event.target.value;
                      setHeightDraft(value);
                      applySize(widthDraft, value, false);
                    }}
                    onBlur={(event) => {
                      sizeFocus.current = null;
                      applySize(widthDraft, event.currentTarget.value, true);
                    }}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") event.currentTarget.blur();
                    }}
                  />
                </label>
              </div>
            </div>

            <div className="border-t border-line pt-3">
              <div className="flex items-baseline justify-between gap-3">
                <span className="text-[13px] tracking-tight text-ink">Положение</span>
                <span className="text-[11px] text-faint">{positionLabel}</span>
              </div>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                Куда Alt+X ставит окно без закрепа. Меняется сразу; для своей точки — закрепи.
              </span>
              {state.pinned ? (
                <span className="mt-1.5 block text-[11px] text-muted">
                  Окно закреплено — положение применится после открепа.
                </span>
              ) : null}

              <div className="mt-3 rounded-xl border border-line bg-panel/70 p-2">
                <div className="grid grid-cols-3 gap-1.5">
                  {GRID_POSITIONS.map((item) => {
                    const active = state.windowPosition === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        aria-pressed={active}
                        aria-label={item.label}
                        title={item.label}
                        className={`flex h-10 rounded-lg border p-1.5 transition-[border-color,background-color] duration-150 ${item.alignClass} ${
                          active
                            ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,var(--color-surface))]"
                            : "border-line bg-surface enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))]"
                        }`}
                        onClick={() => {
                          if (state.windowPosition === item.id) return;
                          run(() => applyWindowPlacement(state, { position: item.id }));
                        }}
                      >
                        <span
                          className={`block h-4 w-3 rounded-[3px] transition-colors duration-150 ${
                            active ? "bg-signal" : "bg-muted/35"
                          }`}
                        />
                      </button>
                    );
                  })}
                </div>
              </div>

              <button
                type="button"
                aria-pressed={isCursor}
                className={`mt-2 flex w-full items-center justify-between gap-2 rounded-xl border px-3 py-2 text-left transition-[border-color,background-color] duration-150 ${
                  isCursor
                    ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,var(--color-surface))]"
                    : "border-line bg-surface enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))]"
                }`}
                onClick={() => {
                  if (isCursor) return;
                  run(() => applyWindowPlacement(state, { position: "cursor" }));
                }}
              >
                <span className="text-[12px] text-ink">У курсора</span>
                <span className="text-[11px] text-faint">центр окна под мышью</span>
              </button>

              <div className="mt-3 flex items-end gap-3">
                <div className="flex min-w-0 flex-1 flex-col gap-1">
                  <span className="font-mono text-[11px] text-muted">монитор</span>
                  <div className="grid grid-cols-2 gap-1 rounded-xl border border-line bg-surface p-1">
                    {WINDOW_MONITORS.map((item) => {
                      const active = state.windowMonitor === item.id;
                      return (
                        <button
                          key={item.id}
                          type="button"
                          disabled={isCursor}
                          aria-pressed={active}
                          className={`rounded-lg border px-2.5 py-1.5 text-[12px] transition-[border-color,background-color,color] duration-150 ${
                            active
                              ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-ink"
                              : "border-transparent bg-transparent text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                          }`}
                          onClick={() => {
                            if (state.windowMonitor === item.id) return;
                            run(() => applyWindowPlacement(state, { monitor: item.id }));
                          }}
                        >
                          {item.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <label className="flex w-[120px] shrink-0 flex-col gap-1">
                  <span className="font-mono text-[11px] text-muted">отступ, px</span>
                  <input
                    className={settingsInputClass}
                    type="number"
                    inputMode="numeric"
                    min={MIN_WINDOW_MARGIN}
                    max={MAX_WINDOW_MARGIN}
                    step={4}
                    disabled={marginDisabled}
                    value={marginDraft}
                    onFocus={() => {
                      marginFocus.current = true;
                    }}
                    onChange={(event) => {
                      const value = event.target.value;
                      setMarginDraft(value);
                      applyMargin(value, false);
                    }}
                    onBlur={(event) => {
                      marginFocus.current = false;
                      applyMargin(event.currentTarget.value, true);
                    }}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") event.currentTarget.blur();
                    }}
                  />
                </label>
              </div>
            </div>
          </div>
        ) : null}
      </section>
    </>
  );
}
