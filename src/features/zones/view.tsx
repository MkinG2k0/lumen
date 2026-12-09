import { useState } from "react";

import { applyHotkey, applyZones, useMainState } from "@entities/app";
import {
  cardButtonClass,
  ghostButtonClass,
  HotkeyField,
  settingsCardClass,
  statusBadgeClass,
} from "@pages/settings/controls";
import {
  actionLabel,
  DEFAULT_HOTKEYS,
  featureHotkeys,
  findHotkeyConflict,
  formatHotkey,
  resolveHotkey,
} from "@shared/lib/hotkeys";
import { ZONES_LAYOUTS } from "@shared/model/types";
import { ZonesSettingsFields } from "./controls";
import { resolveZonesRects } from "./layouts";

export function ZonesView() {
  const state = useMainState();
  const [error, setError] = useState("");
  const zones = state.zones;
  const rects = resolveZonesRects(zones);
  const layoutMeta = ZONES_LAYOUTS.find((item) => item.id === zones.layout);
  const layoutTitle =
    zones.layout === "custom"
      ? zones.customName || "Из FancyZones"
      : (layoutMeta?.label ?? "Раскладка");
  const slots = featureHotkeys("zones");
  const outerPx = Math.max(0, Math.round((zones.outerGap / 40) * 10));
  const gapPx = zones.gap < 0 ? -1 : Math.round((zones.gap / 40) * 8);
  const hasCustomHotkeys = slots.some(
    (slot) => resolveHotkey(state.hotkeys, slot.id) !== (DEFAULT_HOTKEYS[slot.id] ?? ""),
  );

  const resetZoneHotkeys = async () => {
    setError("");
    for (const slot of slots) {
      const def = DEFAULT_HOTKEYS[slot.id] ?? "";
      if (resolveHotkey(state.hotkeys, slot.id) === def) continue;
      try {
        await applyHotkey(state, slot.id, def);
      } catch (reason: unknown) {
        setError(reason instanceof Error ? reason.message : "Не сохранилось");
        return;
      }
    }
  };

  const toggleEnabled = () => {
    setError("");
    void applyZones(state, { ...zones, enabled: !zones.enabled }).catch((reason: unknown) => {
      setError(reason instanceof Error ? reason.message : "Не сохранилось");
    });
  };

  return (
    <div className="flex h-full flex-col gap-3 overflow-auto">
      <button
        type="button"
        className={cardButtonClass}
        aria-pressed={zones.enabled}
        onClick={toggleEnabled}
      >
        <span className="min-w-0">
          <span className="block text-[13px] text-ink">Зоны окон</span>
          <span className="mt-1 block text-[12px] leading-relaxed text-faint">
            {zones.enabled
              ? "Активны: перехватывают Win+стрелки, Win+PgUp/PgDn, Shift+перетаскивание и отключают встроенный Snap Windows."
              : "Выключены: возвращено стандартное поведение окон Windows (Snap и верхняя панель макетов)."}
          </span>
        </span>
        <span className={statusBadgeClass(zones.enabled)}>
          {zones.enabled ? "вкл" : "выкл"}
        </span>
      </button>

      <section
        className={`${settingsCardClass} ${zones.enabled ? "" : "opacity-55 transition-opacity"}`}
      >
        <div className="mb-2 flex items-baseline justify-between gap-2">
          <span className="text-[13px] tracking-tight text-ink">{layoutTitle}</span>
          <span className="font-mono text-[11px] text-faint">
            {rects.length} зон · края {zones.outerGap} px · зазор {zones.gap} px
          </span>
        </div>
        <div
          className="relative h-[132px] w-full overflow-hidden rounded-xl border border-line bg-void/75"
          style={{ padding: `${outerPx}px` }}
        >
          <div className="relative h-full w-full">
            {rects.map((rect, index) => {
              const leftInset = rect.x > 0.001 ? gapPx / 2 : 0;
              const rightInset = rect.x + rect.w < 0.999 ? gapPx / 2 : 0;
              const topInset = rect.y > 0.001 ? gapPx / 2 : 0;
              const bottomInset = rect.y + rect.h < 0.999 ? gapPx / 2 : 0;
              return (
                <div
                  key={index}
                  className={`absolute flex items-center justify-center border border-[color-mix(in_srgb,var(--color-signal)_42%,var(--color-line))] bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),color-mix(in_srgb,var(--color-signal)_10%,var(--color-surface))] transition-all duration-200 ${
                    zones.seamless || (zones.gap <= 0 && zones.outerGap <= 0)
                      ? "rounded-none"
                      : "rounded-lg"
                  }`}
                  style={{
                    left: `calc(${rect.x * 100}% + ${leftInset}px)`,
                    top: `calc(${rect.y * 100}% + ${topInset}px)`,
                    width: `calc(${rect.w * 100}% - ${leftInset + rightInset}px)`,
                    height: `calc(${rect.h * 100}% - ${topInset + bottomInset}px)`,
                  }}
                >
                  <span className="font-mono text-[12px] text-ink/85">{index + 1}</span>
                </div>
              );
            })}
          </div>
        </div>
        <p className="mt-2 mb-0 text-[11px] leading-relaxed text-faint">
          Переключает активное окно по зонам хоткеями или при перетаскивании мышью с Shift.
        </p>
      </section>

      <section
        className={`${settingsCardClass} ${zones.enabled ? "" : "opacity-55 transition-opacity"}`}
      >
        <div className="mb-2 flex items-baseline justify-between gap-2">
          <span className="text-[13px] tracking-tight text-ink">Горячие клавиши</span>
          <div className="flex items-center gap-2">
            <span className="font-mono text-[11px] text-faint">
              {formatHotkey(resolveHotkey(state.hotkeys, "zones.prev")) || "—"} /{" "}
              {formatHotkey(resolveHotkey(state.hotkeys, "zones.next")) || "—"} ·{" "}
              {formatHotkey(resolveHotkey(state.hotkeys, "zones.cycle_prev")) || "—"} /{" "}
              {formatHotkey(resolveHotkey(state.hotkeys, "zones.cycle_next")) || "—"}
            </span>
            {hasCustomHotkeys ? (
              <button
                type="button"
                className={`${ghostButtonClass} !px-2 !py-0.5 !text-[11px]`}
                onClick={() => void resetZoneHotkeys()}
              >
                По умолчанию
              </button>
            ) : null}
          </div>
        </div>
        {error ? (
          <p className="mt-0 mb-2 text-[12px] leading-relaxed text-[color:var(--color-warn,#e8a0a0)]">
            {error}
          </p>
        ) : null}
        <div className="flex flex-col gap-2">
          {slots.map((slot) => (
            <HotkeyField
              key={slot.id}
              label={slot.label}
              value={resolveHotkey(state.hotkeys, slot.id)}
              onChange={(next) => {
                setError("");
                if (next) {
                  const conflict = findHotkeyConflict(state.hotkeys, slot.id, next);
                  if (conflict) {
                    setError(`${formatHotkey(next)} уже занято: ${actionLabel(conflict)}`);
                    return;
                  }
                }
                void applyHotkey(state, slot.id, next).catch((reason: unknown) => {
                  setError(reason instanceof Error ? reason.message : "Не сохранилось");
                });
              }}
            />
          ))}
        </div>
      </section>

      <section
        className={`${settingsCardClass} ${zones.enabled ? "" : "opacity-55 transition-opacity"}`}
      >
        <ZonesSettingsFields onError={setError} />
      </section>
    </div>
  );
}
