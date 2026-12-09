import { HotkeyField, ghostButtonClass, primaryButtonClass } from "@pages/settings/controls";
import type { ActionSpec } from "@shared/model/peripherals";
import {
  ACTION_OPTIONS,
  GESTURE_PRESETS,
  MAX_GESTURE_THRESHOLD,
  MIN_GESTURE_THRESHOLD,
  actionToOptionId,
  gestureDistanceMm,
  optionIdToAction,
  type GestureSpec,
} from "./mouse-catalog";

const GROUP_ORDER = [
  "Базовые",
  "Навигация и вкладки",
  "Медиа и звук",
  "Окна и система",
  "Правка",
  "Lumen",
  "DPI",
];

const SELECT_CLASS =
  "w-full rounded-xl border border-line bg-surface px-2.5 py-2 text-[12px] text-ink outline-none transition-[border-color] duration-150 focus:border-[color-mix(in_srgb,var(--color-ink)_24%,var(--color-line))]";

export function ActionPicker({
  value,
  onChange,
  allowGesture = false,
  compact = false,
}: {
  value: ActionSpec;
  onChange: (next: ActionSpec) => void;
  allowGesture?: boolean;
  compact?: boolean;
}) {
  const selectedId = actionToOptionId(value);
  const showHotkey = selectedId === "hotkey:custom" && value.kind === "hotkey";

  return (
    <div className="flex flex-col gap-2">
      <select
        className={compact ? `${SELECT_CLASS} !py-1.5` : SELECT_CLASS}
        value={selectedId}
        onChange={(event) => onChange(optionIdToAction(event.target.value, value))}
      >
        {GROUP_ORDER.map((group) => {
          const items = ACTION_OPTIONS.filter((o) => o.group === group);
          if (items.length === 0) return null;
          return (
            <optgroup key={group} label={group}>
              {items.map((opt) => (
                <option key={opt.id} value={opt.id}>
                  {opt.label}
                </option>
              ))}
            </optgroup>
          );
        })}
        <optgroup label="Особые">
          {allowGesture && <option value="gesture">Жесты (4 направления + нажатие)</option>}
          <option value="hotkey:custom">Свой хоткей…</option>
        </optgroup>
      </select>

      {showHotkey && (
        <div className="rounded-xl border border-line bg-[color-mix(in_srgb,var(--color-void)_45%,var(--color-surface))] px-2.5 py-2">
          <HotkeyField
            label="Сочетание клавиш"
            value={value.keys}
            onChange={(keys) => onChange({ kind: "hotkey", keys })}
          />
        </div>
      )}
    </div>
  );
}

const GESTURE_SLOTS: { key: "click" | "left" | "right" | "up" | "down"; icon: string; label: string }[] = [
  { key: "click", icon: "●", label: "Нажатие" },
  { key: "left", icon: "←", label: "Влево" },
  { key: "right", icon: "→", label: "Вправо" },
  { key: "up", icon: "↑", label: "Вверх" },
  { key: "down", icon: "↓", label: "Вниз" },
];

export function GestureConstructor({
  value,
  dpi,
  hasHaptics,
  onChange,
}: {
  value: GestureSpec;
  dpi: number;
  hasHaptics: boolean;
  onChange: (next: GestureSpec) => void;
}) {
  const fillPct = ((value.threshold - MIN_GESTURE_THRESHOLD) / (MAX_GESTURE_THRESHOLD - MIN_GESTURE_THRESHOLD)) * 100;

  return (
    <div className="mt-1 flex flex-col gap-3 rounded-xl border border-line bg-[color-mix(in_srgb,var(--color-void)_55%,var(--color-surface))] p-2.5">
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2 text-[12px]">
          <span className="font-medium text-ink">Длина жеста</span>
          <span className="font-mono text-[11px] text-signal">
            {value.threshold} · ~{gestureDistanceMm(value.threshold, dpi)}
          </span>
        </div>
        <input
          type="range"
          className="w-full"
          min={MIN_GESTURE_THRESHOLD}
          max={MAX_GESTURE_THRESHOLD}
          step={10}
          value={value.threshold}
          style={{ "--fill": `${Math.max(0, Math.min(100, fillPct))}%` } as React.CSSProperties}
          onChange={(event) => onChange({ ...value, threshold: Number(event.target.value) })}
        />
        <div className="flex items-center justify-between text-[10px] text-faint">
          <span>Короткий (чувствительный)</span>
          <span>Длинный (защита от случайных)</span>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          className={value.continuous ? primaryButtonClass : ghostButtonClass}
          onClick={() => onChange({ ...value, continuous: !value.continuous })}
        >
          {value.continuous ? "Срабатывать сразу" : "При отпускании"}
        </button>
        {hasHaptics && (
          <button
            type="button"
            className={value.haptic ? primaryButtonClass : ghostButtonClass}
            onClick={() => onChange({ ...value, haptic: !value.haptic })}
          >
            Вибро на жест: {value.haptic ? "вкл" : "выкл"}
          </button>
        )}
      </div>

      <div className="flex flex-col gap-1.5">
        <div className="flex flex-wrap items-center justify-between gap-1.5">
          <span className="text-[11px] font-medium text-muted">Конструктор жестов</span>
          <div className="flex flex-wrap gap-1">
            {GESTURE_PRESETS.map((preset) => (
              <button
                key={preset.id}
                type="button"
                className={`${ghostButtonClass} !px-2 !py-0.5 !text-[11px]`}
                onClick={() => onChange({ ...value, ...preset.spec() })}
              >
                {preset.label}
              </button>
            ))}
          </div>
        </div>

        <div className="flex flex-col gap-2">
          {GESTURE_SLOTS.map((slot) => (
            <div key={slot.key} className="grid grid-cols-[84px_minmax(0,1fr)] items-start gap-2">
              <span className="flex items-center gap-1.5 pt-1.5 text-[12px] text-muted">
                <span className="inline-flex w-4 justify-center font-mono text-[11px] text-signal">{slot.icon}</span>
                <span>{slot.label}</span>
              </span>
              <ActionPicker
                compact
                value={value[slot.key]}
                onChange={(nextAction) => onChange({ ...value, [slot.key]: nextAction })}
              />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
