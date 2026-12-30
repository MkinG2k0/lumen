import { useEffect, useRef, useState } from "react";

import { ColorPickerButton } from "./color-picker";
import type { DockEdge, ToolsPlace } from "./model";

const EDGES: { id: DockEdge; label: string }[] = [
  { id: "bottom", label: "Снизу" },
  { id: "top", label: "Сверху" },
  { id: "left", label: "Слева" },
  { id: "right", label: "Справа" },
];

const PLACES: { id: ToolsPlace; label: string }[] = [
  { id: "right", label: "Справа" },
  { id: "left", label: "Слева" },
  { id: "above", label: "Сверху" },
  { id: "below", label: "Снизу" },
];

export function PlacePick({
  value,
  onChange,
}: {
  value: ToolsPlace;
  onChange: (place: ToolsPlace) => void;
}) {
  return (
    <div className="grid gap-1.5 px-2.5 py-1.5 min-[400px]:grid-cols-[128px_1fr] min-[400px]:items-center">
      <span className="text-[12px] text-ink">Значки рядом с приложениями</span>
      <div className="flex flex-wrap gap-1">
        {PLACES.map((place) => (
          <Pick
            key={place.id}
            pressed={value === place.id}
            label={place.label}
            onClick={() => onChange(place.id)}
          />
        ))}
      </div>
    </div>
  );
}

export function EdgePick({
  label,
  value,
  onChange,
}: {
  label: string;
  value: DockEdge;
  onChange: (edge: DockEdge) => void;
}) {
  return (
    <div className="grid gap-1.5 px-2.5 py-1.5 min-[400px]:grid-cols-[128px_1fr] min-[400px]:items-center">
      <span className="text-[12px] text-ink">{label}</span>
      <div className="flex flex-wrap gap-1">
        {EDGES.map((edge) => (
          <Pick
            key={edge.id}
            pressed={value === edge.id}
            label={edge.label}
            onClick={() => onChange(edge.id)}
          />
        ))}
      </div>
    </div>
  );
}

export const dockCardClass =
  "rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-1.5";

export const dockPrimaryButtonClass =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

export function statusBadgeClass(on: boolean) {
  return `inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 transition-colors duration-150 ${
    on
      ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal"
      : "bg-[var(--color-hover)] text-muted"
  }`;
}

export function ToggleRow({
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
    <section className={dockCardClass}>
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
        <span className={statusBadgeClass(pressed)}>{pressed ? "вкл" : "выкл"}</span>
      </button>
    </section>
  );
}

export function Flag({
  label,
  on,
  onToggle,
}: {
  label: string;
  on: boolean;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-1.5 text-left text-[12px] text-ink transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
      aria-pressed={on}
      onClick={onToggle}
    >
      <span>{label}</span>
      <span className={statusBadgeClass(on)}>{on ? "вкл" : "выкл"}</span>
    </button>
  );
}

export function ColorField({
  label,
  value,
  onChange,
  opacity,
  onOpacityChange,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  opacity?: number;
  onOpacityChange?: (opacity: number) => void;
}) {
  return (
    <ColorPickerButton
      label={label}
      value={value}
      onChange={onChange}
      opacity={opacity}
      onOpacityChange={onOpacityChange}
    />
  );
}

export function Slider({
  label,
  value,
  min,
  max,
  suffix = "",
  onChange,
  onAdjustStart,
  onAdjustEnd,
  onDraftValue,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  suffix?: string;
  onChange: (value: number) => void;
  onAdjustStart?: () => void;
  onAdjustEnd?: () => void;
  onDraftValue?: (value: number) => void;
}) {
  const [draft, setDraft] = useState(String(value));
  const pointerCleanupRef = useRef<(() => void) | null>(null);
  useEffect(() => setDraft(String(value)), [value]);
  useEffect(() => () => pointerCleanupRef.current?.(), []);

  const commit = () => {
    const raw = draft.trim();
    const next = raw === "" ? Number.NaN : Number(raw);
    if (!Number.isFinite(next)) {
      setDraft(String(value));
      return;
    }
    const rounded = Math.max(0, Math.round(next));
    setDraft(String(rounded));
    if (rounded !== value) onChange(rounded);
  };

  const handleRangePointerDown = () => {
    pointerCleanupRef.current?.();
    onAdjustStart?.();
    const finish = () => {
      window.removeEventListener("pointerup", finish);
      window.removeEventListener("pointercancel", finish);
      pointerCleanupRef.current = null;
      onAdjustEnd?.();
    };
    window.addEventListener("pointerup", finish);
    window.addEventListener("pointercancel", finish);
    pointerCleanupRef.current = () => {
      window.removeEventListener("pointerup", finish);
      window.removeEventListener("pointercancel", finish);
    };
  };

  const sliderVal = Math.min(max, Math.max(min, value));
  const fill = max === min ? 0 : ((sliderVal - min) / (max - min)) * 100;

  return (
    <label className="flex items-center gap-2 px-2.5 py-1">
      <span className="w-[148px] shrink-0 text-[12px] text-ink">{label}</span>
      <input
        type="range"
        className="min-w-0 flex-1"
        min={min}
        max={max}
        value={sliderVal}
        aria-label={label}
        style={{ "--fill": `${fill}%` }}
        onPointerDown={handleRangePointerDown}
        onChange={(event) => {
          const next = Number(event.target.value);
          onChange(next);
          onDraftValue?.(next);
        }}
      />
      <input
        type="number"
        inputMode="numeric"
        min={0}
        value={draft}
        aria-label={`${label}: значение`}
        className="w-14 shrink-0 rounded-md border border-line bg-transparent px-1 py-0.5 text-right font-mono text-[11px] text-ink outline-none focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
        onFocus={() => onAdjustStart?.()}
        onChange={(event) => {
          const raw = event.target.value;
          setDraft(raw);
          const trimmed = raw.trim();
          if (trimmed === "") return;
          const next = Number(trimmed);
          if (Number.isFinite(next) && next >= 0) {
            onDraftValue?.(Math.round(next));
          }
        }}
        onBlur={() => {
          commit();
          onAdjustEnd?.();
        }}
        onWheel={(event) => event.currentTarget.blur()}
        onKeyDown={(event) => {
          if (event.key === "Enter") event.currentTarget.blur();
        }}
      />
      {suffix ? <span className="w-6 shrink-0 text-[11px] text-muted">{suffix}</span> : null}
    </label>
  );
}

export function Pick({
  pressed,
  label,
  onClick,
}: {
  pressed: boolean;
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className={`rounded-full border-0 px-2.5 py-0.5 text-[11px] transition-[background-color,color] duration-150 ${
        pressed
          ? "bg-[color-mix(in_srgb,var(--color-signal)_18%,transparent)] text-signal"
          : "bg-[var(--color-hover)] text-muted hover:text-ink"
      }`}
      aria-pressed={pressed}
      onClick={onClick}
    >
      {label}
    </button>
  );
}
