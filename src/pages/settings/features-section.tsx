import { useState } from "react";
import { useLocation, useNavigate } from "react-router";

import { applyFeature, useMainState } from "@entities/app";
import { featureEntry, isHideableNavMode, modeAllowed, visibleFeatures } from "@entities/feature";
import { featureHotkeys } from "@shared/lib/hotkeys";
import { isMode, type FeatureId } from "@shared/model/types";
import { ExpandIcon, FeatureIcon, OpenIcon, SettingsIcon, StoreIcon } from "@shared/ui";
import { tabPath } from "@app/paths";
import { rowButtonClass, settingsCardClass, statusBadgeClass } from "./controls";
import { FeatureSettingsHost } from "./feature-settings-modal";

const VISIBLE_FEATURES = visibleFeatures();

export function FeaturesSection({
  run,
}: {
  run: (action: () => Promise<void>) => void;
}) {
  const state = useMainState();
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const [featuresOpen, setFeaturesOpen] = useState(false);
  const [featureSettings, setFeatureSettings] = useState<FeatureId | null>(null);

  const installedList = VISIBLE_FEATURES.filter((feature) => state.installedFeatures[feature.id]);

  return (
    <section className={`${settingsCardClass} !p-1.5`}>
      <button
        type="button"
        className={rowButtonClass}
        aria-expanded={featuresOpen}
        onClick={() =>
          setFeaturesOpen((open) => {
            if (open) setFeatureSettings(null);
            return !open;
          })
        }
      >
        <span className="text-[13px] tracking-tight text-ink">Фичи</span>
        <span className="flex shrink-0 items-center gap-2">
          <span className="text-[11px] text-faint">
            {installedList.length} / {VISIBLE_FEATURES.length}
          </span>
          <ExpandIcon open={featuresOpen} />
        </span>
      </button>
      {featuresOpen ? (
        <>
          <div className="grid grid-cols-3 gap-2 px-1.5 pt-0.5 pb-2">
            {installedList.map((feature) => {
              const on = state.features[feature.id];
              const settingsOpen = featureSettings === feature.id;
              const entry = featureEntry(feature.id);
              const hasGear =
                featureHotkeys(feature.id).length > 0 ||
                feature.id === "panel" ||
                Boolean(on && entry && isHideableNavMode(entry.mode));
              const openMode =
                on && entry && isMode(entry.mode) && modeAllowed(entry.mode, state.features)
                  ? entry.mode
                  : null;
              return (
                <div
                  key={feature.id}
                  className={
                    on
                      ? "relative min-w-0 rounded-xl border border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))] bg-[linear-gradient(180deg,var(--color-sheen),transparent_55%),var(--color-surface)] transition-[border-color,background-color,opacity] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:opacity-100"
                      : "relative min-w-0 rounded-xl border border-line bg-surface opacity-[0.72] transition-[border-color,background-color,opacity] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:opacity-100"
                  }
                >
                  <button
                    type="button"
                    className="flex min-h-[92px] w-full flex-col items-start gap-2 border-0 bg-transparent p-2.5 text-left text-inherit"
                    aria-pressed={on}
                    title={
                      feature.id === "taskbar"
                        ? "Экран в нижнем меню. Кастомный тулбар и меню Пуск включаются уже на нём"
                        : undefined
                    }
                    onClick={() =>
                      run(async () => {
                        const next = !on;
                        if (!next && pathname === `/main/${feature.id}`) {
                          navigate("/main/home");
                        }
                        await applyFeature(state, feature.id, next);
                      })
                    }
                  >
                    <span className={on ? "inline-flex text-ink" : "inline-flex text-muted"}>
                      <FeatureIcon id={feature.id} />
                    </span>
                    <span className="flex-1 text-[12px] leading-[1.25] tracking-[-0.01em] text-ink">
                      {feature.label}
                    </span>
                    <span className={statusBadgeClass(on)}>{on ? "вкл" : "выкл"}</span>
                  </button>
                  {hasGear ? (
                    <button
                      type="button"
                      className="absolute top-1 right-1 inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
                      title={`Настройки: ${feature.label}`}
                      aria-label={`Настройки: ${feature.label}`}
                      aria-expanded={settingsOpen}
                      aria-pressed={settingsOpen}
                      onClick={() =>
                        setFeatureSettings((current) =>
                          current === feature.id ? null : feature.id,
                        )
                      }
                    >
                      <SettingsIcon />
                    </button>
                  ) : null}
                  {openMode ? (
                    <button
                      type="button"
                      className="absolute right-1.5 bottom-1.5 inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                      title={`Открыть: ${feature.label}`}
                      aria-label={`Открыть: ${feature.label}`}
                      onClick={() => navigate(tabPath(openMode))}
                    >
                      <OpenIcon />
                    </button>
                  ) : null}
                </div>
              );
            })}
          </div>
          <div className="px-1.5 pb-1.5">
            <button
              type="button"
              className="flex w-full items-center justify-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-[12px] text-muted transition-[border-color,background-color,color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] hover:text-ink"
              onClick={() => navigate(tabPath("store"))}
            >
              <StoreIcon />
              Магазин расширений
            </button>
          </div>
          {featureSettings ? (
            <FeatureSettingsHost
              featureId={featureSettings}
              onClose={() => setFeatureSettings(null)}
            />
          ) : null}
        </>
      ) : null}
    </section>
  );
}
