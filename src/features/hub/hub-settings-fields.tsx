import {
  applyHubHideToolbar,
  applyHubHidden,
  toggleHubVisibility,
  useMainState,
} from "@entities/app";
import { modeAllowed, visibleCatalog } from "@entities/feature";
import { isMode, type Mode } from "@shared/model/types";
import { EyeIcon, EyeOffIcon, FeatureIcon } from "@shared/ui";

const VISIBLE_CATALOG = visibleCatalog();

export function HubSettingsFields() {
  const state = useMainState();

  const enabledFeatures = VISIBLE_CATALOG.filter(
    (entry) =>
      entry.id !== "hub" &&
      state.features[entry.id] &&
      isMode(entry.mode) &&
      modeAllowed(entry.mode, state.features),
  );

  const hiddenInHubCount = enabledFeatures.filter((entry) =>
    state.hubHidden.includes(entry.id),
  ).length;

  return (
    <div className="flex flex-col gap-3">
      <div className="-mx-1.5">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-3 py-2.5 text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)]"
          aria-pressed={state.hubHideToolbar}
          onClick={() => applyHubHideToolbar(state, !state.hubHideToolbar)}
        >
          <span className="min-w-0">
            <span className="block text-[13px] text-ink">Скрывать включённые в тулбаре</span>
            <span className="mt-1 block text-[12px] leading-relaxed text-faint">
              Не показывать в «Панели» фичи, иконки которых уже отображаются в нижнем тулбаре.
            </span>
          </span>
          <span
            className={`inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[10px] tracking-[0.01em] ${
              state.hubHideToolbar
                ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal"
                : "bg-[var(--color-hover)] text-muted"
            }`}
          >
            {state.hubHideToolbar ? "вкл" : "выкл"}
          </span>
        </button>
      </div>

      <div className="flex flex-col gap-2 border-t border-line pt-3">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[13px] text-ink">Видимость в «Панели»</span>
          {hiddenInHubCount > 0 ? (
            <button
              type="button"
              className="rounded-lg border-0 bg-transparent px-2 py-1 text-[11px] text-muted transition-[background-color,color] duration-150 hover:bg-[var(--color-hover)] hover:text-ink"
              onClick={() => applyHubHidden(state, [])}
            >
              Показать все
            </button>
          ) : null}
        </div>
        <span className="block text-[12px] leading-relaxed text-faint">
          Выберите, какие включённые фичи отображать на экране «Панель».
        </span>
        {enabledFeatures.length === 0 ? (
          <p className="m-0 text-[12px] text-faint">Нет других включённых фич.</p>
        ) : (
          <div className="flex flex-col gap-1">
            {enabledFeatures.map((entry) => {
              const hiddenByToolbar =
                state.hubHideToolbar && !state.navHidden.includes(entry.mode as Mode);
              const isHidden = hiddenByToolbar || state.hubHidden.includes(entry.id);
              return (
                <div
                  key={entry.id}
                  className="flex min-h-9 items-center gap-2 rounded-xl border border-transparent px-2 py-1.5 transition-[background-color] duration-150 hover:bg-[var(--color-hover)]"
                >
                  <span className={`inline-flex text-muted${isHidden ? " opacity-50" : ""}`}>
                    <FeatureIcon id={entry.id} />
                  </span>
                  <span
                    className={`min-w-0 flex-1 truncate text-[13px] ${
                      isHidden ? "text-muted opacity-50" : "text-ink"
                    }`}
                  >
                    {entry.label}
                  </span>
                  {hiddenByToolbar ? (
                    <span className="inline-flex shrink-0 items-center rounded-full bg-[var(--color-hover)] px-2 py-0.5 text-[10px] text-faint">
                      в тулбаре
                    </span>
                  ) : (
                    <button
                      type="button"
                      className={`inline-flex size-7 shrink-0 items-center justify-center rounded-lg border-0 bg-transparent p-0 transition-[background-color,color] duration-150 [&_svg]:size-4 ${
                        isHidden
                          ? "text-faint hover:bg-[var(--color-hover)] hover:text-ink"
                          : "text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                      }`}
                      aria-pressed={isHidden}
                      title={isHidden ? "Показывать в «Панели»" : "Скрыть из «Панели»"}
                      aria-label={
                        isHidden
                          ? `Показывать в «Панели»: ${entry.label}`
                          : `Скрыть из «Панели»: ${entry.label}`
                      }
                      onClick={() => toggleHubVisibility(state, entry.id)}
                    >
                      {isHidden ? <EyeOffIcon /> : <EyeIcon />}
                    </button>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
