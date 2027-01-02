import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { QrCodeSvg } from "@features/phone/qr-code";
import { api, desktop } from "@shared/api";
import type {
  PhonePanelConfig,
  PhonePanelOrientation,
  PhonePanelPage,
  PhonePanelProfile,
  PhonePanelStatus,
  PhonePanelTelemetry,
  PhonePanelWidget,
  PhonePanelWidgetKind,
} from "@shared/model/types";
import {
  canPlaceWidget,
  clampRect,
  findFreeSlot,
  moveWidgetOnGrid,
  reflowWidgetsForGrid,
  resizeWidgetOnGrid,
  type GridRect,
} from "./grid";
import {
  ACCENT_SWATCHES,
  activeProfileOf,
  createDefaultPhonePanelConfig,
  createWidget,
  ORIENTATION_SPECS,
  samplePhonePanelTelemetry,
  THEME_PRESETS,
  WIDGET_CATALOG,
  WIDGET_CATEGORIES,
  widgetMeta,
} from "./model";
import { PhoneWidgetPreview } from "./widget-preview";

type DragState =
  | {
      mode: "move";
      widgetId: string;
      offsetCol: number;
      offsetRow: number;
      preview: GridRect;
      valid: boolean;
    }
  | {
      mode: "resize";
      widgetId: string;
      minW: number;
      minH: number;
      preview: GridRect;
      valid: boolean;
    }
  | {
      mode: "add";
      kind: PhonePanelWidgetKind;
      w: number;
      h: number;
      preview: GridRect | null;
      valid: boolean;
    };

export function PhonePanelStudio() {
  const [config, setConfig] = useState<PhonePanelConfig>(createDefaultPhonePanelConfig);
  const [status, setStatus] = useState<PhonePanelStatus | null>(null);
  const [telemetry, setTelemetry] = useState<PhonePanelTelemetry>(samplePhonePanelTelemetry);
  const [pageIdx, setPageIdx] = useState(0);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [inspectorTab, setInspectorTab] = useState<"widget" | "screen">("widget");
  const [livePreview, setLivePreview] = useState(true);
  const [showQrModal, setShowQrModal] = useState(false);
  const [ready, setReady] = useState(false);
  const [saveNote, setSaveNote] = useState("");
  const [newProfileName, setNewProfileName] = useState("");
  const [drag, setDrag] = useState<DragState | null>(null);

  const touched = useRef(false);
  const gridRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    let active = true;
    void Promise.all([
      api.phonePanelGetConfig(),
      api.phonePanelStatus(),
      api.phonePanelTelemetry(),
    ])
      .then(([cfg, st, tel]) => {
        if (!active) return;
        setConfig(cfg);
        setStatus(st);
        setTelemetry(tel);
        const firstW = activeProfileOf(cfg).pages[0]?.widgets[0]?.id ?? null;
        setSelectedId(firstW);
        setReady(true);
      })
      .catch(() => {
        if (active) setReady(true);
      });
    return () => {
      active = false;
    };
  }, []);

  // Auto-save with 250ms debounce -> instantly pushes live layout over SSE to connected phones!
  useEffect(() => {
    if (!ready || !touched.current) return;
    setSaveNote("Сохраняю…");
    const timer = window.setTimeout(() => {
      void api
        .phonePanelSaveConfig(config)
        .then(() => setSaveNote("Отправлено на телефон"))
        .catch((err: unknown) =>
          setSaveNote(err instanceof Error ? err.message : "Ошибка сохранения"),
        );
    }, 250);
    return () => window.clearTimeout(timer);
  }, [config, ready]);

  useEffect(() => {
    if (!livePreview) return;
    const pull = () => {
      void api.phonePanelTelemetry().then(setTelemetry).catch(() => undefined);
    };
    pull();
    const timer = window.setInterval(pull, 1200);
    return () => window.clearInterval(timer);
  }, [livePreview]);

  useEffect(() => {
    if (!desktop()) return;
    let active = true;
    let unlistenClients: (() => void) | null = null;
    void listen("phone-panel:clients-changed", () => {
      if (active) void api.phonePanelStatus().then(setStatus).catch(() => undefined);
    }).then((fn) => {
      if (active) unlistenClients = fn;
      else fn();
    });
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (showQrModal) {
          setShowQrModal(false);
          return;
        }
        void api.closePhonePanelStudio();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      active = false;
      unlistenClients?.();
      window.removeEventListener("keydown", onKey);
    };
  }, [showQrModal]);

  const profile = activeProfileOf(config);
  const safePageIdx = Math.min(pageIdx, Math.max(0, profile.pages.length - 1));
  const currentPage: PhonePanelPage = profile.pages[safePageIdx] ?? {
    id: "p-1",
    title: "Главный",
    widgets: [],
  };
  const selectedWidget =
    currentPage.widgets.find((w) => w.id === selectedId) ?? null;

  const commitConfig = useCallback((updater: (prev: PhonePanelConfig) => PhonePanelConfig) => {
    touched.current = true;
    setConfig((prev) => updater(prev));
  }, []);

  const updateActiveProfile = useCallback(
    (updater: (prof: PhonePanelProfile) => PhonePanelProfile) => {
      commitConfig((prev) => ({
        ...prev,
        profiles: prev.profiles.map((p) =>
          p.id === prev.activeProfileId ? updater(p) : p,
        ),
      }));
    },
    [commitConfig],
  );

  const updateCurrentPage = useCallback(
    (updater: (page: PhonePanelPage) => PhonePanelPage) => {
      updateActiveProfile((prof) => ({
        ...prof,
        pages: prof.pages.map((pg, idx) => (idx === safePageIdx ? updater(pg) : pg)),
      }));
    },
    [safePageIdx, updateActiveProfile],
  );

  const updateWidget = useCallback(
    (id: string, updater: (w: PhonePanelWidget) => PhonePanelWidget) => {
      updateCurrentPage((pg) => ({
        ...pg,
        widgets: pg.widgets.map((w) => (w.id === id ? updater(w) : w)),
      }));
    },
    [updateCurrentPage],
  );

  const handleAddWidgetClick = (kind: PhonePanelWidgetKind) => {
    const meta = widgetMeta(kind);
    const slot = findFreeSlot(
      currentPage.widgets,
      meta.defaultW,
      meta.defaultH,
      profile.cols,
      profile.rows,
    );
    if (!slot) {
      setSaveNote("На странице нет свободного места — добавь новую страницу или уменьши виджеты");
      return;
    }
    const created = createWidget(kind, slot.col, slot.row, slot.w, slot.h);
    updateCurrentPage((pg) => ({
      ...pg,
      widgets: [...pg.widgets, created],
    }));
    setSelectedId(created.id);
    setInspectorTab("widget");
  };

  const handleDuplicateWidget = (widget: PhonePanelWidget) => {
    const slot = findFreeSlot(
      currentPage.widgets,
      widget.w,
      widget.h,
      profile.cols,
      profile.rows,
    );
    if (!slot) {
      setSaveNote("Нет места для дубликата");
      return;
    }
    const copy: PhonePanelWidget = {
      ...widget,
      id: `w-${widget.kind}-${Date.now().toString(36)}`,
      col: slot.col,
      row: slot.row,
      w: slot.w,
      h: slot.h,
      opts: { ...widget.opts },
    };
    updateCurrentPage((pg) => ({ ...pg, widgets: [...pg.widgets, copy] }));
    setSelectedId(copy.id);
  };

  const handleRemoveWidget = (id: string) => {
    updateCurrentPage((pg) => ({
      ...pg,
      widgets: pg.widgets.filter((w) => w.id !== id),
    }));
    if (selectedId === id) {
      setSelectedId(null);
    }
  };

  const handleOrientationChange = (orient: PhonePanelOrientation) => {
    const spec = ORIENTATION_SPECS[orient];
    updateActiveProfile((prof) => ({
      ...prof,
      orientation: orient,
      cols: spec.cols,
      rows: spec.rows,
      pages: prof.pages.map((pg) => ({
        ...pg,
        widgets: reflowWidgetsForGrid(pg.widgets, spec.cols, spec.rows),
      })),
    }));
  };

  const handleAddPage = () => {
    if (profile.pages.length >= 8) return;
    const nextIdx = profile.pages.length;
    const newPage: PhonePanelPage = {
      id: `page-${Date.now().toString(36)}`,
      title: `Экран ${nextIdx + 1}`,
      widgets: [],
    };
    updateActiveProfile((prof) => ({
      ...prof,
      pages: [...prof.pages, newPage],
    }));
    setPageIdx(nextIdx);
    setSelectedId(null);
  };

  const handleDeletePage = () => {
    if (profile.pages.length <= 1) return;
    updateActiveProfile((prof) => ({
      ...prof,
      pages: prof.pages.filter((_, idx) => idx !== safePageIdx),
    }));
    setPageIdx(Math.max(0, safePageIdx - 1));
    setSelectedId(null);
  };

  const handleCreateProfile = () => {
    const name = newProfileName.trim() || `Профиль ${config.profiles.length + 1}`;
    const id = `prof-${Date.now().toString(36)}`;
    const clone: PhonePanelProfile = {
      ...profile,
      id,
      name,
      theme: { ...profile.theme },
      pages: profile.pages.map((pg) => ({
        ...pg,
        id: `${pg.id}-${Date.now().toString(36)}`,
        widgets: pg.widgets.map((w) => ({ ...w, opts: { ...w.opts } })),
      })),
    };
    commitConfig((prev) => ({
      ...prev,
      activeProfileId: id,
      profiles: [...prev.profiles, clone],
    }));
    setNewProfileName("");
    setPageIdx(0);
  };

  const handleDeleteProfile = () => {
    if (config.profiles.length <= 1) return;
    commitConfig((prev) => {
      const remaining = prev.profiles.filter((p) => p.id !== prev.activeProfileId);
      return {
        ...prev,
        activeProfileId: remaining[0]?.id ?? "",
        profiles: remaining,
      };
    });
    setPageIdx(0);
    setSelectedId(null);
  };

  const handleResetPreset = async (presetId: string) => {
    try {
      const next = await api.phonePanelResetPreset(presetId);
      touched.current = false;
      setConfig(next);
      setPageIdx(0);
      setSelectedId(activeProfileOf(next).pages[0]?.widgets[0]?.id ?? null);
      setSaveNote("Пресет восстановлен");
    } catch {
      setSaveNote("Не удалось сбросить пресет");
    }
  };

  // Pointer drag-and-drop & resize on grid
  const pointToCell = useCallback(
    (clientX: number, clientY: number): { col: number; row: number; inside: boolean } => {
      const el = gridRef.current;
      if (!el) return { col: 0, row: 0, inside: false };
      const rect = el.getBoundingClientRect();
      const inside =
        clientX >= rect.left &&
        clientX <= rect.right &&
        clientY >= rect.top &&
        clientY <= rect.bottom;
      const rx = (clientX - rect.left) / Math.max(1, rect.width);
      const ry = (clientY - rect.top) / Math.max(1, rect.height);
      const col = Math.floor(rx * profile.cols);
      const row = Math.floor(ry * profile.rows);
      return {
        col: Math.max(0, Math.min(profile.cols - 1, col)),
        row: Math.max(0, Math.min(profile.rows - 1, row)),
        inside,
      };
    },
    [profile.cols, profile.rows],
  );

  useEffect(() => {
    if (!drag) return;

    const onMove = (e: PointerEvent) => {
      const cell = pointToCell(e.clientX, e.clientY);
      setDrag((prev) => {
        if (!prev) return null;
        if (prev.mode === "move") {
          const w = currentPage.widgets.find((item) => item.id === prev.widgetId);
          if (!w) return prev;
          const next = clampRect(
            {
              col: cell.col - prev.offsetCol,
              row: cell.row - prev.offsetRow,
              w: w.w,
              h: w.h,
            },
            profile.cols,
            profile.rows,
          );
          const valid = canPlaceWidget(
            currentPage.widgets,
            next,
            profile.cols,
            profile.rows,
            w.id,
          );
          return { ...prev, preview: next, valid };
        }
        if (prev.mode === "resize") {
          const w = currentPage.widgets.find((item) => item.id === prev.widgetId);
          if (!w) return prev;
          const nextW = Math.max(prev.minW, Math.min(profile.cols - w.col, cell.col - w.col + 1));
          const nextH = Math.max(prev.minH, Math.min(profile.rows - w.row, cell.row - w.row + 1));
          const next: GridRect = { col: w.col, row: w.row, w: nextW, h: nextH };
          const valid = canPlaceWidget(
            currentPage.widgets,
            next,
            profile.cols,
            profile.rows,
            w.id,
          );
          return { ...prev, preview: next, valid };
        }
        // mode === "add"
        if (!cell.inside) return { ...prev, preview: null, valid: false };
        const next = clampRect(
          { col: cell.col, row: cell.row, w: prev.w, h: prev.h },
          profile.cols,
          profile.rows,
        );
        const valid = canPlaceWidget(currentPage.widgets, next, profile.cols, profile.rows);
        return { ...prev, preview: next, valid };
      });
    };

    const onUp = () => {
      setDrag((current) => {
        if (!current) return null;
        if (current.mode === "move" && current.valid) {
          updateCurrentPage((pg) => ({
            ...pg,
            widgets: moveWidgetOnGrid(
              pg.widgets,
              current.widgetId,
              current.preview.col,
              current.preview.row,
              profile.cols,
              profile.rows,
            ),
          }));
        } else if (current.mode === "resize" && current.valid) {
          updateCurrentPage((pg) => ({
            ...pg,
            widgets: resizeWidgetOnGrid(
              pg.widgets,
              current.widgetId,
              current.preview.w,
              current.preview.h,
              profile.cols,
              profile.rows,
              current.minW,
              current.minH,
            ),
          }));
        } else if (current.mode === "add" && current.preview && current.valid) {
          const created = createWidget(
            current.kind,
            current.preview.col,
            current.preview.row,
            current.preview.w,
            current.preview.h,
          );
          updateCurrentPage((pg) => ({
            ...pg,
            widgets: [...pg.widgets, created],
          }));
          setSelectedId(created.id);
          setInspectorTab("widget");
        }
        return null;
      });
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };
  }, [drag, currentPage.widgets, pointToCell, profile.cols, profile.rows, updateCurrentPage]);

  const startMoveWidget = (e: React.PointerEvent, w: PhonePanelWidget) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    const cell = pointToCell(e.clientX, e.clientY);
    setSelectedId(w.id);
    setInspectorTab("widget");
    setDrag({
      mode: "move",
      widgetId: w.id,
      offsetCol: Math.max(0, Math.min(w.w - 1, cell.col - w.col)),
      offsetRow: Math.max(0, Math.min(w.h - 1, cell.row - w.row)),
      preview: { col: w.col, row: w.row, w: w.w, h: w.h },
      valid: true,
    });
  };

  const startResizeWidget = (e: React.PointerEvent, w: PhonePanelWidget) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    const meta = widgetMeta(w.kind);
    setSelectedId(w.id);
    setInspectorTab("widget");
    setDrag({
      mode: "resize",
      widgetId: w.id,
      minW: meta.minW,
      minH: meta.minH,
      preview: { col: w.col, row: w.row, w: w.w, h: w.h },
      valid: true,
    });
  };

  const startAddDrag = (e: React.PointerEvent, kind: PhonePanelWidgetKind) => {
    if (e.button !== 0) return;
    const meta = widgetMeta(kind);
    setDrag({
      mode: "add",
      kind,
      w: Math.min(meta.defaultW, profile.cols),
      h: Math.min(meta.defaultH, profile.rows),
      preview: null,
      valid: false,
    });
  };

  const orientSpec =
    ORIENTATION_SPECS[profile.orientation as keyof typeof ORIENTATION_SPECS] ??
    ORIENTATION_SPECS.landscape;

  const activeDragPreview = drag?.preview ?? null;

  return (
    <div
      className={`grid h-full min-h-0 grid-cols-[276px_minmax(0,1fr)_310px] bg-panel text-[13px] text-ink${
        drag ? " select-none" : ""
      }`}
    >
      {/* 1. ЛЕВАЯ КОЛОНКА: Палитра виджетов */}
      <aside className="flex h-full min-h-0 flex-col border-r border-line bg-surface/60">
        <div className="border-b border-line px-4 py-3">
          <p className="m-0 text-[13.5px] font-semibold text-ink">Виджеты</p>
          <p className="m-0 mt-0.5 text-[11px] text-muted">
            Перетащи на экран телефона или нажми «+»
          </p>
        </div>
        <div className="flex-1 overflow-y-auto px-3 py-3">
          {WIDGET_CATEGORIES.map((cat) => {
            const items = WIDGET_CATALOG.filter((item) => item.category === cat.id);
            return (
              <div key={cat.id} className="mb-4 last:mb-0">
                <p className="m-0 mb-1.5 px-1 text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
                  {cat.label}
                </p>
                <div className="flex flex-col gap-1.5">
                  {items.map((item) => (
                    <div
                      key={item.kind}
                      onPointerDown={(e) => {
                        if ((e.target as HTMLElement).closest("button")) return;
                        startAddDrag(e, item.kind);
                      }}
                      className="group flex cursor-grab items-center justify-between gap-2 rounded-xl border border-line bg-panel px-2.5 py-2 transition-colors hover:border-white/20 hover:bg-raised active:cursor-grabbing"
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-1.5">
                          <i
                            className="size-2 shrink-0 rounded-full"
                            style={{ background: item.defaultAccent || profile.theme.accent }}
                            aria-hidden="true"
                          />
                          <span className="truncate text-[12px] font-medium text-ink">
                            {item.label}
                          </span>
                        </div>
                        <p className="m-0 mt-0.5 truncate text-[10px] text-muted">
                          {item.desc}
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={() => handleAddWidgetClick(item.kind)}
                        title="Добавить на экран"
                        className="inline-flex size-6 shrink-0 items-center justify-center rounded-lg border border-line bg-surface text-[14px] font-semibold text-ink hover:bg-[var(--color-hover)]"
                      >
                        +
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            );
          })}
        </div>
      </aside>

      {/* 2. ЦЕНТР: Холст конструктора экрана телефона */}
      <main className="flex h-full min-h-0 min-w-0 flex-col gap-3 p-4">
        {/* Верхняя панель статуса и действий */}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2.5">
            <span className="text-[14px] font-semibold text-ink">
              Конструктор экрана телефона
            </span>
            <span className="rounded-full border border-line bg-surface px-2.5 py-0.5 font-mono text-[11px] text-muted">
              Сетка {profile.cols}×{profile.rows} · экранов: {status?.clients.length ?? 0}
            </span>
          </div>
          <div className="flex items-center gap-2">
            {saveNote ? (
              <span className="text-[11.5px] text-signal">{saveNote}</span>
            ) : null}
            <button
              type="button"
              onClick={() => setLivePreview((v) => !v)}
              className={`rounded-lg border px-2.5 py-1 text-[11.5px] ${
                livePreview
                  ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-ink"
                  : "border-line bg-surface text-muted"
              }`}
            >
              {livePreview ? "● Живые данные" : "Демо данные"}
            </button>
            <button
              type="button"
              onClick={() => setShowQrModal(true)}
              className="rounded-lg border border-line bg-surface px-2.5 py-1 text-[11.5px] text-ink hover:bg-raised"
            >
              QR-код
            </button>
            <button
              type="button"
              onClick={() => void api.closePhonePanelStudio()}
              className="rounded-lg border border-line bg-surface px-2.5 py-1 text-[11.5px] text-muted hover:text-ink"
            >
              Закрыть
            </button>
          </div>
        </div>

        {/* Строка профилей и ориентации */}
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-line bg-surface px-3 py-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[11px] text-faint">Профиль:</span>
            {config.profiles.map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => {
                  commitConfig((prev) => ({ ...prev, activeProfileId: p.id }));
                  setPageIdx(0);
                  setSelectedId(p.pages[0]?.widgets[0]?.id ?? null);
                }}
                className={`rounded-full px-2.5 py-1 text-[11.5px] font-medium transition-colors ${
                  p.id === config.activeProfileId
                    ? "bg-white/12 text-ink"
                    : "text-muted hover:bg-white/[0.05] hover:text-ink"
                }`}
              >
                {p.name}
              </button>
            ))}
            <input
              value={newProfileName}
              onChange={(e) => setNewProfileName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleCreateProfile();
              }}
              placeholder="новый профиль…"
              className="w-[125px] rounded-full border border-line bg-panel px-2.5 py-1 text-[11px] text-ink outline-none focus:border-white/30"
            />
            <button
              type="button"
              onClick={handleCreateProfile}
              className="rounded-full border border-line bg-panel px-2.5 py-1 text-[11px] text-ink hover:bg-raised"
            >
              + создать
            </button>
            {config.profiles.length > 1 ? (
              <button
                type="button"
                onClick={handleDeleteProfile}
                className="rounded-full border border-line bg-panel px-2 py-1 text-[11px] text-warn-soft hover:bg-raised"
                title="Удалить текущий профиль"
              >
                удалить
              </button>
            ) : null}
          </div>

          <div className="flex items-center gap-1 rounded-full border border-line bg-panel p-0.5">
            {(["landscape", "portrait", "tablet"] as PhonePanelOrientation[]).map((orient) => (
              <button
                key={orient}
                type="button"
                onClick={() => handleOrientationChange(orient)}
                className={`rounded-full px-2.5 py-1 text-[11px] font-medium ${
                  profile.orientation === orient
                    ? "bg-white/12 text-ink"
                    : "text-muted hover:text-ink"
                }`}
              >
                {orient === "landscape"
                  ? "Горизонт"
                  : orient === "portrait"
                    ? "Вертикаль"
                    : "Планшет"}
              </button>
            ))}
          </div>
        </div>

        {/* Вкладки страниц */}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            {profile.pages.map((pg, idx) => (
              <button
                key={pg.id}
                type="button"
                onClick={() => {
                  setPageIdx(idx);
                  setSelectedId(pg.widgets[0]?.id ?? null);
                }}
                className={`rounded-full border px-3 py-1 text-[12px] font-medium ${
                  idx === safePageIdx
                    ? "border-white/25 bg-white/10 text-ink"
                    : "border-line bg-surface text-muted hover:text-ink"
                }`}
              >
                {pg.title}
              </button>
            ))}
            <button
              type="button"
              onClick={handleAddPage}
              className="rounded-full border border-dashed border-white/25 px-3 py-1 text-[12px] text-ink hover:bg-white/[0.06]"
            >
              + Страница
            </button>
          </div>
          <div className="flex items-center gap-1.5">
            <input
              value={currentPage.title}
              onChange={(e) =>
                updateCurrentPage((pg) => ({ ...pg, title: e.target.value }))
              }
              className="w-[150px] rounded-lg border border-line bg-surface px-2.5 py-1 text-[11.5px] text-ink outline-none"
              placeholder="Название экрана"
            />
            {profile.pages.length > 1 ? (
              <button
                type="button"
                onClick={handleDeletePage}
                className="rounded-lg border border-line bg-surface px-2.5 py-1 text-[11px] text-warn-soft hover:bg-raised"
              >
                Удалить экран
              </button>
            ) : null}
          </div>
        </div>

        {/* ХОЛСТ ТЕЛЕФОНА */}
        <div
          className="flex min-h-0 flex-1 items-center justify-center overflow-hidden rounded-3xl border border-line bg-[#08090c] p-5"
          onClick={() => setSelectedId(null)}
        >
          <div
            className="relative flex flex-col overflow-hidden rounded-[34px] border-[5px] border-[#252834] shadow-[0_24px_80px_rgba(0,0,0,0.65)]"
            style={{
              background: profile.theme.bg,
              aspectRatio: orientSpec.aspect,
              width: profile.orientation === "portrait" ? "auto" : "min(100%, 920px)",
              height: profile.orientation === "portrait" ? "min(100%, 660px)" : "auto",
              maxHeight: "100%",
              maxWidth: "100%",
              padding: `${Math.max(8, profile.theme.gap)}px`,
            }}
          >
            {profile.showHeader ? (
              <div
                className="mb-1.5 flex shrink-0 items-center justify-between px-1.5 text-[11px]"
                style={{ color: profile.theme.muted }}
              >
                <span className="flex items-center gap-1.5 font-semibold" style={{ color: profile.theme.ink }}>
                  <i className="size-1.5 rounded-full bg-signal" />
                  {currentPage.title}
                </span>
                <span className="font-mono">{status?.pcName ?? "Lumen PC"}</span>
              </div>
            ) : null}

            {/* Интерактивная CSS-сетка */}
            <div
              ref={gridRef}
              className="relative grid min-h-0 flex-1"
              style={{
                gridTemplateColumns: `repeat(${profile.cols}, minmax(0, 1fr))`,
                gridTemplateRows: `repeat(${profile.rows}, minmax(0, 1fr))`,
                gap: `${profile.theme.gap}px`,
              }}
            >
              {/* Фоновые направляющие ячейки */}
              {Array.from({ length: profile.cols * profile.rows }).map((_, idx) => (
                <div
                  key={idx}
                  className="pointer-events-none rounded-lg border border-dashed border-white/[0.04]"
                />
              ))}

              {/* Призрак перетаскивания / ресайза / добавления */}
              {activeDragPreview ? (
                <div
                  className="pointer-events-none absolute inset-0 z-20 grid"
                  style={{
                    gridTemplateColumns: `repeat(${profile.cols}, minmax(0, 1fr))`,
                    gridTemplateRows: `repeat(${profile.rows}, minmax(0, 1fr))`,
                    gap: `${profile.theme.gap}px`,
                  }}
                >
                  <div
                    className="rounded-2xl border-2 transition-all"
                    style={{
                      gridColumn: `${activeDragPreview.col + 1} / span ${activeDragPreview.w}`,
                      gridRow: `${activeDragPreview.row + 1} / span ${activeDragPreview.h}`,
                      borderColor: drag?.valid ? "#22d3ee" : "#fb7185",
                      background: drag?.valid
                        ? "rgba(34, 211, 238, 0.14)"
                        : "rgba(251, 113, 133, 0.18)",
                    }}
                  />
                </div>
              ) : null}

              {/* Слой виджетов */}
              <div
                className="pointer-events-none absolute inset-0 z-10 grid"
                style={{
                  gridTemplateColumns: `repeat(${profile.cols}, minmax(0, 1fr))`,
                  gridTemplateRows: `repeat(${profile.rows}, minmax(0, 1fr))`,
                  gap: `${profile.theme.gap}px`,
                }}
              >
                {currentPage.widgets.map((w) => {
                  const isSel = w.id === selectedId;
                  const isDraggingThis =
                    (drag?.mode === "move" || drag?.mode === "resize") &&
                    drag.widgetId === w.id;
                  return (
                    <div
                      key={w.id}
                      onPointerDown={(e) => startMoveWidget(e, w)}
                      onClick={(e) => {
                        e.stopPropagation();
                        setSelectedId(w.id);
                        setInspectorTab("widget");
                      }}
                      className={`pointer-events-auto relative cursor-grab overflow-hidden p-2.5 transition-shadow active:cursor-grabbing ${
                        isDraggingThis ? "opacity-55" : ""
                      }`}
                      style={{
                        gridColumn: `${w.col + 1} / span ${w.w}`,
                        gridRow: `${w.row + 1} / span ${w.h}`,
                        background: profile.theme.card,
                        borderRadius: `${profile.theme.radius}px`,
                        border: isSel
                          ? `2px solid ${w.accent || profile.theme.accent}`
                          : "1px solid rgba(255,255,255,0.09)",
                        boxShadow: isSel
                          ? `0 0 0 3px color-mix(in srgb, ${w.accent || profile.theme.accent} 24%, transparent)`
                          : undefined,
                      }}
                    >
                      <PhoneWidgetPreview
                        widget={w}
                        theme={profile.theme}
                        telemetry={telemetry}
                      />

                      {/* Кнопка быстрого удаления на выбранном виджете */}
                      {isSel ? (
                        <button
                          type="button"
                          onPointerDown={(e) => e.stopPropagation()}
                          onClick={(e) => {
                            e.stopPropagation();
                            handleRemoveWidget(w.id);
                          }}
                          title="Удалить виджет"
                          className="absolute top-1.5 right-1.5 inline-flex size-5 items-center justify-center rounded-full bg-black/70 text-[12px] text-white/80 hover:bg-rose-500 hover:text-white"
                        >
                          ×
                        </button>
                      ) : null}

                      {/* Ручка ресайза в правом нижнем углу */}
                      <div
                        onPointerDown={(e) => startResizeWidget(e, w)}
                        title="Потяни, чтобы изменить размер"
                        className="absolute right-0 bottom-0 flex size-6 cursor-nwse-resize items-end justify-end p-1"
                      >
                        <span
                          className="block size-2.5 rounded-br-sm border-r-2 border-b-2"
                          style={{
                            borderColor: isSel
                              ? w.accent || profile.theme.accent
                              : "rgba(255,255,255,0.28)",
                          }}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>

            {profile.showPageDots && profile.pages.length > 1 ? (
              <div className="mt-1.5 flex shrink-0 justify-center gap-1.5">
                {profile.pages.map((pg, idx) => (
                  <span
                    key={pg.id}
                    className="h-1.5 rounded-full transition-all"
                    style={{
                      width: idx === safePageIdx ? "18px" : "6px",
                      background:
                        idx === safePageIdx
                          ? profile.theme.accent
                          : "rgba(255,255,255,0.22)",
                    }}
                  />
                ))}
              </div>
            ) : null}
          </div>
        </div>
      </main>

      {/* 3. ПРАВАЯ КОЛОНКА: Инспектор виджета и темы */}
      <aside className="flex h-full min-h-0 flex-col border-l border-line bg-surface/60">
        <div className="flex border-b border-line p-2">
          <button
            type="button"
            onClick={() => setInspectorTab("widget")}
            className={`flex-1 rounded-lg py-1.5 text-[12px] font-medium ${
              inspectorTab === "widget"
                ? "bg-white/10 text-ink"
                : "text-muted hover:text-ink"
            }`}
          >
            Виджет
          </button>
          <button
            type="button"
            onClick={() => setInspectorTab("screen")}
            className={`flex-1 rounded-lg py-1.5 text-[12px] font-medium ${
              inspectorTab === "screen"
                ? "bg-white/10 text-ink"
                : "text-muted hover:text-ink"
            }`}
          >
            Экран и тема
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-3.5">
          {inspectorTab === "widget" ? (
            selectedWidget ? (
              <div className="flex flex-col gap-3.5">
                <div className="flex items-center justify-between">
                  <div>
                    <p className="m-0 text-[13px] font-semibold text-ink">
                      {widgetMeta(selectedWidget.kind).label}
                    </p>
                    <p className="m-0 text-[10.5px] text-muted">
                      Позиция ({selectedWidget.col}, {selectedWidget.row}) · размер{" "}
                      {selectedWidget.w}×{selectedWidget.h}
                    </p>
                  </div>
                </div>

                <label className="flex flex-col gap-1">
                  <span className="text-[11px] text-muted">Заголовок карточки</span>
                  <input
                    value={selectedWidget.title}
                    onChange={(e) =>
                      updateWidget(selectedWidget.id, (w) => ({ ...w, title: e.target.value }))
                    }
                    className="rounded-xl border border-line bg-panel px-2.5 py-1.5 text-[12px] text-ink outline-none focus:border-white/30"
                  />
                </label>

                {selectedWidget.kind === "text" ? (
                  <label className="flex flex-col gap-1">
                    <span className="text-[11px] text-muted">Текст надписи</span>
                    <input
                      value={selectedWidget.opts.customText}
                      onChange={(e) =>
                        updateWidget(selectedWidget.id, (w) => ({
                          ...w,
                          opts: { ...w.opts, customText: e.target.value },
                        }))
                      }
                      className="rounded-xl border border-line bg-panel px-2.5 py-1.5 text-[12px] text-ink outline-none"
                    />
                  </label>
                ) : null}

                {/* Размер W / H */}
                <div className="grid grid-cols-2 gap-2">
                  <label className="flex flex-col gap-1">
                    <span className="text-[11px] text-muted">Ширина (кол.)</span>
                    <input
                      type="number"
                      min={widgetMeta(selectedWidget.kind).minW}
                      max={profile.cols - selectedWidget.col}
                      value={selectedWidget.w}
                      onChange={(e) => {
                        const val = Number(e.target.value) || 1;
                        updateCurrentPage((pg) => ({
                          ...pg,
                          widgets: resizeWidgetOnGrid(
                            pg.widgets,
                            selectedWidget.id,
                            val,
                            selectedWidget.h,
                            profile.cols,
                            profile.rows,
                            widgetMeta(selectedWidget.kind).minW,
                            widgetMeta(selectedWidget.kind).minH,
                          ),
                        }));
                      }}
                      className="rounded-xl border border-line bg-panel px-2.5 py-1.5 font-mono text-[12px] text-ink outline-none"
                    />
                  </label>
                  <label className="flex flex-col gap-1">
                    <span className="text-[11px] text-muted">Высота (стр.)</span>
                    <input
                      type="number"
                      min={widgetMeta(selectedWidget.kind).minH}
                      max={profile.rows - selectedWidget.row}
                      value={selectedWidget.h}
                      onChange={(e) => {
                        const val = Number(e.target.value) || 1;
                        updateCurrentPage((pg) => ({
                          ...pg,
                          widgets: resizeWidgetOnGrid(
                            pg.widgets,
                            selectedWidget.id,
                            selectedWidget.w,
                            val,
                            profile.cols,
                            profile.rows,
                            widgetMeta(selectedWidget.kind).minW,
                            widgetMeta(selectedWidget.kind).minH,
                          ),
                        }));
                      }}
                      className="rounded-xl border border-line bg-panel px-2.5 py-1.5 font-mono text-[12px] text-ink outline-none"
                    />
                  </label>
                </div>

                {/* Цвет акцента */}
                <div>
                  <span className="mb-1.5 block text-[11px] text-muted">Акцент карточки</span>
                  <div className="flex flex-wrap items-center gap-1.5">
                    {ACCENT_SWATCHES.map((swatch) => {
                      const active = selectedWidget.accent === swatch;
                      return (
                        <button
                          key={swatch || "inherit"}
                          type="button"
                          onClick={() =>
                            updateWidget(selectedWidget.id, (w) => ({ ...w, accent: swatch }))
                          }
                          title={swatch || "Цвет темы"}
                          className={`size-6 rounded-full border-2 ${
                            active ? "border-white scale-110" : "border-white/15"
                          }`}
                          style={{
                            background: swatch || profile.theme.accent,
                            opacity: swatch ? 1 : 0.45,
                          }}
                        />
                      );
                    })}
                  </div>
                </div>

                {/* Опции виджета */}
                <div className="flex flex-col gap-1.5 border-t border-line pt-3">
                  <span className="text-[10.5px] font-semibold uppercase tracking-[0.06em] text-faint">
                    Отображение
                  </span>
                  <ToggleRow
                    label="Показывать заголовок"
                    checked={selectedWidget.opts.showLabel}
                    onChange={(v) =>
                      updateWidget(selectedWidget.id, (w) => ({
                        ...w,
                        opts: { ...w.opts, showLabel: v },
                      }))
                    }
                  />
                  {["fps", "cpu", "gpu", "ram", "network"].includes(selectedWidget.kind) ? (
                    <ToggleRow
                      label="Живой график (sparkline)"
                      checked={selectedWidget.opts.showGraph}
                      onChange={(v) =>
                        updateWidget(selectedWidget.id, (w) => ({
                          ...w,
                          opts: { ...w.opts, showGraph: v },
                        }))
                      }
                    />
                  ) : null}
                  {selectedWidget.kind === "fps" ? (
                    <ToggleRow
                      label="Показывать 1% / 0.1% Low"
                      checked={selectedWidget.opts.showLows}
                      onChange={(v) =>
                        updateWidget(selectedWidget.id, (w) => ({
                          ...w,
                          opts: { ...w.opts, showLows: v },
                        }))
                      }
                    />
                  ) : null}
                  {["cpu", "gpu"].includes(selectedWidget.kind) ? (
                    <>
                      <ToggleRow
                        label="Температура (°C)"
                        checked={selectedWidget.opts.showTemp}
                        onChange={(v) =>
                          updateWidget(selectedWidget.id, (w) => ({
                            ...w,
                            opts: { ...w.opts, showTemp: v },
                          }))
                        }
                      />
                      <ToggleRow
                        label="Мощность (W)"
                        checked={selectedWidget.opts.showWatts}
                        onChange={(v) =>
                          updateWidget(selectedWidget.id, (w) => ({
                            ...w,
                            opts: { ...w.opts, showWatts: v },
                          }))
                        }
                      />
                    </>
                  ) : null}
                  {selectedWidget.kind === "cpu" ? (
                    <ToggleRow
                      label="Полоски загрузки ядер"
                      checked={selectedWidget.opts.showCores}
                      onChange={(v) =>
                        updateWidget(selectedWidget.id, (w) => ({
                          ...w,
                          opts: { ...w.opts, showCores: v },
                        }))
                      }
                    />
                  ) : null}
                  {selectedWidget.kind === "media" ? (
                    <>
                      <ToggleRow
                        label="Обложка альбома"
                        checked={selectedWidget.opts.showArt}
                        onChange={(v) =>
                          updateWidget(selectedWidget.id, (w) => ({
                            ...w,
                            opts: { ...w.opts, showArt: v },
                          }))
                        }
                      />
                      <ToggleRow
                        label="Кнопки управления"
                        checked={selectedWidget.opts.showControls}
                        onChange={(v) =>
                          updateWidget(selectedWidget.id, (w) => ({
                            ...w,
                            opts: { ...w.opts, showControls: v },
                          }))
                        }
                      />
                    </>
                  ) : null}
                  {selectedWidget.kind === "clock" ? (
                    <>
                      <ToggleRow
                        label="Показывать секунды"
                        checked={selectedWidget.opts.showSeconds}
                        onChange={(v) =>
                          updateWidget(selectedWidget.id, (w) => ({
                            ...w,
                            opts: { ...w.opts, showSeconds: v },
                          }))
                        }
                      />
                      <ToggleRow
                        label="Дата и аптайм ПК"
                        checked={selectedWidget.opts.showDate}
                        onChange={(v) =>
                          updateWidget(selectedWidget.id, (w) => ({
                            ...w,
                            opts: { ...w.opts, showDate: v },
                          }))
                        }
                      />
                    </>
                  ) : null}
                </div>

                {/* Действия с виджетом */}
                <div className="mt-1 grid grid-cols-2 gap-2 border-t border-line pt-3">
                  <button
                    type="button"
                    onClick={() => handleDuplicateWidget(selectedWidget)}
                    className="rounded-xl border border-line bg-panel py-2 text-[11.5px] font-medium text-ink hover:bg-raised"
                  >
                    Дублировать
                  </button>
                  <button
                    type="button"
                    onClick={() => handleRemoveWidget(selectedWidget.id)}
                    className="rounded-xl border border-line bg-panel py-2 text-[11.5px] font-medium text-warn-soft hover:bg-raised"
                  >
                    Удалить
                  </button>
                </div>
              </div>
            ) : (
              <p className="m-0 py-8 text-center text-[12px] text-muted">
                Выбери виджет на экране телефона, чтобы настроить его размер, цвет и параметры.
              </p>
            )
          ) : (
            /* Вкладка «Экран и тема» */
            <div className="flex flex-col gap-3.5">
              <div>
                <span className="mb-1.5 block text-[11px] text-muted">Цветовая тема</span>
                <div className="grid grid-cols-2 gap-1.5">
                  {THEME_PRESETS.map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() =>
                        updateActiveProfile((prof) => ({
                          ...prof,
                          theme: { ...prof.theme, ...preset.theme },
                        }))
                      }
                      className={`flex items-center gap-2 rounded-xl border px-2.5 py-2 text-left text-[11.5px] ${
                        profile.theme.preset === preset.id
                          ? "border-white/35 bg-white/10 text-ink"
                          : "border-line bg-panel text-muted hover:text-ink"
                      }`}
                    >
                      <span
                        className="size-3.5 shrink-0 rounded-full border border-white/25"
                        style={{ background: preset.theme.accent }}
                      />
                      <span className="truncate">{preset.label}</span>
                    </button>
                  ))}
                </div>
              </div>

              <div className="grid grid-cols-2 gap-2">
                <ColorField
                  label="Фон"
                  value={profile.theme.bg}
                  onChange={(v) =>
                    updateActiveProfile((prof) => ({
                      ...prof,
                      theme: { ...prof.theme, preset: "custom", bg: v },
                    }))
                  }
                />
                <ColorField
                  label="Карточки"
                  value={profile.theme.card}
                  onChange={(v) =>
                    updateActiveProfile((prof) => ({
                      ...prof,
                      theme: { ...prof.theme, preset: "custom", card: v },
                    }))
                  }
                />
                <ColorField
                  label="Текст"
                  value={profile.theme.ink}
                  onChange={(v) =>
                    updateActiveProfile((prof) => ({
                      ...prof,
                      theme: { ...prof.theme, preset: "custom", ink: v },
                    }))
                  }
                />
                <ColorField
                  label="Акцент"
                  value={profile.theme.accent}
                  onChange={(v) =>
                    updateActiveProfile((prof) => ({
                      ...prof,
                      theme: { ...prof.theme, preset: "custom", accent: v },
                    }))
                  }
                />
              </div>

              <RangeField
                label="Скругление карточек"
                value={profile.theme.radius}
                min={0}
                max={28}
                unit="px"
                onChange={(v) =>
                  updateActiveProfile((prof) => ({
                    ...prof,
                    theme: { ...prof.theme, radius: v },
                  }))
                }
              />

              <RangeField
                label="Отступы сетки"
                value={profile.theme.gap}
                min={4}
                max={20}
                unit="px"
                onChange={(v) =>
                  updateActiveProfile((prof) => ({
                    ...prof,
                    theme: { ...prof.theme, gap: v },
                  }))
                }
              />

              <label className="flex flex-col gap-1">
                <span className="text-[11px] text-muted">Частота обновления данных</span>
                <select
                  value={config.refreshMs}
                  onChange={(e) =>
                    commitConfig((prev) => ({
                      ...prev,
                      refreshMs: Number(e.target.value) || 500,
                    }))
                  }
                  className="rounded-xl border border-line bg-panel px-2.5 py-1.5 text-[12px] text-ink outline-none"
                >
                  <option value={250}>250 мс (4 Гц — плавный FPS)</option>
                  <option value={500}>500 мс (2 Гц — баланс)</option>
                  <option value={1000}>1000 мс (1 Гц — экономно)</option>
                </select>
              </label>

              <div className="flex flex-col gap-1.5 border-t border-line pt-3">
                <ToggleRow
                  label="Верхняя шапка (имя ПК и часы)"
                  checked={profile.showHeader}
                  onChange={(v) => updateActiveProfile((p) => ({ ...p, showHeader: v }))}
                />
                <ToggleRow
                  label="Точки страниц снизу"
                  checked={profile.showPageDots}
                  onChange={(v) => updateActiveProfile((p) => ({ ...p, showPageDots: v }))}
                />
                <ToggleRow
                  label="Защита OLED (pixel-shift)"
                  checked={profile.pixelShift}
                  onChange={(v) => updateActiveProfile((p) => ({ ...p, pixelShift: v }))}
                />
                <ToggleRow
                  label="Не гасить экран (Wake Lock)"
                  checked={profile.wakeLock}
                  onChange={(v) => updateActiveProfile((p) => ({ ...p, wakeLock: v }))}
                />
              </div>

              <div className="border-t border-line pt-3">
                <span className="mb-1.5 block text-[11px] text-muted">
                  Сбросить готовый шаблон
                </span>
                <div className="flex flex-wrap gap-1.5">
                  <button
                    type="button"
                    onClick={() => void handleResetPreset("gaming-hud")}
                    className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-muted hover:text-ink"
                  >
                    Игровой HUD
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleResetPreset("pc-monitor")}
                    className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-muted hover:text-ink"
                  >
                    Мониторинг ПК
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleResetPreset("portrait-desk")}
                    className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-muted hover:text-ink"
                  >
                    Вертикальный
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      </aside>

      {/* Модалка QR-кода */}
      {showQrModal && status?.url ? (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm"
          onClick={() => setShowQrModal(false)}
        >
          <div
            className="flex w-full max-w-[360px] flex-col items-center gap-3 rounded-3xl border border-line bg-surface p-6 text-center"
            onClick={(e) => e.stopPropagation()}
          >
            <p className="m-0 text-[15px] font-semibold text-ink">
              Подключи телефон как второй экран
            </p>
            <p className="m-0 text-[12px] text-muted">
              Отсканируй QR-код камерой телефона или в Lumen Companion. Все правки в конструкторе сразу появятся на экране.
            </p>
            <QrCodeSvg value={status.url} size={200} />
            <code className="w-full break-all rounded-xl border border-line bg-panel px-3 py-2 text-[11px] text-ink">
              {status.url}
            </code>
            <button
              type="button"
              onClick={() => setShowQrModal(false)}
              className="w-full rounded-xl border border-line bg-panel py-2 text-[12px] font-medium text-ink hover:bg-raised"
            >
              Готово
            </button>
          </div>
        </div>
      ) : null}
    </div>
  );
}

function ToggleRow({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={checked}
      onClick={() => onChange(!checked)}
      className="flex w-full items-center justify-between gap-2 rounded-xl border border-line bg-panel px-2.5 py-2 text-left text-[11.5px] text-ink hover:bg-raised"
    >
      <span className="truncate">{label}</span>
      <span
        className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold ${
          checked
            ? "bg-[color-mix(in_srgb,var(--color-signal)_18%,transparent)] text-signal"
            : "bg-white/5 text-muted"
        }`}
      >
        {checked ? "вкл" : "выкл"}
      </span>
    </button>
  );
}

function ColorField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (next: string) => void;
}) {
  return (
    <label className="flex items-center justify-between gap-2 rounded-xl border border-line bg-panel px-2.5 py-1.5">
      <span className="text-[11px] text-muted">{label}</span>
      <input
        type="color"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="size-6 cursor-pointer rounded border-0 bg-transparent p-0"
      />
    </label>
  );
}

function RangeField({
  label,
  value,
  min,
  max,
  unit,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  unit: string;
  onChange: (next: number) => void;
}) {
  return (
    <label className="flex flex-col gap-1">
      <div className="flex justify-between text-[11px]">
        <span className="text-muted">{label}</span>
        <span className="font-mono text-ink">
          {value}
          {unit}
        </span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="w-full accent-[var(--color-signal)]"
      />
    </label>
  );
}
