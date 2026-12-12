import { useMemo, useState } from "react";
import { useNavigate } from "react-router";

import {
  applyFeature,
  applyInstallExtension,
  applyUninstallExtension,
  toggleNavVisibility,
  useMainState,
} from "@entities/app";
import {
  FEATURE_CATEGORY_LABELS,
  dependentsOf,
  integratesWith,
  isHideableNavMode,
  visibleCatalog,
  type FeatureCategory,
  type FeatureEntry,
} from "@entities/feature";
import { featureHotkeys } from "@shared/lib/hotkeys";
import { isMode, type Mode } from "@shared/model/types";
import { EyeIcon, EyeOffIcon, FeatureIcon, SettingsIcon } from "@shared/ui";
import { tabPath } from "@app/paths";
import {
  primaryButtonClass,
  settingsCardClass,
  settingsInputClass,
  statusBadgeClass,
} from "@pages/settings/controls";

type TierFilter = "all" | "store" | "default" | "installed";

const TIER_FILTERS: { id: TierFilter; label: string }[] = [
  { id: "all", label: "Все" },
  { id: "store", label: "Каталог" },
  { id: "default", label: "Базовый пакет" },
  { id: "installed", label: "Установлено" },
];

const VISIBLE_CATALOG = visibleCatalog();
const CATEGORIES = Array.from(new Set(VISIBLE_CATALOG.map((entry) => entry.category)));

export function StorePage() {
  const state = useMainState();
  const navigate = useNavigate();
  const [query, setQuery] = useState("");
  const [tierFilter, setTierFilter] = useState<TierFilter>("all");
  const [categoryFilter, setCategoryFilter] = useState<FeatureCategory | "all">("all");
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState("");

  const installedCount = useMemo(
    () => VISIBLE_CATALOG.filter((entry) => state.installedFeatures[entry.id]).length,
    [state.installedFeatures],
  );

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return VISIBLE_CATALOG.filter((entry) => {
      const installed = Boolean(state.installedFeatures[entry.id]);
      if (tierFilter === "store" && entry.tier !== "store") return false;
      if (tierFilter === "default" && entry.tier !== "default") return false;
      if (tierFilter === "installed" && !installed) return false;
      if (categoryFilter !== "all" && entry.category !== categoryFilter) return false;
      if (!q) return true;
      const hay = [
        entry.label,
        entry.id,
        entry.summary,
        FEATURE_CATEGORY_LABELS[entry.category],
        ...entry.requirements,
      ]
        .join(" ")
        .toLowerCase();
      return hay.includes(q);
    });
  }, [categoryFilter, query, state.installedFeatures, tierFilter]);

  const runAction = async (id: string, action: () => Promise<void>) => {
    setError("");
    setBusyId(id);
    try {
      await action();
    } catch (reason: unknown) {
      setError(reason instanceof Error ? reason.message : "Действие не выполнилось");
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <section className={`${settingsCardClass} flex flex-col gap-2.5`}>
        <div className="flex items-baseline justify-between gap-2">
          <div>
            <h1 className="m-0 text-[14px] font-medium tracking-tight text-ink">
              Магазин расширений
            </h1>
            <p className="m-0 mt-0.5 text-[11px] text-muted">
              Установлено {installedCount} из {VISIBLE_CATALOG.length} · базовый пакет всегда под рукой,
              остальное доустанавливается по необходимости.
            </p>
          </div>
        </div>

        <input
          className={settingsInputClass}
          aria-label="Поиск расширений"
          placeholder="Поиск по названию, категории или требованиям..."
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />

        <div className="flex flex-wrap gap-1">
          {TIER_FILTERS.map((item) => (
            <button
              key={item.id}
              type="button"
              className="rounded-lg border border-transparent bg-surface px-2.5 py-1 text-[11px] text-muted transition-[background-color,color,border-color] duration-150 hover:text-ink aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))] aria-pressed:bg-raised aria-pressed:text-ink"
              aria-pressed={tierFilter === item.id}
              onClick={() => setTierFilter(item.id)}
            >
              {item.label}
            </button>
          ))}
        </div>

        <div className="flex flex-wrap gap-1">
          <button
            type="button"
            className="rounded-full border border-transparent bg-transparent px-2 py-0.5 text-[11px] text-faint hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink"
            aria-pressed={categoryFilter === "all"}
            onClick={() => setCategoryFilter("all")}
          >
            Все категории
          </button>
          {CATEGORIES.map((category) => (
            <button
              key={category}
              type="button"
              className="rounded-full border border-transparent bg-transparent px-2 py-0.5 text-[11px] text-faint hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink"
              aria-pressed={categoryFilter === category}
              onClick={() => setCategoryFilter(category)}
            >
              {FEATURE_CATEGORY_LABELS[category]}
            </button>
          ))}
        </div>
      </section>

      {error ? (
        <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)] bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 text-[12px] leading-relaxed text-muted">{error}</p>
        </section>
      ) : null}

      {visible.length === 0 ? (
        <section className={settingsCardClass}>
          <p className="m-0 text-[12px] text-muted">
            По этому фильтру расширений не найдено.
          </p>
        </section>
      ) : (
        <div className="flex flex-col gap-2">
          {visible.map((entry) => {
            const navMode = isHideableNavMode(entry.mode) ? entry.mode : null;
            const hiddenInNav = navMode ? state.navHidden.includes(navMode) : false;
            return (
              <ExtensionCard
                key={entry.id}
                entry={entry}
                installed={Boolean(state.installedFeatures[entry.id])}
                enabled={Boolean(state.features[entry.id])}
                busy={busyId === entry.id}
                navMode={navMode}
                hiddenInNav={hiddenInNav}
                blockingDependents={dependentsOf(entry.id).filter(
                  (dep) => state.installedFeatures[dep.id],
                )}
                onInstall={() =>
                  void runAction(entry.id, async () => {
                    await applyInstallExtension(state, entry.id);
                    state.say(`${entry.label}: установлено`);
                  })
                }
                onUninstall={() =>
                  void runAction(entry.id, async () => {
                    await applyUninstallExtension(state, entry.id);
                    state.say(`${entry.label}: удалено`);
                  })
                }
                onToggle={() =>
                  void runAction(entry.id, async () => {
                    await applyFeature(state, entry.id, !state.features[entry.id]);
                  })
                }
                onToggleNav={() => {
                  if (!navMode) return;
                  const hidden = toggleNavVisibility(state, navMode);
                  state.say(
                    hidden
                      ? `${entry.label}: скрыто в тулбаре`
                      : `${entry.label}: показано в тулбаре`,
                  );
                }}
                onOpen={() => {
                  if (isMode(entry.mode)) navigate(tabPath(entry.mode));
                }}
                onSettings={() => state.setFeatureSettings(entry.id)}
              />
            );
          })}
        </div>
      )}

      <p className="m-0 px-1 pt-0.5 text-[11px] leading-relaxed text-faint">
        Сейчас расширения поставляются встроенными модулями (runtime: builtin). Внешние
        скачиваемые пакеты подключатся к этому же каталогу и Host API.
      </p>
    </div>
  );
}

function ExtensionCard({
  entry,
  installed,
  enabled,
  busy,
  navMode,
  hiddenInNav,
  blockingDependents,
  onInstall,
  onUninstall,
  onToggle,
  onToggleNav,
  onOpen,
  onSettings,
}: {
  entry: FeatureEntry;
  installed: boolean;
  enabled: boolean;
  busy: boolean;
  navMode: Mode | null;
  hiddenInNav: boolean;
  blockingDependents: FeatureEntry[];
  onInstall: () => void;
  onUninstall: () => void;
  onToggle: () => void;
  onToggleNav: () => void;
  onOpen: () => void;
  onSettings: () => void;
}) {
  const integrations = integratesWith(entry.id);
  const showNavToggle = installed && enabled && Boolean(navMode);
  const hasGear =
    installed && (featureHotkeys(entry.id).length > 0 || entry.id === "panel" || showNavToggle);
  const canOpen = installed && enabled && isMode(entry.mode);
  const blockedReason =
    blockingDependents.length > 0
      ? `Нужно для: ${blockingDependents.map((item) => item.label).join(", ")}`
      : undefined;

  return (
    <article
      className={
        enabled
          ? "rounded-[14px] border border-[color-mix(in_srgb,var(--color-signal)_34%,var(--color-line))] bg-[linear-gradient(180deg,var(--color-sheen),transparent_48%),var(--color-surface)] p-3"
          : "rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_48%),var(--color-surface)] p-3"
      }
    >
      <div className="flex items-start gap-2.5">
        <span
          className={`mt-0.5 inline-flex size-8 shrink-0 items-center justify-center rounded-xl border border-line bg-panel ${enabled ? "text-signal" : installed ? "text-ink" : "text-muted"}`}
        >
          <FeatureIcon id={entry.id} />
        </span>

        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5">
            <h2 className="m-0 text-[13px] font-medium tracking-tight text-ink">
              {entry.label}
            </h2>
            <span className="rounded-full bg-[var(--color-hover)] px-2 py-px text-[10px] text-faint">
              {FEATURE_CATEGORY_LABELS[entry.category]}
            </span>
            {entry.tier === "default" ? (
              <span className="rounded-full bg-[var(--color-hover)] px-2 py-px text-[10px] text-muted">
                база
              </span>
            ) : null}
            <span className={statusBadgeClass(enabled)}>
              {!installed ? "не установлено" : enabled ? "вкл" : "выкл"}
            </span>
            {installed && enabled && hiddenInNav ? (
              <span className="rounded-full bg-[var(--color-hover)] px-2 py-px text-[10px] text-muted">
                скрыто в тулбаре
              </span>
            ) : null}
          </div>

          <p className="m-0 mt-1 text-[12px] leading-relaxed text-muted">{entry.summary}</p>

          {integrations.length > 0 || entry.requirements.length > 0 ? (
            <div className="mt-2 flex flex-col gap-1 text-[11px] text-faint">
              {integrations.length > 0 ? (
                <span>
                  Интеграция: {integrations.map((item) => item.label).join(", ")}
                </span>
              ) : null}
              {entry.requirements.length > 0 ? (
                <span>Требуется: {entry.requirements.join(" · ")}</span>
              ) : null}
            </div>
          ) : null}
        </div>
      </div>

      <div className="mt-2.5 flex flex-wrap items-center gap-1.5 border-t border-line pt-2.5">
        {!installed ? (
          <button
            type="button"
            className={primaryButtonClass}
            disabled={busy}
            onClick={onInstall}
          >
            {busy ? "Установка…" : "Установить"}
          </button>
        ) : (
          <>
            <button
              type="button"
              className={primaryButtonClass}
              disabled={busy}
              onClick={onToggle}
            >
              {enabled ? "Выключить" : "Включить"}
            </button>
            {canOpen ? (
              <button
                type="button"
                className="inline-flex items-center justify-center rounded-[10px] border border-transparent bg-transparent px-2.5 py-[7px] text-[12px] text-muted transition-[background-color,color] duration-150 hover:bg-[var(--color-hover)] hover:text-ink"
                onClick={onOpen}
              >
                Открыть
              </button>
            ) : null}
            {entry.tier === "store" ? (
              <button
                type="button"
                className="inline-flex items-center justify-center rounded-[10px] border border-transparent bg-transparent px-2.5 py-[7px] text-[12px] text-faint transition-[background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink disabled:opacity-45"
                disabled={busy || Boolean(blockedReason)}
                title={blockedReason}
                onClick={onUninstall}
              >
                Удалить
              </button>
            ) : null}
          </>
        )}

        {showNavToggle || hasGear ? (
          <div className="ml-auto flex items-center gap-1">
            {showNavToggle ? (
              <button
                type="button"
                className={`inline-flex h-[28px] items-center gap-1.5 rounded-[8px] border px-2 text-[11px] transition-[background-color,color,border-color] duration-150 [&_svg]:size-3.5 ${
                  hiddenInNav
                    ? "border-line bg-[var(--color-hover)] text-ink enabled:hover:bg-[var(--color-hover-strong)]"
                    : "border-transparent bg-transparent text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                }`}
                aria-pressed={hiddenInNav}
                title={
                  hiddenInNav
                    ? "Показывать в тулбаре на главной"
                    : "Не отображать в тулбаре на главной"
                }
                aria-label={
                  hiddenInNav
                    ? `Показывать в тулбаре на главной: ${entry.label}`
                    : `Не отображать в тулбаре на главной: ${entry.label}`
                }
                onClick={onToggleNav}
              >
                {hiddenInNav ? <EyeOffIcon /> : <EyeIcon />}
                <span>{hiddenInNav ? "Скрыто" : "В тулбаре"}</span>
              </button>
            ) : null}
            {hasGear ? (
              <button
                type="button"
                className="inline-flex size-[28px] items-center justify-center rounded-[8px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                title={`Настройки: ${entry.label}`}
                aria-label={`Настройки: ${entry.label}`}
                onClick={onSettings}
              >
                <SettingsIcon />
              </button>
            ) : null}
          </div>
        ) : null}
      </div>
    </article>
  );
}
