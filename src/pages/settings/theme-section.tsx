import { useState } from "react";

import { applyThemeChoice, useMainState } from "@entities/app";
import {
  applyCustomTheme,
  applyPresetTheme,
  deleteCustomTheme,
  readActiveCustomId,
  readStoredCustomThemes,
  upsertCustomTheme,
  type CustomTheme,
} from "@shared/lib/theme";
import { UI_THEMES, type UiTheme } from "@shared/model/types";
import { ExpandIcon } from "@shared/ui";
import { ColorField, primaryButtonClass, settingsCardClass } from "./controls";

const THEME_SWATCHES: Record<UiTheme, [string, string, string, string]> = {
  graphite: ["#101012", "#f4f4f5", "#2a2a2e", "#d5ddd0"],
  midnight: ["#0c1220", "#e8eefc", "#243049", "#a8c0ff"],
  ember: ["#14100e", "#f6efe8", "#332b25", "#e8c4a0"],
  chalk: ["#f4f4f5", "#18181b", "#d4d4d8", "#3f4a3c"],
};

export function ThemeSection({
  run,
  onError,
}: {
  run: (action: () => Promise<void>) => void;
  onError: (message: string) => void;
}) {
  const state = useMainState();
  const [customOpen, setCustomOpen] = useState(false);
  const [customThemes, setCustomThemes] = useState<CustomTheme[]>(() => readStoredCustomThemes());
  const [activeCustomId, setActiveCustomId] = useState<string | null>(() => readActiveCustomId());
  const [customName, setCustomName] = useState("");
  const [customPanel, setCustomPanel] = useState("#101012");
  const [customInk, setCustomInk] = useState("#f4f4f5");
  const [customLine, setCustomLine] = useState("#2a2a2e");
  const [customSignal, setCustomSignal] = useState("#d5ddd0");

  return (
    <section className={settingsCardClass}>
      <div className="flex items-baseline justify-between gap-3 px-0 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
        <span>тема</span>
        <span className="text-faint">
          {activeCustomId
            ? customThemes.find((item) => item.id === activeCustomId)?.name ?? "своя"
            : UI_THEMES.find((item) => item.id === state.theme)?.label}
        </span>
      </div>
      <div className="mt-1 grid grid-cols-2 gap-2">
        {UI_THEMES.map((item) => {
          const [panel, ink, line, signal] = THEME_SWATCHES[item.id];
          const pressed = !activeCustomId && state.theme === item.id;
          return (
            <button
              key={item.id}
              type="button"
              className="flex flex-col gap-2 rounded-xl border border-line bg-surface p-2.5 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] aria-pressed:bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-surface)] aria-pressed:shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--color-signal)_25%,transparent)] hover:aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))]"
              aria-pressed={pressed}
              onClick={() => {
                applyPresetTheme(item.id);
                setActiveCustomId(null);
                run(() => applyThemeChoice(state, item.id));
              }}
            >
              <span
                className="grid h-9 grid-cols-4 overflow-hidden rounded-lg border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)] [&_i]:block"
                aria-hidden="true"
              >
                <i style={{ background: panel }} />
                <i style={{ background: ink }} />
                <i style={{ background: line }} />
                <i style={{ background: signal }} />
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
          onClick={() => setCustomOpen((open) => !open)}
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
                <ColorField label="фон" value={customPanel} onChange={setCustomPanel} />
                <ColorField label="текст" value={customInk} onChange={setCustomInk} />
                <ColorField label="линия" value={customLine} onChange={setCustomLine} />
                <ColorField label="акцент" value={customSignal} onChange={setCustomSignal} />
              </div>
              <button
                type="button"
                className={`${primaryButtonClass} self-start`}
                disabled={customName.trim().length === 0}
                onClick={() => {
                  const saved = upsertCustomTheme(customName, {
                    panel: customPanel,
                    ink: customInk,
                    line: customLine,
                    signal: customSignal,
                  });
                  if (!saved) {
                    onError("Не удалось сохранить тему");
                    return;
                  }
                  const list = readStoredCustomThemes();
                  setCustomThemes(list);
                  applyCustomTheme(saved);
                  setActiveCustomId(saved.id);
                  setCustomName("");
                }}
              >
                Сохранить
              </button>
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
                        className="inline-flex size-8 shrink-0 items-center justify-center rounded-lg border-0 bg-transparent text-[15px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                        title={`Удалить: ${item.name}`}
                        aria-label={`Удалить: ${item.name}`}
                        onClick={() => {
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
    </section>
  );
}
