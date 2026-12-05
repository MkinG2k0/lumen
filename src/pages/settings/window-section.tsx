import { useEffect, useRef, useState } from "react";

import {
  applyAutostart,
  applyCloseOutside,
  applyHotkeyHints,
  applyRememberLastMode,
  applyWindowSize,
  useMainState,
} from "@entities/app";
import { SettingToggle, settingsCardClass, settingsInputClass } from "./controls";

const MIN_W = 420;
const MIN_H = 520;
const MAX_W = 1200;
const MAX_H = 1200;

export function WindowSection({ run }: { run: (action: () => Promise<void>) => void }) {
  const state = useMainState();
  const [widthDraft, setWidthDraft] = useState(String(state.windowWidth));
  const [heightDraft, setHeightDraft] = useState(String(state.windowHeight));
  const sizeFocus = useRef<"w" | "h" | null>(null);

  useEffect(() => {
    if (sizeFocus.current !== "w") setWidthDraft(String(state.windowWidth));
    if (sizeFocus.current !== "h") setHeightDraft(String(state.windowHeight));
  }, [state.windowWidth, state.windowHeight]);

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

  return (
    <>
      <section className={`${settingsCardClass} !p-1.5`}>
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
      </section>

      <section className={settingsCardClass}>
        <span className="block text-[13px] tracking-tight text-ink">Размер окна</span>
        <span className="mt-1 block text-[12px] leading-relaxed text-faint">
          Ширина и высота меняются сразу. Без закрепа Alt+X ставит окно по центру монитора
          курсора; для своей точки — закрепи.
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
      </section>
    </>
  );
}
