import { HotkeyField, ghostButtonClass, primaryButtonClass } from "@pages/settings/controls";
import type { ActionSpec } from "@shared/model/peripherals";
import {
  ACTION_OPTIONS,
  GESTURE_PRESETS,
  HAPTIC_WAVEFORMS,
  MAX_GESTURE_THRESHOLD,
  MAX_RADIAL_DEADZONE,
  MAX_RADIAL_RADIUS,
  MIN_GESTURE_THRESHOLD,
  MIN_RADIAL_DEADZONE,
  MIN_RADIAL_RADIUS,
  actionShortLabel,
  actionToOptionId,
  defaultRadialMenuSpec,
  gestureDistanceMm,
  optionIdToAction,
  radialDirectionLabels,
  resizeRadialSlots,
  type GestureSpec,
  type RadialMenuSpec,
} from "./mouse-catalog";

const GROUP_ORDER = [
  "Базовые",
  "Навигация и вкладки",
  "Медиа и звук",
  "Окна и система",
  "Правка",
  "Lumen",
  "Switch Host",
  "DPI",
];

const SELECT_CLASS =
  "w-full rounded-xl border border-line bg-surface px-2.5 py-2 text-[12px] text-ink outline-none transition-[border-color] duration-150 focus:border-[color-mix(in_srgb,var(--color-ink)_24%,var(--color-line))]";

const INPUT_CLASS =
  "w-full rounded-xl border border-line bg-surface px-2.5 py-1.5 text-[12px] text-ink outline-none placeholder:text-faint transition-[border-color] duration-150 focus:border-[color-mix(in_srgb,var(--color-ink)_24%,var(--color-line))]";

export function WaveformSelect({
  value,
  onChange,
  onTest,
  compact = false,
}: {
  value: number;
  onChange: (waveform: number) => void;
  onTest?: (waveform: number) => void;
  compact?: boolean;
}) {
  return (
    <div className="flex items-center gap-1.5">
      <select
        className={compact ? `${SELECT_CLASS} !py-1.5` : SELECT_CLASS}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
      >
        {HAPTIC_WAVEFORMS.map((wf) => (
          <option key={wf.id} value={wf.id}>
            #{wf.id} · {wf.name}
          </option>
        ))}
      </select>
      {onTest && (
        <button
          type="button"
          className={`${ghostButtonClass} shrink-0 !px-2.5 !py-1.5 !text-[11px]`}
          onClick={() => onTest(value)}
        >
          Тест
        </button>
      )}
    </div>
  );
}

export function ActionPicker({
  value,
  onChange,
  allowGesture = false,
  allowRadial = allowGesture,
  compact = false,
}: {
  value: ActionSpec;
  onChange: (next: ActionSpec) => void;
  allowGesture?: boolean;
  allowRadial?: boolean;
  compact?: boolean;
}) {
  const safeValue: ActionSpec = value ?? { kind: "default" };
  const selectedId = actionToOptionId(safeValue);
  const showHotkey = selectedId === "hotkey:custom" && safeValue.kind === "hotkey";

  return (
    <div className="flex flex-col gap-2">
      <select
        className={compact ? `${SELECT_CLASS} !py-1.5` : SELECT_CLASS}
        value={selectedId}
        onChange={(event) => onChange(optionIdToAction(event.target.value, safeValue))}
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
          {allowRadial && <option value="radialMenu">Actions Ring (радиальное меню)</option>}
          <option value="hotkey:custom">Свой хоткей…</option>
        </optgroup>
      </select>

      {showHotkey && (
        <div className="rounded-xl border border-line bg-[color-mix(in_srgb,var(--color-void)_45%,var(--color-surface))] px-2.5 py-2">
          <HotkeyField
            label="Сочетание клавиш"
            value={safeValue.kind === "hotkey" ? safeValue.keys : ""}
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
  gestureWaveform,
  onWaveformChange,
  onTestWaveform,
  onChange,
}: {
  value: GestureSpec;
  dpi: number;
  hasHaptics: boolean;
  gestureWaveform: number;
  onWaveformChange: (waveform: number) => void;
  onTestWaveform?: (waveform: number) => void;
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
          onClick={() => onChange({ ...value, continuous: true })}
        >
          Срабатывать сразу
        </button>
        <button
          type="button"
          className={!value.continuous ? primaryButtonClass : ghostButtonClass}
          onClick={() => onChange({ ...value, continuous: false })}
        >
          При отпускании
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

      {hasHaptics && value.haptic && (
        <div className="grid grid-cols-[110px_minmax(0,1fr)] items-center gap-2">
          <span className="text-[11.5px] text-muted">Волна жеста</span>
          <WaveformSelect compact value={gestureWaveform} onChange={onWaveformChange} onTest={onTestWaveform} />
        </div>
      )}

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
                value={value[slot.key] ?? { kind: "default" }}
                onChange={(nextAction) => onChange({ ...value, [slot.key]: nextAction })}
              />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

const RADIAL_COUNTS: (4 | 6 | 8)[] = [4, 6, 8];

export function RadialMenuConstructor({
  value,
  hasHaptics,
  onTestWaveform,
  onChange,
}: {
  value: RadialMenuSpec;
  hasHaptics: boolean;
  onTestWaveform?: (waveform: number) => void;
  onChange: (next: RadialMenuSpec) => void;
}) {
  const slotCount = value.slots.length === 4 || value.slots.length === 8 ? value.slots.length : 6;
  const dirLabels = radialDirectionLabels(value.slots.length);
  const deadzonePct = ((value.deadzone - MIN_RADIAL_DEADZONE) / (MAX_RADIAL_DEADZONE - MIN_RADIAL_DEADZONE)) * 100;
  const radiusPct = ((value.radius - MIN_RADIAL_RADIUS) / (MAX_RADIAL_RADIUS - MIN_RADIAL_RADIUS)) * 100;

  return (
    <div className="mt-1 flex flex-col gap-3 rounded-xl border border-line bg-[color-mix(in_srgb,var(--color-void)_55%,var(--color-surface))] p-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <span className="text-[11.5px] font-medium text-muted">Секторов</span>
          {RADIAL_COUNTS.map((cnt) => (
            <button
              key={cnt}
              type="button"
              className={`${slotCount === cnt ? primaryButtonClass : ghostButtonClass} !px-2.5 !py-1 !text-[11px]`}
              onClick={() => onChange({ ...value, slots: resizeRadialSlots(value.slots, cnt) })}
            >
              {cnt}
            </button>
          ))}
        </div>
        <button
          type="button"
          className={`${ghostButtonClass} !px-2 !py-0.5 !text-[11px]`}
          onClick={() => {
            const preset = defaultRadialMenuSpec(slotCount);
            onChange({ ...value, slots: preset.slots });
          }}
        >
          Пресет Lumen
        </button>
      </div>

      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2 text-[12px]">
          <span className="text-muted">Мёртвая зона центра</span>
          <span className="font-mono text-[11px] text-signal">{value.deadzone}</span>
        </div>
        <input
          type="range"
          className="w-full"
          min={MIN_RADIAL_DEADZONE}
          max={MAX_RADIAL_DEADZONE}
          step={10}
          value={value.deadzone}
          style={{ "--fill": `${Math.max(0, Math.min(100, deadzonePct))}%` } as React.CSSProperties}
          onChange={(event) => onChange({ ...value, deadzone: Number(event.target.value) })}
        />
      </div>

      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2 text-[12px]">
          <span className="text-muted">Размер кольца</span>
          <span className="font-mono text-[11px] text-signal">{value.radius} px</span>
        </div>
        <input
          type="range"
          className="w-full"
          min={MIN_RADIAL_RADIUS}
          max={MAX_RADIAL_RADIUS}
          step={10}
          value={value.radius}
          style={{ "--fill": `${Math.max(0, Math.min(100, radiusPct))}%` } as React.CSSProperties}
          onChange={(event) => onChange({ ...value, radius: Number(event.target.value) })}
        />
      </div>

      {hasHaptics && (
        <div className="flex flex-col gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              className={value.haptic ? primaryButtonClass : ghostButtonClass}
              onClick={() => onChange({ ...value, haptic: !value.haptic })}
            >
              Вибро на сектора: {value.haptic ? "вкл" : "выкл"}
            </button>
          </div>
          {value.haptic && (
            <div className="grid grid-cols-[110px_minmax(0,1fr)] items-center gap-2">
              <span className="text-[11.5px] text-muted">Волна сектора</span>
              <WaveformSelect
                compact
                value={value.sectorWaveform}
                onChange={(sectorWaveform) => onChange({ ...value, sectorWaveform })}
                onTest={onTestWaveform}
              />
            </div>
          )}
        </div>
      )}

      <div className="flex flex-col gap-1.5 border-t border-line pt-2.5">
        <div className="grid grid-cols-[104px_minmax(0,1fr)] items-start gap-2">
          <span className="pt-1.5 text-[12px] text-muted">● В центре</span>
          <ActionPicker
            compact
            value={value.centerAction ?? { kind: "none" }}
            onChange={(centerAction) => onChange({ ...value, centerAction })}
          />
        </div>

        <div className="mt-1 flex flex-col gap-2">
          {(value.slots ?? []).map((slot, idx) => (
            <div
              key={idx}
              className="flex flex-col gap-1.5 rounded-xl border border-line/70 bg-surface/50 p-2"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11.5px] font-medium text-ink">
                  {dirLabels[idx] ?? `Сектор ${idx + 1}`}
                </span>
                <input
                  type="text"
                  maxLength={18}
                  placeholder={actionShortLabel(slot?.action, "Подпись")}
                  value={slot?.label ?? ""}
                  onChange={(event) => {
                    const nextSlots = value.slots.map((item, i) =>
                      i === idx ? { ...item, label: event.target.value } : item,
                    );
                    onChange({ ...value, slots: nextSlots });
                  }}
                  className={`${INPUT_CLASS} !w-[132px] !py-1 !text-[11px]`}
                />
              </div>
              <ActionPicker
                compact
                value={slot?.action ?? { kind: "none" }}
                onChange={(action) => {
                  const nextSlots = value.slots.map((item, i) => {
                    if (i !== idx) return item;
                    const autoLabel =
                      item.label.trim() === "" || item.label === actionShortLabel(item.action, "")
                        ? actionShortLabel(action, "")
                        : item.label;
                    return { ...item, label: autoLabel, action };
                  });
                  onChange({ ...value, slots: nextSlots });
                }}
              />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
