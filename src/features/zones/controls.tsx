import { useState } from "react";

import { applyZones, useMainState } from "@entities/app";
import { ghostButtonClass, rowButtonClass, statusBadgeClass } from "@pages/settings/controls";
import { api } from "@shared/api";
import {
  ZONES_EASINGS,
  ZONES_GHOST_STYLES,
  ZONES_LAYOUTS,
  ZONES_MODES,
  type FancyZonesLayout,
  type ZonesLayoutId,
  type ZonesPrefs,
} from "@shared/model/types";
import { ZONES_PRESET_RECTS, type ZoneNormRect } from "./layouts";

function ZoneRangeField({
  label,
  value,
  min,
  max,
  step,
  unit,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  unit: string;
  onChange: (value: number) => void;
}) {
  const clamped = Math.min(max, Math.max(min, value));
  const fill = max === min ? 0 : ((clamped - min) / (max - min)) * 100;

  return (
    <label className="flex flex-col gap-1">
      <div className="flex items-center justify-between text-[12px]">
        <span className="text-ink">{label}</span>
        <span className="font-mono text-[11px] text-muted">
          {value} {unit}
        </span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={clamped}
        aria-label={label}
        style={{ "--fill": `${fill}%` }}
        onChange={(event) => onChange(Number(event.target.value))}
        className="w-full"
      />
    </label>
  );
}

function MiniLayoutPreview({
  rects,
  active,
  zeroSpacing = false,
}: {
  rects: ZoneNormRect[];
  active: boolean;
  zeroSpacing?: boolean;
}) {
  const pad = zeroSpacing ? 0 : 2;
  return (
    <div className="relative h-9 w-full overflow-hidden rounded-md border border-line bg-void/70">
      {rects.map((rect, idx) => (
        <div
          key={idx}
          className={`absolute border transition-colors ${
            zeroSpacing ? "rounded-none" : "rounded-[3px]"
          } ${
            active
              ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)]"
              : "border-line/80 bg-[var(--color-hover)]"
          }`}
          style={{
            left: `calc(${rect.x * 100}% + ${rect.x > 0.001 ? pad / 2 : 0}px)`,
            top: `calc(${rect.y * 100}% + ${rect.y > 0.001 ? pad / 2 : 0}px)`,
            width: `calc(${rect.w * 100}% - ${(rect.x > 0.001 ? pad / 2 : 0) + (rect.x + rect.w < 0.999 ? pad / 2 : 0)}px)`,
            height: `calc(${rect.h * 100}% - ${(rect.y > 0.001 ? pad / 2 : 0) + (rect.y + rect.h < 0.999 ? pad / 2 : 0)}px)`,
          }}
        />
      ))}
    </div>
  );
}

export function ZonesSettingsFields({
  onError,
  compact = false,
}: {
  onError?: (message: string) => void;
  compact?: boolean;
}) {
  const state = useMainState();
  const zones = state.zones;
  const [fzPick, setFzPick] = useState<FancyZonesLayout[] | null>(null);
  const [fzBusy, setFzBusy] = useState(false);

  const reportError = (msg: string) => {
    if (onError) onError(msg);
    else state.say(msg);
  };

  const update = (patch: Partial<ZonesPrefs>) => {
    void applyZones(state, { ...zones, ...patch }).catch((reason: unknown) => {
      reportError(reason instanceof Error ? reason.message : "Настройки зон не сохранились");
    });
  };

  const applyFancy = (picked: FancyZonesLayout) => {
    setFzPick(null);
    update({
      layout: "custom",
      customName: picked.name,
      customZones: picked.zones,
      gap: picked.gap,
      outerGap: 0,
    });
  };

  const importFromFancyZones = () => {
    setFzBusy(true);
    void api
      .zonesFancyzonesLayouts()
      .then((list) => {
        if (list.length === 0) {
          reportError("Пользовательские раскладки FancyZones не найдены");
          return;
        }
        if (list.length === 1) {
          applyFancy(list[0]);
          state.say(`Импортировано: ${list[0].name}`);
          return;
        }
        setFzPick(list);
      })
      .catch((reason: unknown) => {
        reportError(
          reason instanceof Error ? reason.message : "Не удалось прочитать раскладки FancyZones",
        );
      })
      .finally(() => setFzBusy(false));
  };

  const activeMode = ZONES_MODES.find((item) => item.id === zones.mode);
  const activeStyle = ZONES_GHOST_STYLES.find((item) => item.id === zones.ghostStyle);

  return (
    <div className="flex flex-col gap-3">
      {compact ? (
        <div className="-mx-1.5">
          <button
            type="button"
            className={rowButtonClass}
            aria-pressed={zones.enabled}
            onClick={() => update({ enabled: !zones.enabled })}
          >
            <span className="min-w-0">
              <span className="block text-[13px] text-ink">Зоны окон</span>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                {zones.enabled
                  ? "Активны вместо стандартного Snap Windows."
                  : "Выключены — стандартное поведение окон Windows."}
              </span>
            </span>
            <span className={statusBadgeClass(zones.enabled)}>
              {zones.enabled ? "вкл" : "выкл"}
            </span>
          </button>
        </div>
      ) : null}

      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <span className="block text-[13px] text-ink">Раскладка</span>
          <button
            type="button"
            className={`${ghostButtonClass} !px-2 !py-1 !text-[11px]`}
            disabled={fzBusy}
            onClick={importFromFancyZones}
          >
            {fzBusy ? "Читаю…" : "Взять из FancyZones"}
          </button>
        </div>

        {fzPick ? (
          <div className="flex flex-col gap-1 rounded-xl border border-line bg-surface p-2">
            <div className="flex items-center justify-between gap-2 text-[11px] text-muted">
              <span>Выбери раскладку из PowerToys:</span>
              <button
                type="button"
                className="border-0 bg-transparent p-0 text-muted hover:text-ink"
                onClick={() => setFzPick(null)}
              >
                ×
              </button>
            </div>
            <div className="flex flex-col gap-1">
              {fzPick.map((item, idx) => (
                <button
                  key={`${item.name}-${idx}`}
                  type="button"
                  className="flex items-center justify-between gap-2 rounded-lg border border-line bg-panel px-2.5 py-1.5 text-left text-[12px] text-ink hover:bg-[var(--color-hover)]"
                  onClick={() => applyFancy(item)}
                >
                  <span className="truncate">{item.name}</span>
                  <span className="shrink-0 font-mono text-[10px] text-faint">
                    {item.zones.length} зон · {item.gap} px
                  </span>
                </button>
              ))}
            </div>
          </div>
        ) : null}

        <div className={`grid gap-1.5 ${compact ? "grid-cols-2" : "grid-cols-3"}`}>
          {zones.customZones.length > 0 ? (
            <button
              type="button"
              aria-pressed={zones.layout === "custom"}
              className={`flex flex-col gap-1.5 rounded-xl border p-2 text-left transition-colors ${
                zones.layout === "custom"
                  ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[linear-gradient(180deg,var(--color-sheen),transparent_65%),var(--color-surface)]"
                  : "border-line bg-surface hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))]"
              }`}
              onClick={() => update({ layout: "custom" as ZonesLayoutId })}
            >
              <MiniLayoutPreview
                rects={zones.customZones}
                active={zones.layout === "custom"}
                zeroSpacing={zones.gap <= 0 && zones.outerGap <= 0}
              />
              <div className="min-w-0">
                <div className="truncate text-[12px] text-ink">
                  {zones.customName || "Из FancyZones"}
                </div>
                <div className="truncate font-mono text-[10px] text-faint">
                  {zones.customZones.length} зон · FancyZones
                </div>
              </div>
            </button>
          ) : null}

          {ZONES_LAYOUTS.map((item) => {
            const active = zones.layout === item.id;
            return (
              <button
                key={item.id}
                type="button"
                aria-pressed={active}
                className={`flex flex-col gap-1.5 rounded-xl border p-2 text-left transition-colors ${
                  active
                    ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[linear-gradient(180deg,var(--color-sheen),transparent_65%),var(--color-surface)]"
                    : "border-line bg-surface hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))]"
                }`}
                onClick={() =>
                  update(
                    item.id === "grid-no-space"
                      ? { layout: item.id, gap: 0, outerGap: 0 }
                      : { layout: item.id },
                  )
                }
              >
                <MiniLayoutPreview
                  rects={ZONES_PRESET_RECTS[item.id]}
                  active={active}
                  zeroSpacing={item.id === "grid-no-space"}
                />
                <div className="min-w-0">
                  <div className="truncate text-[12px] text-ink">{item.label}</div>
                  <div className="truncate font-mono text-[10px] text-faint">{item.hint}</div>
                </div>
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex flex-col gap-1.5 border-t border-line pt-3">
        <span className="block text-[13px] text-ink">Режим анимации</span>
        <div className="grid grid-cols-3 gap-1 rounded-[10px] bg-surface p-0.5" role="group">
          {ZONES_MODES.map((item) => (
            <button
              key={item.id}
              type="button"
              className="rounded-lg border-0 bg-transparent px-2 py-1.5 text-[12px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
              aria-pressed={zones.mode === item.id}
              title={item.hint}
              onClick={() => update({ mode: item.id })}
            >
              {item.label}
            </button>
          ))}
        </div>
        {activeMode ? (
          <span className="block text-[11px] leading-relaxed text-faint">{activeMode.hint}</span>
        ) : null}
      </div>

      {zones.mode === "ghost" ? (
        <div className="flex flex-col gap-1.5 border-t border-line pt-3">
          <span className="block text-[13px] text-ink">Стиль призрака</span>
          <div
            className={`grid gap-1 rounded-[10px] bg-surface p-0.5 ${
              compact ? "grid-cols-2" : "grid-cols-4"
            }`}
            role="group"
          >
            {ZONES_GHOST_STYLES.map((item) => (
              <button
                key={item.id}
                type="button"
                className="rounded-lg border-0 bg-transparent px-2 py-1.5 text-[12px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                aria-pressed={zones.ghostStyle === item.id}
                title={item.hint}
                onClick={() => update({ ghostStyle: item.id })}
              >
                {item.label}
              </button>
            ))}
          </div>
          {activeStyle ? (
            <span className="block text-[11px] leading-relaxed text-faint">
              {activeStyle.hint}
            </span>
          ) : null}
        </div>
      ) : null}

      {zones.mode !== "instant" ? (
        <div className="flex flex-col gap-2.5 border-t border-line pt-3">
          <ZoneRangeField
            label="Длительность полёта"
            value={zones.durationMs}
            min={60}
            max={600}
            step={10}
            unit="мс"
            onChange={(value) => update({ durationMs: value })}
          />

          {zones.mode === "ghost" &&
          (zones.ghostStyle === "blur" || zones.ghostStyle === "glass") ? (
            <>
              <ZoneRangeField
                label="Скорость блюра"
                value={zones.blurInMs}
                min={0}
                max={400}
                step={10}
                unit="мс"
                onChange={(value) => update({ blurInMs: value })}
              />

              <ZoneRangeField
                label="Скорость анблюра"
                value={zones.unblurMs}
                min={0}
                max={500}
                step={10}
                unit="мс"
                onChange={(value) => update({ unblurMs: value })}
              />
            </>
          ) : zones.mode === "ghost" ? (
            <ZoneRangeField
              label="Растворение призрака"
              value={zones.fadeMs}
              min={0}
              max={150}
              step={5}
              unit="мс"
              onChange={(value) => update({ fadeMs: value })}
            />
          ) : null}

          <div className="flex flex-col gap-1.5">
            <span className="block text-[12px] text-ink">Характер движения</span>
            <div className="grid grid-cols-3 gap-1 rounded-[10px] bg-surface p-0.5" role="group">
              {ZONES_EASINGS.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  className="rounded-lg border-0 bg-transparent px-2 py-1.5 text-[12px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                  aria-pressed={zones.easing === item.id}
                  title={item.hint}
                  onClick={() => update({ easing: item.id })}
                >
                  {item.label}
                </button>
              ))}
            </div>
          </div>
        </div>
      ) : null}

      <div className="flex flex-col gap-2 border-t border-line pt-3">
        <ZoneRangeField
          label="Отступ по бокам"
          value={zones.outerGap}
          min={-8}
          max={40}
          step={1}
          unit="px"
          onChange={(value) => update({ outerGap: value })}
        />

        <ZoneRangeField
          label="Отступ между зонами"
          value={zones.gap}
          min={-16}
          max={40}
          step={1}
          unit="px"
          onChange={(value) => update({ gap: value })}
        />

        <div className="-mx-1.5 flex flex-col gap-0.5">
          <button
            type="button"
            className={rowButtonClass}
            aria-pressed={zones.seamless}
            onClick={() => update({ seamless: !zones.seamless })}
          >
            <span className="min-w-0">
              <span className="block text-[13px] text-ink">Без скруглений и рамок на стыках</span>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                Убирает скруглённые углы и тонкую рамку Windows 11 у привязанных окон, чтобы на стыках не было просветов и линий.
              </span>
            </span>
            <span className={statusBadgeClass(zones.seamless)}>
              {zones.seamless ? "вкл" : "выкл"}
            </span>
          </button>

          <button
            type="button"
            className={rowButtonClass}
            aria-pressed={zones.snapNewWindows}
            onClick={() => update({ snapNewWindows: !zones.snapNewWindows })}
          >
            <span className="min-w-0">
              <span className="block text-[13px] text-ink">Новые окна в зонах</span>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                Автоматически размещать новые окна приложений в зоне (запоминает последнюю зону приложения).
              </span>
            </span>
            <span className={statusBadgeClass(zones.snapNewWindows)}>
              {zones.snapNewWindows ? "вкл" : "выкл"}
            </span>
          </button>

          <button
            type="button"
            className={rowButtonClass}
            aria-pressed={zones.dragShift}
            onClick={() => update({ dragShift: !zones.dragShift })}
          >
            <span className="min-w-0">
              <span className="block text-[13px] text-ink">Перетаскивание с Shift</span>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                Удерживай Shift при перемещении окна мышью, чтобы показать зоны и привязать окно.
              </span>
            </span>
            <span className={statusBadgeClass(zones.dragShift)}>
              {zones.dragShift ? "вкл" : "выкл"}
            </span>
          </button>

          <button
            type="button"
            className={rowButtonClass}
            aria-pressed={zones.wrap}
            onClick={() => update({ wrap: !zones.wrap })}
          >
            <span className="min-w-0">
              <span className="block text-[13px] text-ink">Зацикливать переход</span>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                С крайней правой зоны сразу переходить в первую и наоборот.
              </span>
            </span>
            <span className={statusBadgeClass(zones.wrap)}>{zones.wrap ? "вкл" : "выкл"}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
