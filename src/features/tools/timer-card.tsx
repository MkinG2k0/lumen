import { useState } from "react";

import { clock } from "@shared/lib/format";
import type { TimerState } from "@shared/model/types";

const PRESETS = [5, 15, 25, 45] as const;

const ghostButton =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink";

const solidButton =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

const fieldClass =
  "rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

export function TimerCard({
  timer,
  onTimer,
}: {
  timer: TimerState;
  onTimer: (next: TimerState) => void;
}) {
  const [customMinutes, setCustomMinutes] = useState("");
  const [customError, setCustomError] = useState("");
  const progress =
    timer.total > 0
      ? Math.max(0, Math.min(100, ((timer.total - timer.remaining) / timer.total) * 100))
      : 0;

  const applyMinutes = (minutes: number) => {
    if (timer.running) return;
    const seconds = minutes * 60;
    setCustomError("");
    onTimer({
      ...timer,
      running: false,
      endsAt: null,
      remaining: seconds,
      total: seconds,
      label: `${minutes} мин`,
    });
  };

  const applyCustom = () => {
    if (timer.running) return;
    const raw = customMinutes.trim();
    const minutes = Number(raw);
    if (!/^\d{1,3}$/.test(raw) || minutes < 1 || minutes > 180) {
      setCustomError("От 1 до 180 минут");
      return;
    }
    applyMinutes(minutes);
  };

  return (
    <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
      <div className="flex items-baseline justify-between gap-3 px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted !px-0">
        <span>таймер</span>
        <span className="text-faint">{timer.label}</span>
      </div>
      <p className="m-0 font-mono text-[48px] font-[420] leading-[0.92] tracking-[-0.05em] text-ink tabular-nums">
        {clock(timer.remaining)}
      </p>
      <div className="meter mt-3">
        <i style={{ width: `${progress}%` }} />
      </div>
      <div className="mt-3 flex flex-wrap gap-2">
        {PRESETS.map((minutes) => (
          <button
            key={minutes}
            className={`${ghostButton} aria-pressed:bg-raised aria-pressed:text-ink`}
            aria-pressed={timer.total === minutes * 60}
            disabled={timer.running}
            onClick={() => applyMinutes(minutes)}
          >
            {minutes} мин
          </button>
        ))}
      </div>
      <div className="mt-3 flex items-center gap-2">
        <input
          className={`${fieldClass} w-24 disabled:opacity-[0.45]`}
          inputMode="numeric"
          min={1}
          max={180}
          placeholder="1–180"
          value={customMinutes}
          disabled={timer.running}
          onChange={(event) => {
            setCustomMinutes(event.target.value);
            setCustomError("");
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") applyCustom();
          }}
        />
        <button className={ghostButton} disabled={timer.running} onClick={applyCustom}>
          Задать
        </button>
      </div>
      {customError && <p className="mt-2 text-[12px] text-muted">{customError}</p>}
      <div className="mt-3 flex gap-2">
        <button
          className={solidButton}
          onClick={() => {
            if (timer.running) {
              onTimer({ ...timer, running: false, endsAt: null });
              return;
            }
            onTimer({
              ...timer,
              running: true,
              endsAt: Date.now() + timer.remaining * 1000,
            });
          }}
        >
          {timer.running ? "Пауза" : "Старт"}
        </button>
        <button
          className={ghostButton}
          onClick={() => onTimer({ ...timer, running: false, endsAt: null, remaining: timer.total })}
        >
          Сброс
        </button>
      </div>
    </section>
  );
}
