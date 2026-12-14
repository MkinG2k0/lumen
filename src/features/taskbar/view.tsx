import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { StartMenuCustomizeView, clampStartMenu, type StartMenuPrefs } from "@features/start-menu";
import { api, desktop } from "@shared/api";
import { EdgePick, Flag, Pick, PlacePick, Slider, ToggleRow, dockCardClass } from "./controls";
import { DockFeaturesSection } from "./features-section";
import { SAMPLE_DOCK, clampDock, type DockPrefs, type DockSnapshot } from "./model";
import { EdgePreview } from "./preview";
import { DockThemeSection } from "./theme-section";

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
  const locked = shown;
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
    if (subTab !== "dock" || !dock.autoHide) {
      hideZonePreviewNow();
    }
  }, [subTab, dock.autoHide]);

  useEffect(() => {
    const onBlur = () => hideZonePreviewNow();
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("blur", onBlur);
      hideZonePreviewNow();
    };
  }, []);

  useEffect(() => {
    if (!desktop()) return;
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
  }, []);

  const set = (patch: Partial<DockPrefs>) => {
    const next = clampDock({ ...dock, ...patch });
    dockRef.current = next;
    onDock(next);
  };

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <ToggleRow
        pressed={!shown}
        busy={busy}
        title="Кастомный тулбар"
        detail="Включить — панель Windows прячется, и встают два своих тулбара: приложения и значки. Выключить — системная панель на месте. При выходе Windows-панель возвращается."
        onToggle={() => onShown(!shown)}
      />
      <ToggleRow
        pressed={!menu}
        busy={menuBusy}
        title="Кастомное меню «Пуск»"
        detail="Включить — клавиша Win и кнопка Пуск на тулбаре открывают кастомное меню Lumen. Сочетания Win+клавиша остаются. При выходе возвращается стандартное меню Windows."
        onToggle={() => onMenu(!menu)}
      />

      <button
        type="button"
        onClick={() => {
          if (desktop()) {
            void api.dockEditorOpen().catch(() => undefined);
          } else {
            window.open("?dock-editor=1", "_blank");
          }
        }}
        className="flex w-full items-center justify-between gap-3 rounded-[14px] border border-[color-mix(in_srgb,var(--color-signal)_42%,transparent)] bg-[color-mix(in_srgb,var(--color-signal)_12%,var(--color-surface))] px-3.5 py-2.5 text-left transition-colors hover:bg-[color-mix(in_srgb,var(--color-signal)_20%,var(--color-surface))]"
      >
        <div className="min-w-0">
          <div className="text-[12.5px] font-semibold text-signal">Редактор тулбара</div>
          <div className="mt-0.5 text-[11px] leading-snug text-muted">
            Открыть полноэкранный конструктор тулбара, меню «Пуск» и всех фич с перетаскиванием, ресайзом и привязками.
          </div>
        </div>
        <span className="shrink-0 rounded-lg bg-signal px-2.5 py-1 text-[11px] font-semibold text-panel">
          Открыть
        </span>
      </button>

      <div className="grid grid-cols-2 gap-1 rounded-[14px] border border-line bg-surface p-1">
        <button
          type="button"
          className={`rounded-[10px] border-0 py-1.5 text-[12px] font-medium transition-[background-color,color] duration-150 ${
            subTab === "dock"
              ? "bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-signal"
              : "bg-transparent text-muted hover:text-ink"
          }`}
          aria-pressed={subTab === "dock"}
          onClick={() => setSubTab("dock")}
        >
          Тулбар
        </button>
        <button
          type="button"
          className={`rounded-[10px] border-0 py-1.5 text-[12px] font-medium transition-[background-color,color] duration-150 ${
            subTab === "start"
              ? "bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] text-signal"
              : "bg-transparent text-muted hover:text-ink"
          }`}
          aria-pressed={subTab === "start"}
          onClick={() => setSubTab("start")}
        >
          Меню «Пуск»
        </button>
      </div>

      {subTab === "start" ? (
        <StartMenuCustomizeView
          prefs={startMenu}
          dock={dock}
          enabled={!menu}
          onEnable={() => onMenu(false)}
          onChange={onStartMenu}
          onToggleOpen={onToggleStartMenu}
        />
      ) : (
        <>
          <section className={dockCardClass}>
        <EdgePreview dock={dock} snap={snap} hidden={hidden} />
        <p className="px-2.5 pt-2 pb-1 text-[12px] leading-relaxed text-faint">
          {locked
            ? "Два тулбара появятся, когда кастомный тулбар включён. Приложения — по центру своего края, значки — рядом с ними."
            : "Приложения по центру выбранного края. Значки языка, сети, звука, трея и часов работают с нативными меню прямо над панелью."}
        </p>
        {locked ? null : (
          <button
            type="button"
            className="mx-2.5 mb-1.5 text-[11px] text-faint transition-colors hover:text-ink"
            onClick={() => setHidden((open) => !open)}
          >
            {hidden ? "В превью спрятать лишние значки" : "В превью показать скрытые значки"}
          </button>
        )}
      </section>

      <DockThemeSection dock={dock} onChange={set} />

      <section className={dockCardClass}>
        <p className="px-2.5 pt-1.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">форма и вид</p>
        <div className="flex items-center justify-between gap-2 px-2.5 py-1.5">
          <label htmlFor="dock-style-select" className="w-[148px] shrink-0 text-[12px] text-ink">
            Режим панели
          </label>
          <select
            id="dock-style-select"
            value={dock.style}
            onChange={(event) =>
              set({ style: event.target.value === "notch" ? "notch" : "floating" })
            }
            className="h-7 min-w-[172px] cursor-pointer rounded-md border border-[color-mix(in_srgb,var(--color-ink)_14%,transparent)] bg-[color-mix(in_srgb,var(--color-ink)_5%,transparent)] px-2 text-[12px] text-ink outline-none transition-colors hover:border-[color-mix(in_srgb,var(--color-ink)_24%,transparent)] focus:border-signal"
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
          label="Высота"
          value={dock.height}
          min={40}
          max={72}
          onChange={(height) => set({ height })}
        />
        <Slider
          label="Иконки"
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
          label="Промежуток"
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

      <section className={dockCardClass}>
        <p className="px-2.5 pt-1.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
          элементы и расположение
        </p>
        <EdgePick
          label="Приложения"
          value={dock.appsEdge}
          onChange={(appsEdge) => set({ appsEdge })}
        />
        <PlacePick
          value={dock.toolsPlace}
          onChange={(toolsPlace) => set({ toolsPlace })}
        />
        <Flag
          label="Кнопка Пуск"
          on={dock.start}
          onToggle={() => set({ start: !dock.start })}
        />
        <Flag
          label="Кнопка Поиск"
          on={dock.search}
          onToggle={() => set({ search: !dock.search })}
        />
        <Flag label="Дата" on={dock.date} onToggle={() => set({ date: !dock.date })} />
        <Flag
          label="Секунды"
          on={dock.seconds}
          onToggle={() => set({ seconds: !dock.seconds })}
        />
        <Flag
          label="Всегда 24 часа"
          on={dock.hour24}
          onToggle={() => set({ hour24: !dock.hour24 })}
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
          label="Иконки трея"
          on={dock.tray}
          onToggle={() => set({ tray: !dock.tray })}
        />
        <Flag
          label="Скрытые иконки трея"
          on={dock.trayHidden}
          onToggle={() => set({ trayHidden: !dock.trayHidden })}
        />
      </section>

      <DockFeaturesSection
        dock={dock}
        startMenu={startMenu}
        onDockPatch={set}
        onStartMenuPatch={(patch) => onStartMenu(clampStartMenu({ ...startMenu, ...patch }))}
      />

      <section className={dockCardClass}>
        <p className="px-2.5 pt-1.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">поведение</p>
        <Flag
          label="Клик по активному сворачивает"
          on={dock.minimizeActive}
          onToggle={() => set({ minimizeActive: !dock.minimizeActive })}
        />
        <Flag
          label="Превью окон при наведении"
          on={dock.preview}
          onToggle={() => set({ preview: !dock.preview })}
        />
        <Flag
          label="Нагрузка CPU и ОЗУ при наведении"
          on={dock.previewRam}
          onToggle={() => set({ previewRam: !dock.previewRam })}
        />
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
              label="Выступ свёрнутой"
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
            <p className="px-2.5 pb-1 text-[11px] leading-relaxed text-faint">
              Ноль у «Выступ свёрнутой» прячет панель целиком. Больше нуля — у края остаётся полоска
              такой высоты. Тулбар открывается только в своём месте у края экрана (100% — по
              ширине самого тулбара); при настройке ширины и высоты открытия область подсвечивается
              на экране. После ухода курсора ждёт 0,3 с и уезжает за край.
            </p>
          </>
        ) : null}
        <div className="flex items-center gap-2 px-2.5 py-1.5">
          <span className="w-[148px] shrink-0 text-[12px] text-ink">Монитор</span>
          <div className="flex gap-1">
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
        </>
      )}
    </div>
  );
}
