import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { StartMenuCustomizeView, type StartMenuPrefs } from "@features/start-menu";
import { api, desktop } from "@shared/api";
import { EditIcon } from "@shared/ui";
import { EdgePick, Flag, Pick, PlacePick, Slider, ToggleRow, dockCardClass, dockPrimaryButtonClass } from "./controls";
import { DockFeaturesSection } from "./features-section";
import { SAMPLE_DOCK, clampDock, type DockPrefs, type DockSnapshot } from "./model";
import { EdgePreview } from "./preview";
import { DockThemeSection } from "./theme-section";

const DOCK_SECTIONS = [
  { id: "position", label: "Расположение" },
  { id: "appearance", label: "Оформление" },
  { id: "items", label: "Элементы" },
  { id: "behavior", label: "Поведение" },
] as const;

const sectionHeadingClass = "m-0 px-2.5 pt-1.5 pb-1 text-[12px] font-semibold text-ink";
const segmentClass =
  "rounded-lg px-2 py-1.5 text-[12px] font-medium text-muted hover:text-ink aria-pressed:bg-[var(--color-hover)] aria-pressed:text-signal focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-signal";

export function TaskbarView({
  shown,
  busy,
  onShown,
  menu,
  menuBusy,
  onMenu,
  dock,
  onDock,
  startMenu,
  onStartMenu,
  onToggleStartMenu,
}: {
  shown: boolean;
  busy: boolean;
  onShown: (value: boolean) => void;
  menu: boolean;
  menuBusy: boolean;
  onMenu: (value: boolean) => void;
  dock: DockPrefs;
  onDock: (value: DockPrefs) => void;
  startMenu: StartMenuPrefs;
  onStartMenu: (value: StartMenuPrefs) => void;
  onToggleStartMenu: () => void;
}) {
  const [snap, setSnap] = useState<DockSnapshot>(SAMPLE_DOCK);
  const [hidden, setHidden] = useState(false);
  const [subTab, setSubTab] = useState<"dock" | "start">("dock");
  const [section, setSection] = useState<(typeof DOCK_SECTIONS)[number]["id"]>("position");
  const dockRef = useRef(dock);
  dockRef.current = dock;
  const activeAdjustersRef = useRef(0);
  const hidePreviewTimerRef = useRef<number | null>(null);

  const clearHidePreviewTimer = () => {
    if (hidePreviewTimerRef.current !== null) {
      window.clearTimeout(hidePreviewTimerRef.current);
      hidePreviewTimerRef.current = null;
    }
  };

  const hideZonePreviewNow = () => {
    clearHidePreviewTimer();
    activeAdjustersRef.current = 0;
    void api.dockRevealZonePreview(false, 0, 0).catch(() => undefined);
  };

  const showZonePreview = (zone: number, width: number, transient: boolean) => {
    clearHidePreviewTimer();
    const z = Math.min(1000, Math.max(1, Math.round(zone)));
    const w = Math.min(500, Math.max(10, Math.round(width)));
    void api.dockRevealZonePreview(true, z, w).catch(() => undefined);
    if (transient) {
      hidePreviewTimerRef.current = window.setTimeout(() => {
        hidePreviewTimerRef.current = null;
        void api.dockRevealZonePreview(false, 0, 0).catch(() => undefined);
      }, 900);
    }
  };

  const startZonePreview = () => {
    activeAdjustersRef.current += 1;
    showZonePreview(dockRef.current.revealZone, dockRef.current.revealWidth, false);
  };

  const updateZonePreview = (zone: number, width: number) => {
    showZonePreview(zone, width, activeAdjustersRef.current <= 0);
  };

  const endZonePreview = () => {
    activeAdjustersRef.current = Math.max(0, activeAdjustersRef.current - 1);
    if (activeAdjustersRef.current > 0) return;
    clearHidePreviewTimer();
    hidePreviewTimerRef.current = window.setTimeout(() => {
      hidePreviewTimerRef.current = null;
      void api.dockRevealZonePreview(false, 0, 0).catch(() => undefined);
    }, 500);
  };

  useEffect(() => {
    if (subTab !== "dock" || section !== "behavior" || !dock.autoHide) {
      hideZonePreviewNow();
    }
  }, [subTab, section, dock.autoHide]);

  useEffect(() => {
    const onBlur = () => hideZonePreviewNow();
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("blur", onBlur);
      hideZonePreviewNow();
    };
  }, []);

  useEffect(() => {
    if (!desktop() || subTab !== "dock") return;
    let stop = false;
    let snapBusy = false;
    const tick = () => {
      if (snapBusy) return;
      snapBusy = true;
      void api
        .dockSnapshot()
        .then((next) => {
          if (!stop) setSnap(next);
        })
        .catch(() => undefined)
        .finally(() => {
          snapBusy = false;
        });
    };
    tick();
    const id = window.setInterval(tick, 900);
    const unlisten = listen("dock-tray-changed", () => {
      if (!stop) tick();
    });
    const unlistenApps = listen("dock-apps-changed", () => {
      if (!stop) tick();
    });
    return () => {
      stop = true;
      window.clearInterval(id);
      void unlisten.then((drop) => drop());
      void unlistenApps.then((drop) => drop());
    };
  }, [subTab]);

  const set = (patch: Partial<DockPrefs>) => {
    const next = clampDock({ ...dock, ...patch });
    dockRef.current = next;
    onDock(next);
  };

  const showHiddenControl = dock.tray && !dock.trayHidden && snap.tray.some((icon) => icon.hidden);
  const openEditor = () => {
    if (desktop()) {
      void api.dockEditorOpen().catch(() => undefined);
    } else {
      window.open("?dock-editor=1", "_blank");
    }
  };

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div role="group" aria-label="Настройки оболочки" className="flex gap-0.5 rounded-xl border border-line bg-surface p-0.5">
          <button type="button" className={segmentClass} aria-pressed={subTab === "dock"} onClick={() => setSubTab("dock")}>
            Тулбар
          </button>
          <button type="button" className={segmentClass} aria-pressed={subTab === "start"} onClick={() => setSubTab("start")}>
            Меню «Пуск»
          </button>
        </div>
        <button type="button" className={dockPrimaryButtonClass} onClick={openEditor}>
          <EditIcon />
          Открыть редактор
        </button>
      </div>

      {subTab === "start" ? (
        <>
          <ToggleRow
            pressed={!menu}
            busy={menuBusy}
            title="Открывать меню Lumen клавишей Win"
            detail={menu ? "Сейчас открывается меню «Пуск» Windows." : "Сочетания с клавишей Win работают как обычно."}
            onToggle={() => onMenu(!menu)}
          />
          <StartMenuCustomizeView
            prefs={startMenu}
            dock={dock}
            onChange={onStartMenu}
            onToggleOpen={onToggleStartMenu}
          />
        </>
      ) : (
        <>
          <ToggleRow
            pressed={!shown}
            busy={busy}
            title="Заменять панель задач Windows"
            detail={shown ? "Сейчас видна панель Windows." : "После выхода из Lumen панель Windows возвращается."}
            onToggle={() => onShown(!shown)}
          />

          <section aria-labelledby="toolbar-preview-heading" className="rounded-xl border border-line bg-panel p-1.5">
            <div className="flex min-h-8 flex-wrap items-center justify-between gap-x-2 gap-y-1 px-2 pb-1">
              <h2 id="toolbar-preview-heading" className="m-0 text-[12px] font-semibold text-ink">
                Предпросмотр тулбара
              </h2>
              {showHiddenControl ? (
                <button
                  type="button"
                  className={segmentClass}
                  aria-pressed={hidden}
                  onClick={() => setHidden((open) => !open)}
                >
                  Скрытые значки
                </button>
              ) : null}
            </div>
            <EdgePreview dock={dock} snap={snap} hidden={showHiddenControl && hidden} />
          </section>

          <div
            role="group"
            aria-label="Настройки тулбара"
            className="grid grid-cols-2 gap-0.5 rounded-xl border border-line bg-surface p-0.5 min-[400px]:grid-cols-4"
          >
            {DOCK_SECTIONS.map(({ id, label }) => (
              <button
                key={id}
                type="button"
                className={segmentClass}
                aria-pressed={section === id}
                onClick={() => setSection(id)}
              >
                {label}
              </button>
            ))}
          </div>

          <div hidden={section !== "position"}>
            <section aria-labelledby="toolbar-position-heading" className={dockCardClass}>
              <h2 id="toolbar-position-heading" className={sectionHeadingClass}>Положение на экране</h2>
              <EdgePick
                label="Край экрана"
                value={dock.appsEdge}
                onChange={(appsEdge) => set({ appsEdge })}
              />
              <PlacePick
                value={dock.toolsPlace}
                onChange={(toolsPlace) => set({ toolsPlace })}
              />
              <div className="grid gap-1.5 px-2.5 py-1.5 min-[400px]:grid-cols-[128px_1fr] min-[400px]:items-center">
                <span className="text-[12px] text-ink">Монитор</span>
                <div className="flex flex-wrap gap-1">
                  <Pick
                    pressed={dock.monitor === "primary"}
                    label="Основной"
                    onClick={() => set({ monitor: "primary" })}
                  />
                  <Pick
                    pressed={dock.monitor === "cursor"}
                    label="Под курсором"
                    onClick={() => set({ monitor: "cursor" })}
                  />
                </div>
              </div>
            </section>
          </div>

          <div hidden={section !== "appearance"}>
            <DockThemeSection dock={dock} onChange={set} />
            <section aria-labelledby="toolbar-shape-heading" className={`${dockCardClass} mt-2.5`}>
              <h2 id="toolbar-shape-heading" className={sectionHeadingClass}>Форма и размеры</h2>
              <div className="flex items-center justify-between gap-2 px-2.5 py-1.5">
                <label htmlFor="dock-style-select" className="min-w-0 text-[12px] text-ink">
                  Режим панели
                </label>
                <select
                  id="dock-style-select"
                  value={dock.style}
                  onChange={(event) =>
                    set({ style: event.target.value === "notch" ? "notch" : "floating" })
                  }
                  className="h-7 max-w-[65%] cursor-pointer rounded-md border border-[color-mix(in_srgb,var(--color-ink)_14%,transparent)] bg-[color-mix(in_srgb,var(--color-ink)_5%,transparent)] px-2 text-[12px] text-ink outline-none transition-colors hover:border-[color-mix(in_srgb,var(--color-ink)_24%,transparent)] focus:border-signal"
                >
                  <option value="floating" className="bg-[#18181b] text-[#f4f4f5]">
                    Плавающая панель
                  </option>
                  <option value="notch" className="bg-[#18181b] text-[#f4f4f5]">
                    Привязанная к краю
                  </option>
                </select>
              </div>
              <Slider
                label="Толщина панели"
                value={dock.height}
                min={40}
                max={72}
                onChange={(height) => set({ height })}
              />
              <Slider
                label="Размер значков"
                value={dock.icon}
                min={16}
                max={32}
                onChange={(icon) => set({ icon })}
              />
              <Slider
                label="Скругление"
                value={dock.radius}
                min={0}
                max={36}
                onChange={(radius) => set({ radius })}
              />
              <Slider
                label="Непрозрачность"
                value={dock.opacity}
                min={0}
                max={100}
                suffix="%"
                onChange={(opacity) => set({ opacity })}
              />
              {dock.style === "floating" ? (
                <Slider
                  label="Отступ от края"
                  value={dock.margin}
                  min={0}
                  max={32}
                  onChange={(margin) => set({ margin })}
                />
              ) : null}
              <Slider
                label="Между значками"
                value={dock.gap}
                min={0}
                max={16}
                onChange={(gap) => set({ gap })}
              />
              <Flag
                label="Размытие фона"
                on={dock.blur}
                onToggle={() => set({ blur: !dock.blur })}
              />
            </section>
          </div>

          <div hidden={section !== "items"}>
            <section aria-labelledby="toolbar-items-heading" className={dockCardClass}>
              <h2 id="toolbar-items-heading" className={sectionHeadingClass}>Кнопки и системные значки</h2>
              <Flag
                label="Кнопка «Пуск»"
                on={dock.start}
                onToggle={() => set({ start: !dock.start })}
              />
              <Flag
                label="Кнопка поиска"
                on={dock.search}
                onToggle={() => set({ search: !dock.search })}
              />
              <Flag label="Язык" on={dock.lang} onToggle={() => set({ lang: !dock.lang })} />
              <Flag
                label="Сеть"
                on={dock.network}
                onToggle={() => set({ network: !dock.network })}
              />
              <Flag
                label="Звук"
                on={dock.volume}
                onToggle={() => set({ volume: !dock.volume })}
              />
              <Flag
                label="Значки трея"
                on={dock.tray}
                onToggle={() => set({ tray: !dock.tray })}
              />
              {dock.tray ? (
                <Flag
                  label="Показывать скрытые значки в панели"
                  on={dock.trayHidden}
                  onToggle={() => set({ trayHidden: !dock.trayHidden })}
                />
              ) : null}
            </section>
            <section aria-labelledby="toolbar-clock-heading" className={`${dockCardClass} my-2.5`}>
              <h2 id="toolbar-clock-heading" className={sectionHeadingClass}>Часы</h2>
              <Flag label="Дата" on={dock.date} onToggle={() => set({ date: !dock.date })} />
              <Flag
                label="Секунды"
                on={dock.seconds}
                onToggle={() => set({ seconds: !dock.seconds })}
              />
              <Flag
                label="24-часовой формат"
                on={dock.hour24}
                onToggle={() => set({ hour24: !dock.hour24 })}
              />
            </section>
            <DockFeaturesSection dock={dock} onDockPatch={set} />
          </div>

          <div hidden={section !== "behavior"}>
            <section aria-labelledby="toolbar-behavior-heading" className={dockCardClass}>
              <h2 id="toolbar-behavior-heading" className={sectionHeadingClass}>Окна и автоскрытие</h2>
              <Flag
                label="Сворачивать активное окно повторным нажатием"
                on={dock.minimizeActive}
                onToggle={() => set({ minimizeActive: !dock.minimizeActive })}
              />
              <Flag
                label="Предпросмотр окон при наведении"
                on={dock.preview}
                onToggle={() => set({ preview: !dock.preview })}
              />
              {dock.preview ? (
                <Flag
                  label="Показывать CPU и ОЗУ в предпросмотре"
                  on={dock.previewRam}
                  onToggle={() => set({ previewRam: !dock.previewRam })}
                />
              ) : null}
              <Flag
                label="Группировать окна по приложениям"
                on={dock.groupApps}
                onToggle={() => set({ groupApps: !dock.groupApps })}
              />
              <Flag
                label="Поверх полноэкранных"
                on={dock.overFullscreen}
                onToggle={() => set({ overFullscreen: !dock.overFullscreen })}
              />
              <Flag
                label="Прятать до наведения"
                on={dock.autoHide}
                onToggle={() => set({ autoHide: !dock.autoHide })}
              />
              {dock.autoHide ? (
                <>
                  <Slider
                    label="Выступ скрытой панели"
                    value={dock.peek}
                    min={0}
                    max={24}
                    suffix="px"
                    onChange={(peek) => set({ peek })}
                  />
                  <Slider
                    label="Ширина открытия"
                    value={dock.revealWidth}
                    min={10}
                    max={250}
                    suffix="%"
                    onChange={(revealWidth) => set({ revealWidth })}
                    onAdjustStart={startZonePreview}
                    onAdjustEnd={endZonePreview}
                    onDraftValue={(revealWidth) =>
                      updateZonePreview(dockRef.current.revealZone, revealWidth)
                    }
                  />
                  <Slider
                    label="Высота открытия"
                    value={dock.revealZone}
                    min={8}
                    max={240}
                    suffix="px"
                    onChange={(revealZone) => set({ revealZone })}
                    onAdjustStart={startZonePreview}
                    onAdjustEnd={endZonePreview}
                    onDraftValue={(revealZone) =>
                      updateZonePreview(revealZone, dockRef.current.revealWidth)
                    }
                  />
                  <Slider
                    label="Появление"
                    value={dock.showMs}
                    min={0}
                    max={1500}
                    suffix="мс"
                    onChange={(showMs) => set({ showMs })}
                  />
                  <Slider
                    label="Скрытие"
                    value={dock.hideMs}
                    min={0}
                    max={1500}
                    suffix="мс"
                    onChange={(hideMs) => set({ hideMs })}
                  />
                  <p className="m-0 px-2.5 py-1 text-[11px] leading-snug text-muted">
                    При изменении ширины или высоты зона открытия подсвечивается на экране.
                    При выступе 0 панель скрывается целиком.
                  </p>
                </>
              ) : null}
            </section>
          </div>
        </>
      )}
    </div>
  );
}
