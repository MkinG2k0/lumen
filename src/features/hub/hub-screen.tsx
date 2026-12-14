import { useMemo, useState } from "react";
import { useNavigate } from "react-router";

import { tabPath } from "@app/paths";
import { useMainState } from "@entities/app";
import {
  FEATURE_CATEGORY_LABELS,
  isHideableNavMode,
  modeAllowed,
  visibleCatalog,
  type FeatureEntry,
} from "@entities/feature";
import { featureHotkeys, formatHotkey, resolveHotkey } from "@shared/lib/hotkeys";
import { isMode, type FeatureId, type Mode } from "@shared/model/types";
import { FeatureIcon, SettingsIcon, StoreIcon } from "@shared/ui";

const VISIBLE_CATALOG = visibleCatalog();

function primaryHotkeyLabel(entry: FeatureEntry, hotkeys: ReturnType<typeof useMainState>["hotkeys"]): string {
  const slots = featureHotkeys(entry.id);
  for (const slot of slots) {
    const raw = resolveHotkey(hotkeys, slot.id);
    if (raw) return formatHotkey(raw);
  }
  return "";
}

function hasFeatureSettings(entry: FeatureEntry, enabled: boolean): boolean {
  if (entry.id === "taskbar") return false;
  return (
    featureHotkeys(entry.id).length > 0 ||
    entry.id === "panel" ||
    Boolean(enabled && isHideableNavMode(entry.mode))
  );
}

export function HubScreen() {
  const state = useMainState();
  const navigate = useNavigate();
  const [query, setQuery] = useState("");

  const enabledEntries = useMemo(() => {
    const rank = new Map<Mode, number>(state.navOrder.map((mode, index) => [mode, index]));
    const list = VISIBLE_CATALOG.filter(
      (entry) =>
        entry.id !== "hub" &&
        state.features[entry.id] &&
        isMode(entry.mode) &&
        modeAllowed(entry.mode, state.features),
    );
    list.sort((left, right) => {
      const leftRank = isMode(left.mode) ? (rank.get(left.mode) ?? 1000) : 1000;
      const rightRank = isMode(right.mode) ? (rank.get(right.mode) ?? 1000) : 1000;
      return leftRank - rightRank;
    });
    return list;
  }, [state.features, state.navOrder]);

  const hubHiddenSet = useMemo(() => new Set<FeatureId>(state.hubHidden), [state.hubHidden]);
  const navHiddenSet = useMemo(() => new Set<Mode>(state.navHidden), [state.navHidden]);

  const visibleEntries = useMemo(
    () =>
      enabledEntries.filter((entry) => {
        if (hubHiddenSet.has(entry.id)) return false;
        if (state.hubHideToolbar && isMode(entry.mode) && !navHiddenSet.has(entry.mode)) {
          return false;
        }
        return true;
      }),
    [enabledEntries, hubHiddenSet, navHiddenSet, state.hubHideToolbar],
  );

  const hiddenCount = enabledEntries.length - visibleEntries.length;

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return visibleEntries;
    return visibleEntries.filter(
      (entry) =>
        entry.label.toLowerCase().includes(q) ||
        entry.summary.toLowerCase().includes(q) ||
        FEATURE_CATEGORY_LABELS[entry.category].toLowerCase().includes(q),
    );
  }, [query, visibleEntries]);

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {enabledEntries.length > 0 ? (
        <div className="flex items-center gap-2">
          <input
            className="lumen-input min-w-0 flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
            aria-label="Поиск фич в панели"
            placeholder="Поиск фич…"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
          {hiddenCount > 0 ? (
            <button
              type="button"
              className="shrink-0 rounded-xl border border-line bg-surface px-2.5 py-2 text-[11px] text-muted transition-[border-color,color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] hover:text-ink"
              title="Настроить скрытые фичи в «Панели»"
              onClick={() => state.setFeatureSettings("hub")}
            >
              скрыто {hiddenCount}
            </button>
          ) : null}
        </div>
      ) : null}

      {enabledEntries.length === 0 ? (
        <section className="lumen-card flex flex-col items-start gap-2.5 rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-4">
          <p className="m-0 text-[13px] text-ink">Нет включённых фич</p>
          <p className="m-0 text-[12px] leading-relaxed text-muted">
            Включите нужные инструменты в настройках или установите новые из магазина расширений.
          </p>
          <div className="flex items-center gap-2 pt-1">
            <button
              type="button"
              className="lumen-btn inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
              onClick={() => navigate(tabPath("settings"))}
            >
              Настройки
            </button>
            <button
              type="button"
              className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted transition-[background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
              onClick={() => navigate(tabPath("store"))}
            >
              <StoreIcon />
              Магазин
            </button>
          </div>
        </section>
      ) : visibleEntries.length === 0 ? (
        <section className="lumen-card flex flex-col items-start gap-2.5 rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-4">
          <p className="m-0 text-[13px] text-ink">Все фичи скрыты из панели</p>
          <p className="m-0 text-[12px] leading-relaxed text-muted">
            Откройте настройки «Панели», чтобы вернуть нужные инструменты в сетку.
          </p>
          <button
            type="button"
            className="lumen-btn inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
            onClick={() => state.setFeatureSettings("hub")}
          >
            Настроить панель
          </button>
        </section>
      ) : filtered.length === 0 ? (
        <p className="px-1 pt-4 pb-2 text-[13px] text-muted">Ничего не нашлось.</p>
      ) : (
        <div className="grid grid-cols-3 gap-2">
          {filtered.map((entry) => {
            const hotkey = primaryHotkeyLabel(entry, state.hotkeys);
            const gear = hasFeatureSettings(entry, true);
            const targetMode = entry.mode as Mode;
            return (
              <div
                key={entry.id}
                className="group relative min-w-0 rounded-xl border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_48%),var(--color-surface)] transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] hover:bg-[linear-gradient(180deg,var(--color-sheen),transparent_48%),var(--color-hover)]"
              >
                <button
                  type="button"
                  className="flex min-h-[90px] w-full flex-col items-start gap-2 rounded-xl border-0 bg-transparent p-2.5 text-left text-inherit"
                  title={entry.summary}
                  onClick={() => navigate(tabPath(targetMode))}
                >
                  <span className="inline-flex text-ink [&_svg]:size-[18px]">
                    <FeatureIcon id={entry.id} />
                  </span>
                  <span className="w-full flex-1 truncate text-[12px] leading-[1.25] tracking-[-0.01em] text-ink">
                    {entry.label}
                  </span>
                  <span className="w-full truncate font-mono text-[10px] text-faint">
                    {hotkey || FEATURE_CATEGORY_LABELS[entry.category]}
                  </span>
                </button>
                {gear ? (
                  <button
                    type="button"
                    className="absolute top-1 right-1 inline-flex size-[24px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted opacity-0 transition-[opacity,background-color,color] duration-150 group-hover:opacity-100 focus-visible:opacity-100 hover:bg-[var(--color-hover-strong)] hover:text-ink"
                    title={`Настройки: ${entry.label}`}
                    aria-label={`Настройки: ${entry.label}`}
                    onClick={(event) => {
                      event.stopPropagation();
                      state.setFeatureSettings(entry.id);
                    }}
                  >
                    <SettingsIcon />
                  </button>
                ) : null}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
