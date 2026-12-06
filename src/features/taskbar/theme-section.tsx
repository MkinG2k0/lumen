import { useRef, useState } from "react";

import { ghostButtonClass } from "@pages/settings/controls";
import type { DockPrefs, DockThemeColors } from "@shared/model/types";
import { EditIcon, ExpandIcon } from "@shared/ui";
import { ColorField, Slider, dockCardClass, dockPrimaryButtonClass } from "./controls";
import {
  DOCK_THEMES,
  deleteDockTheme,
  readStoredDockThemes,
  resolveDockThemeColors,
  upsertDockTheme,
  type CustomDockTheme,
} from "./themes";

function colorsEqual(a: DockThemeColors | null | undefined, b: DockThemeColors): boolean {
  if (!a) return false;
  return (
    a.bg.toLowerCase() === b.bg.toLowerCase() &&
    a.ink.toLowerCase() === b.ink.toLowerCase() &&
    a.surface.toLowerCase() === b.surface.toLowerCase() &&
    a.accent.toLowerCase() === b.accent.toLowerCase()
  );
}

export function DockThemeSection({
  dock,
  onChange,
}: {
  dock: DockPrefs;
  onChange: (patch: Partial<DockPrefs>) => void;
}) {
  const initialColors = resolveDockThemeColors(dock);
  const [customOpen, setCustomOpen] = useState(false);
  const [customThemes, setCustomThemes] = useState<CustomDockTheme[]>(() => readStoredDockThemes());
  const [editingId, setEditingId] = useState<string | null>(null);
  const [customName, setCustomName] = useState("");
  const [customBg, setCustomBg] = useState(initialColors.bg);
  const [customInk, setCustomInk] = useState(initialColors.ink);
  const [customSurface, setCustomSurface] = useState(initialColors.surface);
  const [customAccent, setCustomAccent] = useState(initialColors.accent);
  const beforeEditRef = useRef<{
    theme: string;
    customTheme: DockThemeColors | null;
    opacity: number;
  } | null>(null);

  const syncCustomInputs = (colors: DockThemeColors) => {
    setCustomBg(colors.bg);
    setCustomInk(colors.ink);
    setCustomSurface(colors.surface);
    setCustomAccent(colors.accent);
  };

  const applyCustomColors = (patch: Partial<DockThemeColors>) => {
    const next: DockThemeColors = {
      bg: patch.bg ?? customBg,
      ink: patch.ink ?? customInk,
      surface: patch.surface ?? customSurface,
      accent: patch.accent ?? customAccent,
    };
    if (patch.bg !== undefined) setCustomBg(patch.bg);
    if (patch.ink !== undefined) setCustomInk(patch.ink);
    if (patch.surface !== undefined) setCustomSurface(patch.surface);
    if (patch.accent !== undefined) setCustomAccent(patch.accent);
    onChange({ customTheme: next });
  };

  const cancelEdit = () => {
    if (beforeEditRef.current) {
      const prev = beforeEditRef.current;
      beforeEditRef.current = null;
      syncCustomInputs(resolveDockThemeColors(prev));
      onChange({
        theme: prev.theme,
        customTheme: prev.customTheme,
        opacity: prev.opacity,
      });
    }
    setEditingId(null);
    setCustomName("");
  };

  const startEdit = (item: CustomDockTheme) => {
    if (editingId === item.id) {
      cancelEdit();
      return;
    }
    if (!beforeEditRef.current) {
      beforeEditRef.current = {
        theme: dock.theme,
        customTheme: dock.customTheme,
        opacity: dock.opacity,
      };
    }
    const colors: DockThemeColors = {
      bg: item.bg,
      ink: item.ink,
      surface: item.surface,
      accent: item.accent,
    };
    setEditingId(item.id);
    setCustomOpen(true);
    setCustomName(item.name);
    syncCustomInputs(colors);
    onChange({
      customTheme: colors,
      ...(typeof item.opacity === "number" ? { opacity: item.opacity } : {}),
    });
  };

  const activeCustom = dock.customTheme
    ? customThemes.find((item) => colorsEqual(dock.customTheme, item)) ?? null
    : null;
  const activeLabel = dock.customTheme
    ? activeCustom?.name ?? "своя"
    : DOCK_THEMES.find((item) => item.id === dock.theme)?.label ?? "Windows";

  return (
    <section className={`${dockCardClass} p-3`}>
      <div className="flex items-baseline justify-between gap-3 px-0 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
        <span>тема тулбара</span>
        <span className="text-faint">{activeLabel}</span>
      </div>

      <div className="mt-1 grid grid-cols-2 gap-2">
        {DOCK_THEMES.map((item) => {
          const { bg, ink, surface, accent } = item.colors;
          const pressed = !dock.customTheme && dock.theme === item.id;
          return (
            <button
              key={item.id}
              type="button"
              className="flex flex-col gap-2 rounded-xl border border-line bg-surface p-2.5 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] aria-pressed:bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-surface)] aria-pressed:shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--color-signal)_25%,transparent)] hover:aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))]"
              aria-pressed={pressed}
              onClick={() => {
                beforeEditRef.current = null;
                setEditingId(null);
                setCustomName("");
                syncCustomInputs(item.colors);
                onChange({ theme: item.id, customTheme: null });
              }}
            >
              <span
                className="grid h-9 grid-cols-4 overflow-hidden rounded-lg border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)] [&_i]:block"
                aria-hidden="true"
              >
                <i style={{ background: bg }} />
                <i style={{ background: ink }} />
                <i style={{ background: surface }} />
                <i style={{ background: accent }} />
              </span>
              <span className="text-[12px] tracking-[-0.01em] text-ink">{item.label}</span>
              <span className="text-[11px] text-faint">{item.hint}</span>
            </button>
          );
        })}
      </div>

      <div className="mt-3 border-t border-line pt-2">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-0.5 py-1.5 text-left text-[11px] tracking-[0.01em] text-muted transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
          aria-expanded={customOpen}
          onClick={() => {
            if (customOpen && editingId !== null) {
              cancelEdit();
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
                  value={customBg}
                  opacity={dock.opacity}
                  onChange={(bg) => applyCustomColors({ bg })}
                  onOpacityChange={(opacity) => onChange({ opacity })}
                />
                <ColorField
                  label="текст"
                  value={customInk}
                  onChange={(ink) => applyCustomColors({ ink })}
                />
                <ColorField
                  label="плитка"
                  value={customSurface}
                  onChange={(surface) => applyCustomColors({ surface })}
                />
                <ColorField
                  label="акцент"
                  value={customAccent}
                  onChange={(accent) => applyCustomColors({ accent })}
                />
              </div>
              <div className="-mx-2.5">
                <Slider
                  label="Непрозрачность"
                  value={dock.opacity}
                  min={0}
                  max={100}
                  suffix="%"
                  onChange={(opacity) => onChange({ opacity })}
                />
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  className={`${dockPrimaryButtonClass} self-start`}
                  disabled={customName.trim().length === 0}
                  onClick={() => {
                    const saved = upsertDockTheme(
                      customName,
                      {
                        bg: customBg,
                        ink: customInk,
                        surface: customSurface,
                        accent: customAccent,
                      },
                      editingId ?? undefined,
                      dock.opacity,
                    );
                    if (!saved) return;
                    beforeEditRef.current = null;
                    setEditingId(null);
                    setCustomThemes(readStoredDockThemes());
                    onChange({
                      customTheme: {
                        bg: saved.bg,
                        ink: saved.ink,
                        surface: saved.surface,
                        accent: saved.accent,
                      },
                      opacity: saved.opacity ?? dock.opacity,
                    });
                    setCustomName("");
                  }}
                >
                  Сохранить
                </button>
                {editingId !== null ? (
                  <button
                    type="button"
                    className={ghostButtonClass}
                    onClick={cancelEdit}
                  >
                    Отмена
                  </button>
                ) : null}
              </div>
            </div>

            {customThemes.length > 0 ? (
              <ul className="m-0 mt-3 flex list-none flex-col gap-1.5 p-0">
                {customThemes.map((item) => {
                  const active = colorsEqual(dock.customTheme, item);
                  return (
                    <li key={item.id} className="flex items-center gap-2">
                      <button
                        type="button"
                        className="flex min-w-0 flex-1 items-center gap-2 rounded-xl border border-line bg-surface px-2.5 py-2 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] aria-pressed:bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-surface)]"
                        aria-pressed={active}
                        onClick={() => {
                          beforeEditRef.current = null;
                          setEditingId(null);
                          setCustomName("");
                          const colors = {
                            bg: item.bg,
                            ink: item.ink,
                            surface: item.surface,
                            accent: item.accent,
                          };
                          syncCustomInputs(colors);
                          onChange({
                            customTheme: colors,
                            ...(typeof item.opacity === "number" ? { opacity: item.opacity } : {}),
                          });
                        }}
                      >
                        <span
                          className="grid h-7 w-[88px] shrink-0 grid-cols-4 overflow-hidden rounded-md border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)] [&_i]:block"
                          aria-hidden="true"
                        >
                          <i style={{ background: item.bg }} />
                          <i style={{ background: item.ink }} />
                          <i style={{ background: item.surface }} />
                          <i style={{ background: item.accent }} />
                        </span>
                        <span className="min-w-0 flex-1 truncate text-[12px] text-ink">
                          {item.name}
                        </span>
                        {typeof item.opacity === "number" ? (
                          <span className="shrink-0 font-mono text-[10px] text-faint">
                            {item.opacity}%
                          </span>
                        ) : null}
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
                            beforeEditRef.current = null;
                            setEditingId(null);
                            setCustomName("");
                          }
                          const list = deleteDockTheme(item.id);
                          setCustomThemes(list);
                          if (active) onChange({ customTheme: null });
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
    </section>
  );
}
