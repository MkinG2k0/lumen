import { useState } from "react";

import { formatHotkey, hotkeyFromKeyboardEvent } from "@shared/lib/hotkeys";

export const settingsCardClass =
  "lumen-card rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3";

export const settingsInputClass =
  "lumen-input w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

export const primaryButtonClass =
  "lumen-btn inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

export const ghostButtonClass =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink";

export const rowButtonClass =
  "flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-3 py-2.5 text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]";

export const cardButtonClass =
  "lumen-card flex w-full items-center justify-between gap-3 rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] px-3.5 py-3 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-hover)]";

export function statusBadgeClass(on: boolean) {
  return `inline-flex items-center rounded-full px-2 py-0.5 text-[10px] tracking-[0.01em] shrink-0 ${
    on
      ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal"
      : "bg-[var(--color-hover)] text-muted"
  }`;
}

export function SettingToggle({
  label,
  hint,
  on,
  onToggle,
}: {
  label: string;
  hint: string;
  on: boolean;
  onToggle: () => void;
}) {
  return (
    <button type="button" className={rowButtonClass} aria-pressed={on} onClick={onToggle}>
      <span className="min-w-0">
        <span className="block text-[13px] text-ink">{label}</span>
        <span className="mt-1 block text-[12px] leading-relaxed text-faint">{hint}</span>
      </span>
      <span className={statusBadgeClass(on)}>{on ? "вкл" : "выкл"}</span>
    </button>
  );
}

export function ColorField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <label className="flex cursor-pointer items-center gap-2 rounded-xl border border-line bg-surface px-2 py-1.5 transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:bg-[var(--color-hover)] focus-within:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]">
      <span
        className="relative size-8 shrink-0 overflow-hidden rounded-md border border-line"
        style={{ backgroundColor: value }}
      >
        <input
          className="absolute inset-0 size-full cursor-pointer opacity-0"
          type="color"
          value={value}
          onChange={(event) => onChange(event.target.value)}
          aria-label={label}
        />
      </span>
      <span className="min-w-0 flex-1 text-[11px] text-muted">{label}</span>
    </label>
  );
}

export function HotkeyField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  const [listening, setListening] = useState(false);

  return (
    <div className="flex items-center justify-between gap-2.5">
      <span className="min-w-0 text-[12px] text-ink">{label}</span>
      <div className="flex items-center gap-1">
        <button
          type="button"
          className={`min-w-[132px] rounded-lg border bg-surface px-2.5 py-1.5 text-center font-mono text-[11px] ${listening ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] text-muted" : "border-line text-ink"}`}
          aria-pressed={listening}
          onBlur={() => setListening(false)}
          onClick={() => setListening(true)}
          onKeyDown={(event) => {
            if (!listening) return;
            event.preventDefault();
            event.stopPropagation();
            if (event.key === "Escape") {
              setListening(false);
              return;
            }
            if (event.key === "Backspace" || event.key === "Delete") {
              onChange("");
              setListening(false);
              return;
            }
            const next = hotkeyFromKeyboardEvent(event.nativeEvent);
            if (!next) return;
            onChange(next);
            setListening(false);
          }}
          onKeyUp={(event) => {
            if (!listening) return;
            if (event.code !== "PrintScreen" && event.key !== "PrintScreen") return;
            event.preventDefault();
            event.stopPropagation();
            const next = hotkeyFromKeyboardEvent(event.nativeEvent);
            if (!next) return;
            onChange(next);
            setListening(false);
          }}
        >
          {listening ? "нажми сочетание…" : value ? formatHotkey(value) : "не задано"}
        </button>
        {value ? (
          <button
            type="button"
            className={`${ghostButtonClass} !px-2 !py-1 !text-[11px]`}
            title="Сбросить"
            onClick={() => onChange("")}
          >
            ×
          </button>
        ) : null}
      </div>
    </div>
  );
}
