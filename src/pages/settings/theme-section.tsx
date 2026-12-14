import { useEffect, useRef, useState } from "react";

import { applyThemeChoice, useMainState } from "@entities/app";
import {
  applyCustomTheme,
  applyPresetTheme,
  deleteCustomTheme,
  previewCustomTheme,
  readActiveCustomId,
  readStoredCustomThemes,
  restoreThemeOnStartup,
  upsertCustomTheme,
  type CustomTheme,
  type CustomThemeColors,
} from "@shared/lib/theme";
import { UI_THEMES, type UiTheme } from "@shared/model/types";
import { EditIcon, ExpandIcon } from "@shared/ui";
import {
  ColorField,
  ghostButtonClass,
  primaryButtonClass,
  rowButtonClass,
  settingsCardClass,
} from "./controls";

const THEME_SWATCHES: Record<UiTheme, [string, string, string, string]> = {
  graphite: ["#0d0d0f", "#f4f4f5", "#27272c", "#ffffff"],
  midnight: ["#0c1220", "#e8eefc", "#243049", "#a8c0ff"],
  ember: ["#14100e", "#f6efe8", "#332b25", "#e8c4a0"],
  moss: ["#0c120f", "#edf5ef", "#23332a", "#86d9a8"],
  plum: ["#110e17", "#f2eef9", "#2e263d", "#c4b5fd"],
  chalk: ["#f4f4f5", "#18181b", "#d4d4d8", "#3f4a3c"],
  "liquid-glass": ["#131a26", "#f5f9ff", "#5c708a", "#7dd3fc"],
  "apple-widgets": ["#000000", "#f5f5f7", "#23232a", "#30d158"],
  windows: ["#202020", "#ffffff", "#2b2b2b", "#60cdff"],
  amoled: ["#000000", "#ffffff", "#1a1a1c", "#ffffff"],
};

const DEFAULT_CUSTOM_COLORS: CustomThemeColors = {
  panel: "#0d0d0f",
  ink: "#f4f4f5",
  line: "#27272c",
  signal: "#ffffff",
  mid: "#fbbf24",
  warn: "#f87171",
};

export function ThemeSection({
  run,
  onError,
}: {
  run: (action: () => Promise<void>) => void;
  onError: (message: string) => void;
}) {
  const state = useMainState();
  const [themeOpen, setThemeOpen] = useState(false);
  const [customOpen, setCustomOpen] = useState(false);
  const [customThemes, setCustomThemes] = useState<CustomTheme[]>(() => readStoredCustomThemes());
  const [activeCustomId, setActiveCustomId] = useState<string | null>(() => readActiveCustomId());
  const [editingId, setEditingId] = useState<string | null>(null);
  const [customName, setCustomName] = useState("");
  const [customPanel, setCustomPanel] = useState(DEFAULT_CUSTOM_COLORS.panel);
  const [customInk, setCustomInk] = useState(DEFAULT_CUSTOM_COLORS.ink);
  const [customLine, setCustomLine] = useState(DEFAULT_CUSTOM_COLORS.line);
  const [customSignal, setCustomSignal] = useState(DEFAULT_CUSTOM_COLORS.signal);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [customSignal2, setCustomSignal2] = useState(DEFAULT_CUSTOM_COLORS.signal);
  const [customSignal3, setCustomSignal3] = useState(DEFAULT_CUSTOM_COLORS.signal);
  const [customSignal4, setCustomSignal4] = useState(DEFAULT_CUSTOM_COLORS.signal);
  const [customSignal5, setCustomSignal5] = useState(DEFAULT_CUSTOM_COLORS.signal);
  const [customMid, setCustomMid] = useState(DEFAULT_CUSTOM_COLORS.mid!);
  const [customWarn, setCustomWarn] = useState(DEFAULT_CUSTOM_COLORS.warn!);
  const previewingRef = useRef(false);

  useEffect(() => {
    return () => {
      if (previewingRef.current) {
        previewingRef.current = false;
        restoreThemeOnStartup(true);
      }
    };
  }, []);

  const resetEditor = (restore: boolean) => {
    setEditingId(null);
    setCustomName("");
    setCustomPanel(DEFAULT_CUSTOM_COLORS.panel);
    setCustomInk(DEFAULT_CUSTOM_COLORS.ink);
    setCustomLine(DEFAULT_CUSTOM_COLORS.line);
    setCustomSignal(DEFAULT_CUSTOM_COLORS.signal);
    setCustomSignal2(DEFAULT_CUSTOM_COLORS.signal);
    setCustomSignal3(DEFAULT_CUSTOM_COLORS.signal);
    setCustomSignal4(DEFAULT_CUSTOM_COLORS.signal);
    setCustomSignal5(DEFAULT_CUSTOM_COLORS.signal);
    setCustomMid(DEFAULT_CUSTOM_COLORS.mid!);
    setCustomWarn(DEFAULT_CUSTOM_COLORS.warn!);
    setAdvancedOpen(false);
    if (restore && previewingRef.current) {
      previewingRef.current = false;
      restoreThemeOnStartup(true);
    }
  };

  const startEdit = (item: CustomTheme) => {
    if (editingId === item.id) {
      resetEditor(true);
      return;
    }
    const hasExtraSignals = Boolean(
      (item.signal2 && item.signal2 !== item.signal) ||
        (item.signal3 && item.signal3 !== item.signal) ||
        (item.signal4 && item.signal4 !== item.signal) ||
        (item.signal5 && item.signal5 !== item.signal) ||
        (item.mid && item.mid !== DEFAULT_CUSTOM_COLORS.mid) ||
        (item.warn && item.warn !== DEFAULT_CUSTOM_COLORS.warn),
    );
    setEditingId(item.id);
    setCustomOpen(true);
    setAdvancedOpen(hasExtraSignals);
    setCustomName(item.name);
    setCustomPanel(item.panel);
    setCustomInk(item.ink);
    setCustomLine(item.line);
    setCustomSignal(item.signal);
    setCustomSignal2(item.signal2 ?? item.signal);
    setCustomSignal3(item.signal3 ?? item.signal);
    setCustomSignal4(item.signal4 ?? item.signal);
    setCustomSignal5(item.signal5 ?? item.signal);
    setCustomMid(item.mid ?? DEFAULT_CUSTOM_COLORS.mid!);
    setCustomWarn(item.warn ?? DEFAULT_CUSTOM_COLORS.warn!);
    previewingRef.current = true;
    previewCustomTheme(item);
  };

  const updateColor = (patch: Partial<CustomThemeColors>) => {
    const nextSignal = patch.signal ?? customSignal;
    const syncExtras = patch.signal !== undefined && !advancedOpen;
    const nextSignal2 = patch.signal2 ?? (syncExtras ? nextSignal : customSignal2);
    const nextSignal3 = patch.signal3 ?? (syncExtras ? nextSignal : customSignal3);
    const nextSignal4 = patch.signal4 ?? (syncExtras ? nextSignal : customSignal4);
    const nextSignal5 = patch.signal5 ?? (syncExtras ? nextSignal : customSignal5);
    const nextMid = patch.mid ?? customMid;
    const nextWarn = patch.warn ?? customWarn;

    const next: CustomThemeColors = {
      panel: patch.panel ?? customPanel,
      ink: patch.ink ?? customInk,
      line: patch.line ?? customLine,
      signal: nextSignal,
      ...(advancedOpen || nextSignal2 !== nextSignal ? { signal2: nextSignal2 } : {}),
      ...(advancedOpen || nextSignal3 !== nextSignal ? { signal3: nextSignal3 } : {}),
      ...(advancedOpen || nextSignal4 !== nextSignal ? { signal4: nextSignal4 } : {}),
      ...(advancedOpen || nextSignal5 !== nextSignal ? { signal5: nextSignal5 } : {}),
      ...(advancedOpen || nextMid !== DEFAULT_CUSTOM_COLORS.mid ? { mid: nextMid } : {}),
      ...(advancedOpen || nextWarn !== DEFAULT_CUSTOM_COLORS.warn ? { warn: nextWarn } : {}),
    };
    if (patch.panel !== undefined) setCustomPanel(patch.panel);
    if (patch.ink !== undefined) setCustomInk(patch.ink);
    if (patch.line !== undefined) setCustomLine(patch.line);
    if (patch.signal !== undefined) setCustomSignal(patch.signal);
    if (patch.signal2 !== undefined || syncExtras) setCustomSignal2(nextSignal2);
    if (patch.signal3 !== undefined || syncExtras) setCustomSignal3(nextSignal3);
    if (patch.signal4 !== undefined || syncExtras) setCustomSignal4(nextSignal4);
    if (patch.signal5 !== undefined || syncExtras) setCustomSignal5(nextSignal5);
    if (patch.mid !== undefined) setCustomMid(nextMid);
    if (patch.warn !== undefined) setCustomWarn(nextWarn);
    previewingRef.current = true;
    previewCustomTheme(next);
  };

  const activeThemeLabel = activeCustomId
    ? (customThemes.find((item) => item.id === activeCustomId)?.name ?? "своя")
    : UI_THEMES.find((item) => item.id === state.theme)?.label;

  return (
    <section className={`${settingsCardClass} !p-1.5`}>
      <button
        type="button"
        className={rowButtonClass}
        aria-expanded={themeOpen}
        onClick={() => {
          if (themeOpen && previewingRef.current) {
            resetEditor(true);
          }
          setThemeOpen((open) => !open);
        }}
      >
        <span className="shrink-0 text-[13px] tracking-tight text-ink">Тема</span>
        <span className="flex min-w-0 items-center gap-2">
          {activeThemeLabel ? (
            <span className="truncate text-[11px] text-faint">{activeThemeLabel}</span>
          ) : null}
          <span className="inline-flex shrink-0">
            <ExpandIcon open={themeOpen} />
          </span>
        </span>
      </button>

      {themeOpen ? (
        <div className="px-1.5 pt-1 pb-1.5">
          <div className="grid grid-cols-3 gap-1.5">
            {UI_THEMES.map((item) => {
              const [panel, ink, line, signal] = THEME_SWATCHES[item.id];
              const pressed = !activeCustomId && state.theme === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  className="flex min-w-0 flex-col gap-1.5 rounded-lg border border-line bg-surface p-1.5 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] aria-pressed:bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-surface)] aria-pressed:shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--color-signal)_25%,transparent)] hover:aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))]"
                  aria-pressed={pressed}
                  onClick={() => {
                    previewingRef.current = false;
                    setEditingId(null);
                    setCustomName("");
                    applyPresetTheme(item.id);
                    setActiveCustomId(null);
                    run(() => applyThemeChoice(state, item.id));
                  }}
                >
                  <span
                    className="grid h-4 grid-cols-4 overflow-hidden rounded-[5px] border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)] [&_i]:block"
                    aria-hidden="true"
                  >
                    <i style={{ background: panel }} />
                    <i style={{ background: ink }} />
                    <i style={{ background: line }} />
                    <i style={{ background: signal }} />
                  </span>
                  <span className="flex min-w-0 flex-col gap-0.5 leading-tight">
                    <span className="truncate text-[11px] font-medium tracking-[-0.01em] text-ink">
                      {item.label}
                    </span>
                    <span className="truncate text-[10px] text-faint">{item.hint}</span>
                  </span>
                </button>
              );
            })}
          </div>

          <div className="mt-2 border-t border-line pt-1.5">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-0.5 py-1.5 text-left text-[11px] tracking-[0.01em] text-muted transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
          aria-expanded={customOpen}
          onClick={() => {
            if (customOpen && previewingRef.current) {
              resetEditor(true);
            }
            setCustomOpen((open) => !open);
          }}
        >
          <span>своя тема</span>
          <ExpandIcon open={customOpen} />
        </button>
        {customOpen ? (
          <>
            <div className="mt-2 flex flex-col gap-2">
              <input
                className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
                type="text"
                spellCheck={false}
                placeholder="Название"
                value={customName}
                onChange={(event) => setCustomName(event.target.value)}
              />
              <div className="grid grid-cols-2 gap-2">
                <ColorField
                  label="фон"
                  value={customPanel}
                  onChange={(panel) => updateColor({ panel })}
                />
                <ColorField
                  label="текст"
                  value={customInk}
                  onChange={(ink) => updateColor({ ink })}
                />
                <ColorField
                  label="линия"
                  value={customLine}
                  onChange={(line) => updateColor({ line })}
                />
                <ColorField
                  label="акцент"
                  value={customSignal}
                  onChange={(signal) => updateColor({ signal })}
                />
              </div>

              <button
                type="button"
                className="flex w-full items-center justify-between gap-2 rounded-lg border-0 bg-transparent px-0.5 py-1 text-left text-[11px] text-muted transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
                aria-expanded={advancedOpen}
                onClick={() => setAdvancedOpen((open) => !open)}
              >
                <span>продвинутый режим · сигналы и статусы</span>
                <ExpandIcon open={advancedOpen} />
              </button>

              {advancedOpen ? (
                <div className="grid grid-cols-2 gap-2 rounded-xl border border-line bg-raised p-2">
                  <ColorField
                    label="сигнал 2"
                    value={customSignal2}
                    onChange={(signal2) => updateColor({ signal2 })}
                  />
                  <ColorField
                    label="сигнал 3"
                    value={customSignal3}
                    onChange={(signal3) => updateColor({ signal3 })}
                  />
                  <ColorField
                    label="сигнал 4"
                    value={customSignal4}
                    onChange={(signal4) => updateColor({ signal4 })}
                  />
                  <ColorField
                    label="сигнал 5"
                    value={customSignal5}
                    onChange={(signal5) => updateColor({ signal5 })}
                  />
                  <ColorField
                    label="средний (mid)"
                    value={customMid}
                    onChange={(mid) => updateColor({ mid })}
                  />
                  <ColorField
                    label="опасный (warn)"
                    value={customWarn}
                    onChange={(warn) => updateColor({ warn })}
                  />
                </div>
              ) : null}

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  className={`${primaryButtonClass} self-start`}
                  disabled={customName.trim().length === 0}
                  onClick={() => {
                    const saved = upsertCustomTheme(
                      customName,
                      {
                        panel: customPanel,
                        ink: customInk,
                        line: customLine,
                        signal: customSignal,
                        ...(advancedOpen || customSignal2 !== customSignal ? { signal2: customSignal2 } : {}),
                        ...(advancedOpen || customSignal3 !== customSignal ? { signal3: customSignal3 } : {}),
                        ...(advancedOpen || customSignal4 !== customSignal ? { signal4: customSignal4 } : {}),
                        ...(advancedOpen || customSignal5 !== customSignal ? { signal5: customSignal5 } : {}),
                        ...(advancedOpen || customMid !== DEFAULT_CUSTOM_COLORS.mid ? { mid: customMid } : {}),
                        ...(advancedOpen || customWarn !== DEFAULT_CUSTOM_COLORS.warn ? { warn: customWarn } : {}),
                      },
                      editingId ?? undefined,
                    );
                    if (!saved) {
                      onError("Не удалось сохранить тему");
                      return;
                    }
                    previewingRef.current = false;
                    const list = readStoredCustomThemes();
                    setCustomThemes(list);
                    applyCustomTheme(saved);
                    setActiveCustomId(saved.id);
                    setEditingId(null);
                    setCustomName("");
                    setAdvancedOpen(false);
                  }}
                >
                  Сохранить
                </button>
                {editingId !== null ? (
                  <button
                    type="button"
                    className={ghostButtonClass}
                    onClick={() => resetEditor(true)}
                  >
                    Отмена
                  </button>
                ) : null}
              </div>
            </div>

            {customThemes.length > 0 ? (
              <ul className="m-0 mt-3 flex list-none flex-col gap-1.5 p-0">
                {customThemes.map((item) => {
                  const active = activeCustomId === item.id;
                  return (
                    <li key={item.id} className="flex items-center gap-2">
                      <button
                        type="button"
                        className="flex min-w-0 flex-1 items-center gap-2 rounded-xl border border-line bg-surface px-2.5 py-2 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] aria-pressed:bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-surface)]"
                        aria-pressed={active}
                        onClick={() => {
                          previewingRef.current = false;
                          setEditingId(null);
                          setCustomName("");
                          applyCustomTheme(item);
                          setActiveCustomId(item.id);
                        }}
                      >
                        <span
                          className="grid h-7 w-[88px] shrink-0 grid-cols-4 overflow-hidden rounded-md border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)] [&_i]:block"
                          aria-hidden="true"
                        >
                          <i style={{ background: item.panel }} />
                          <i style={{ background: item.ink }} />
                          <i style={{ background: item.line }} />
                          <i style={{ background: item.signal }} />
                        </span>
                        <span className="min-w-0 truncate text-[12px] text-ink">{item.name}</span>
                      </button>
                      <button
                        type="button"
                        className="inline-flex size-8 shrink-0 items-center justify-center rounded-lg border-0 bg-transparent text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink aria-pressed:bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] aria-pressed:text-signal"
                        aria-pressed={editingId === item.id}
                        title={`Редактировать: ${item.name}`}
                        aria-label={`Редактировать: ${item.name}`}
                        onClick={() => startEdit(item)}
                      >
                        <EditIcon />
                      </button>
                      <button
                        type="button"
                        className="inline-flex size-8 shrink-0 items-center justify-center rounded-lg border-0 bg-transparent text-[15px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                        title={`Удалить: ${item.name}`}
                        aria-label={`Удалить: ${item.name}`}
                        onClick={() => {
                          if (editingId === item.id) {
                            previewingRef.current = false;
                            setEditingId(null);
                            setCustomName("");
                          }
                          const list = deleteCustomTheme(item.id);
                          setCustomThemes(list);
                          setActiveCustomId(readActiveCustomId());
                        }}
                      >
                        ×
                      </button>
                    </li>
                  );
                })}
              </ul>
            ) : null}
          </>
        ) : null}
      </div>
        </div>
      ) : null}
    </section>
  );
}
