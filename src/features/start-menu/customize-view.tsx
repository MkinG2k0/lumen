import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import {
  ColorField,
  Flag,
  Pick,
  Slider,
  dockCardClass,
  dockPrimaryButtonClass,
} from "@features/taskbar/controls";
import { ghostButtonClass } from "@pages/settings/controls";
import { api, desktop } from "@shared/api";
import type {
  DockPrefs,
  DockThemeColors,
  StartMenuCatalogSnapshot,
  StartMenuPin,
  StartMenuPrefs,
} from "@shared/model/types";
import { EditIcon, ExpandIcon } from "@shared/ui";
import { clampStartMenu } from "./model";
import { StartMenuPreview } from "./preview";
import {
  START_MENU_THEMES,
  deleteStartMenuTheme,
  readStoredStartMenuThemes,
  resolveStartMenuThemeColors,
  upsertStartMenuTheme,
  type CustomStartMenuTheme,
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

export function StartMenuCustomizeView({
  prefs,
  dock,
  enabled = true,
  onEnable,
  onChange,
  onToggleOpen,
}: {
  prefs: StartMenuPrefs;
  dock: DockPrefs;
  enabled?: boolean;
  onEnable?: () => void;
  onChange: (next: StartMenuPrefs) => void;
  onToggleOpen: () => void;
}) {
  const live = desktop();
  const [previewSection, setPreviewSection] = useState<"pinned" | "all">("pinned");
  const initialColors = resolveStartMenuThemeColors(prefs, dock);
  const [customOpen, setCustomOpen] = useState(false);
  const [customThemes, setCustomThemes] = useState<CustomStartMenuTheme[]>(() =>
    readStoredStartMenuThemes(),
  );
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
    syncDockTheme: boolean;
  } | null>(null);

  const [catalog, setCatalog] = useState<StartMenuCatalogSnapshot | null>(null);
  const [catalogBusy, setCatalogBusy] = useState(false);
  const [confirmResetPins, setConfirmResetPins] = useState(false);
  const [catalogNote, setCatalogNote] = useState("");
  const resetTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (!live) return;
    let stop = false;
    void api
      .startMenuCatalog(false)
      .then((snap) => {
        if (!stop) setCatalog(snap);
      })
      .catch(() => undefined);

    const subCat = listen<StartMenuCatalogSnapshot>("start-menu-catalog", (event) => {
      if (!stop && event.payload) setCatalog(event.payload);
    });
    const subPins = listen<StartMenuPin[]>("start-menu-pins", (event) => {
      if (!stop && Array.isArray(event.payload)) {
        setCatalog((cur) => (cur ? { ...cur, pins: event.payload } : cur));
      }
    });

    return () => {
      stop = true;
      if (resetTimerRef.current !== null) window.clearTimeout(resetTimerRef.current);
      void subCat.then((drop) => drop());
      void subPins.then((drop) => drop());
    };
  }, [live]);

  const set = (patch: Partial<StartMenuPrefs>) =>
    onChange(clampStartMenu({ ...prefs, ...patch }));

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
    set({ syncDockTheme: false, customTheme: next });
  };

  const cancelEdit = () => {
    if (beforeEditRef.current) {
      const prev = beforeEditRef.current;
      beforeEditRef.current = null;
      syncCustomInputs(resolveStartMenuThemeColors({ ...prev }, dock));
      set({
        theme: prev.theme,
        customTheme: prev.customTheme,
        opacity: prev.opacity,
        syncDockTheme: prev.syncDockTheme,
      });
    }
    setEditingId(null);
    setCustomName("");
  };

  const startEdit = (item: CustomStartMenuTheme) => {
    if (editingId === item.id) {
      cancelEdit();
      return;
    }
    if (!beforeEditRef.current) {
      beforeEditRef.current = {
        theme: prefs.theme,
        customTheme: prefs.customTheme,
        opacity: prefs.opacity,
        syncDockTheme: prefs.syncDockTheme,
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
    set({
      syncDockTheme: false,
      customTheme: colors,
      ...(typeof item.opacity === "number" ? { opacity: item.opacity } : {}),
    });
  };

  const activeCustom = prefs.customTheme
    ? customThemes.find((item) => colorsEqual(prefs.customTheme, item)) ?? null
    : null;
  const activeThemeLabel = prefs.syncDockTheme
    ? "как у тулбара"
    : prefs.customTheme
      ? activeCustom?.name ?? "своя"
      : START_MENU_THEMES.find((item) => item.id === prefs.theme)?.label ?? "Стекло";

  return (
    <div className="flex flex-col gap-2.5">
      {!enabled ? (
        <section className={`${dockCardClass} flex items-center justify-between gap-3 px-3 py-2.5`}>
          <p className="m-0 text-[12px] leading-relaxed text-muted">
            Сейчас клавиша Win открывает стандартный Пуск Windows. Включите перехват, чтобы на Win открывалось это меню.
          </p>
          {onEnable ? (
            <button
              type="button"
              className={`${dockPrimaryButtonClass} shrink-0`}
              onClick={onEnable}
            >
              Включить
            </button>
          ) : null}
        </section>
      ) : null}
      <section className={dockCardClass}>
        <StartMenuPreview
          prefs={prefs}
          dockPrefs={dock}
          section={previewSection}
          catalog={catalog}
          userName={catalog?.userName}
        />
        <div className="flex flex-wrap items-center justify-between gap-2 px-2 pt-2 pb-1">
          <div className="flex items-center gap-1">
            <Pick
              pressed={previewSection === "pinned"}
              label="Закреплено"
              onClick={() => setPreviewSection("pinned")}
            />
            <Pick
              pressed={previewSection === "all"}
              label="Все"
              onClick={() => setPreviewSection("all")}
            />
          </div>
          <button
            type="button"
            className={dockPrimaryButtonClass}
            onClick={onToggleOpen}
          >
            Открыть на экране
          </button>
        </div>
      </section>

      <section className={`${dockCardClass} p-3`}>
        <div className="flex items-baseline justify-between gap-3 px-0 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
          <span>тема меню «Пуск»</span>
          <span className="text-faint">{activeThemeLabel}</span>
        </div>

        <div className="-mx-1.5 mt-1 mb-1">
          <Flag
            label="Как у тулбара"
            on={prefs.syncDockTheme}
            onToggle={() => set({ syncDockTheme: !prefs.syncDockTheme })}
          />
        </div>

        <div className={`mt-1 grid grid-cols-2 gap-2${prefs.syncDockTheme ? " opacity-50" : ""}`}>
          {START_MENU_THEMES.map((item) => {
            const { bg, ink, surface, accent } = item.colors;
            const pressed = !prefs.syncDockTheme && !prefs.customTheme && prefs.theme === item.id;
            return (
              <button
                key={item.id}
                type="button"
                className="flex flex-col gap-2 rounded-xl border border-line bg-surface p-2.5 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] aria-pressed:bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-surface)] aria-pressed:shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--color-signal)_25%,transparent)]"
                aria-pressed={pressed}
                onClick={() => {
                  beforeEditRef.current = null;
                  setEditingId(null);
                  setCustomName("");
                  syncCustomInputs(item.colors);
                  set({ syncDockTheme: false, theme: item.id, customTheme: null });
                }}
              >
                <span
                  className="grid h-8 grid-cols-4 overflow-hidden rounded-lg border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)] [&_i]:block"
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
                    opacity={prefs.opacity}
                    onChange={(bg) => applyCustomColors({ bg })}
                    onOpacityChange={(opacity) => set({ opacity })}
                  />
                  <ColorField
                    label="текст"
                    value={customInk}
                    onChange={(ink) => applyCustomColors({ ink })}
                  />
                  <ColorField
                    label="карточки"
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
                    value={prefs.opacity}
                    min={35}
                    max={100}
                    suffix="%"
                    onChange={(opacity) => set({ opacity })}
                  />
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    className={`${dockPrimaryButtonClass} self-start`}
                    disabled={customName.trim().length === 0}
                    onClick={() => {
                      const saved = upsertStartMenuTheme(
                        customName,
                        {
                          bg: customBg,
                          ink: customInk,
                          surface: customSurface,
                          accent: customAccent,
                        },
                        editingId ?? undefined,
                        prefs.opacity,
                      );
                      if (!saved) return;
                      beforeEditRef.current = null;
                      setEditingId(null);
                      setCustomThemes(readStoredStartMenuThemes());
                      set({
                        syncDockTheme: false,
                        customTheme: {
                          bg: saved.bg,
                          ink: saved.ink,
                          surface: saved.surface,
                          accent: saved.accent,
                        },
                        opacity: saved.opacity ?? prefs.opacity,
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
                    const active = !prefs.syncDockTheme && colorsEqual(prefs.customTheme, item);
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
                            set({
                              syncDockTheme: false,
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
                            const list = deleteStartMenuTheme(item.id);
                            setCustomThemes(list);
                            if (active) set({ customTheme: null });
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

      <section className={dockCardClass}>
        <p className="px-2.5 pt-1.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
          форма и размеры
        </p>
        <Slider
          label="Ширина"
          value={prefs.width}
          min={540}
          max={880}
          suffix="px"
          onChange={(width) => set({ width })}
        />
        <Slider
          label="Высота"
          value={prefs.height}
          min={420}
          max={760}
          suffix="px"
          onChange={(height) => set({ height })}
        />
        <Slider
          label="Скругление"
          value={prefs.radius}
          min={8}
          max={36}
          suffix="px"
          onChange={(radius) => set({ radius })}
        />
        <Slider
          label="Непрозрачность"
          value={prefs.opacity}
          min={35}
          max={100}
          suffix="%"
          onChange={(opacity) => set({ opacity })}
        />
        <Slider
          label="Размер иконок"
          value={prefs.iconSize}
          min={28}
          max={48}
          suffix="px"
          onChange={(iconSize) => set({ iconSize })}
        />
        <Slider
          label="Отступ от края"
          value={prefs.margin}
          min={0}
          max={36}
          suffix="px"
          onChange={(margin) => set({ margin })}
        />
        <div className="flex items-center gap-2 px-2.5 py-1.5">
          <span className="w-[148px] shrink-0 text-[12px] text-ink">Колонок</span>
          <div className="flex gap-1">
            {[5, 6, 7].map((cols) => (
              <Pick
                key={cols}
                pressed={prefs.pinnedCols === cols}
                label={String(cols)}
                onClick={() => set({ pinnedCols: cols })}
              />
            ))}
          </div>
        </div>
        <div className="flex items-center gap-2 px-2.5 py-1.5">
          <span className="w-[148px] shrink-0 text-[12px] text-ink">Свёрнутых рядов</span>
          <div className="flex gap-1">
            {[2, 3, 4].map((rows) => (
              <Pick
                key={rows}
                pressed={prefs.collapsedRows === rows}
                label={String(rows)}
                onClick={() => set({ collapsedRows: rows })}
              />
            ))}
          </div>
        </div>
        <div className="flex items-center gap-2 px-2.5 py-1.5">
          <span className="w-[148px] shrink-0 text-[12px] text-ink">Позиция</span>
          <div className="flex gap-1">
            <Pick
              pressed={prefs.align === "center"}
              label="По центру"
              onClick={() => set({ align: "center" })}
            />
            <Pick
              pressed={prefs.align === "start"}
              label="У кнопки Пуск"
              onClick={() => set({ align: "start" })}
            />
          </div>
        </div>
        <Flag
          label="Размытие фона"
          on={prefs.blur}
          onToggle={() => set({ blur: !prefs.blur })}
        />
      </section>

      <section className={dockCardClass}>
        <p className="px-2.5 pt-1.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
          разделы и элементы
        </p>
        <div className="flex items-center gap-2 px-2.5 py-1.5">
          <span className="w-[148px] shrink-0 text-[12px] text-ink">Вид «Все»</span>
          <div className="flex flex-wrap gap-1">
            <Pick
              pressed={prefs.allView === "categories"}
              label="Категории"
              onClick={() => set({ allView: "categories" })}
            />
            <Pick
              pressed={prefs.allView === "grid"}
              label="Сетка"
              onClick={() => set({ allView: "grid" })}
            />
            <Pick
              pressed={prefs.allView === "list"}
              label="Список"
              onClick={() => set({ allView: "list" })}
            />
          </div>
        </div>
        <Flag
          label="Кнопка «Рекомендуемые»"
          on={prefs.showRecommended}
          onToggle={() => set({ showRecommended: !prefs.showRecommended })}
        />
        <Flag
          label="Переключатель «Вид»"
          on={prefs.showViewSwitch}
          onToggle={() => set({ showViewSwitch: !prefs.showViewSwitch })}
        />
        <Flag
          label="Раздел «Все»"
          on={prefs.showAllSection}
          onToggle={() => set({ showAllSection: !prefs.showAllSection })}
        />
        <Flag
          label="Строка поиска сверху"
          on={prefs.showSearch}
          onToggle={() => set({ showSearch: !prefs.showSearch })}
        />
        {live ? (
          <div className="mt-1.5 flex flex-wrap items-center gap-2 border-t border-line px-2.5 pt-2.5 pb-1">
            <button
              type="button"
              className={ghostButtonClass}
              disabled={catalogBusy}
              onClick={() => {
                setCatalogBusy(true);
                setCatalogNote("");
                void api
                  .startMenuCatalog(true)
                  .then((snap) => {
                    setCatalog(snap);
                    setCatalogNote(`Найдено приложений: ${snap.apps.length}`);
                  })
                  .catch(() => {
                    setCatalogNote("Не удалось обновить каталог");
                  })
                  .finally(() => setCatalogBusy(false));
              }}
            >
              {catalogBusy ? "Обновляем…" : "Обновить приложения"}
            </button>
            <button
              type="button"
              className={ghostButtonClass}
              disabled={catalogBusy}
              onClick={() => {
                if (!confirmResetPins) {
                  setConfirmResetPins(true);
                  if (resetTimerRef.current !== null) window.clearTimeout(resetTimerRef.current);
                  resetTimerRef.current = window.setTimeout(() => {
                    resetTimerRef.current = null;
                    setConfirmResetPins(false);
                  }, 4000);
                  return;
                }
                setConfirmResetPins(false);
                if (resetTimerRef.current !== null) {
                  window.clearTimeout(resetTimerRef.current);
                  resetTimerRef.current = null;
                }
                setCatalogBusy(true);
                void api
                  .startMenuResetPins()
                  .then((pins) => {
                    setCatalog((cur) => (cur ? { ...cur, pins } : cur));
                    setCatalogNote("Закрепления сброшены");
                  })
                  .catch(() => {
                    setCatalogNote("Не удалось сбросить закрепления");
                  })
                  .finally(() => setCatalogBusy(false));
              }}
            >
              {confirmResetPins ? "Подтвердить сброс" : "Сбросить закреплённые"}
            </button>
            {catalogNote ? (
              <span className="text-[11px] text-faint">{catalogNote}</span>
            ) : null}
          </div>
        ) : null}
      </section>

      <section className={dockCardClass}>
        <p className="px-2.5 pt-1.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
          нижняя панель и профиль
        </p>
        <label className="flex items-center gap-2 px-2.5 py-1.5">
          <span className="w-[148px] shrink-0 text-[12px] text-ink">Имя профиля</span>
          <input
            type="text"
            spellCheck={false}
            placeholder="Из учётной записи"
            value={prefs.profileName}
            onChange={(event) => set({ profileName: event.target.value })}
            className="min-w-0 flex-1 rounded-lg border border-line bg-surface px-2.5 py-1 text-[12px] text-ink outline-none placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          />
        </label>
        <div className="px-2.5 py-1">
          <ColorField
            label="Цвет аватара"
            value={prefs.avatarColor}
            onChange={(avatarColor) => set({ avatarColor })}
          />
        </div>
        <Flag
          label="Загрузки"
          on={prefs.quickDownloads}
          onToggle={() => set({ quickDownloads: !prefs.quickDownloads })}
        />
        <Flag
          label="Параметры"
          on={prefs.quickSettings}
          onToggle={() => set({ quickSettings: !prefs.quickSettings })}
        />
        <Flag
          label="Проводник"
          on={prefs.quickExplorer}
          onToggle={() => set({ quickExplorer: !prefs.quickExplorer })}
        />
        <Flag
          label="Документы"
          on={prefs.quickDocuments}
          onToggle={() => set({ quickDocuments: !prefs.quickDocuments })}
        />
        <Flag
          label="Изображения"
          on={prefs.quickPictures}
          onToggle={() => set({ quickPictures: !prefs.quickPictures })}
        />
      </section>
    </div>
  );
}
