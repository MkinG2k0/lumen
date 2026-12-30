import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { clampStartMenu, defaultStartMenu } from "@features/start-menu";
import { api, desktop } from "@shared/api";
import {
  isScreenAnchor,
  type DockPrefs,
  type EditorPreviewHit,
  type EditorPreviewItemResult,
  type FeatureId,
  type ShellAnchor,
  type ShellBlock,
  type ShellInlineContainer,
  type ShellLayout,
  type ShellToolsPanel,
  type StartMenuPrefs,
} from "@shared/model/types";
import { clampDock, defaultDock, edgeIsSide } from "../model";
import {
  blockDisplayLabel,
  buildLegacyShellLayout,
  clampShellLayout,
  computeSnapAnchor,
  defaultToolsPanel,
  describeAnchor,
  duplicateShellBlock,
  inlineBlocksFor,
  mergeBlockWithNearestContainer,
  mergeToolsPanelWithNearestContainer,
  removeShellBlock,
  resolveShellLayout,
  SHELL_BLOCK_CATALOG,
  standaloneBlocksFor,
  syncLegacyFromShellLayout,
  type ShellRect,
  type SnapGuide,
} from "../shell-layout";
import { EditorCatalogPanel } from "./editor-catalog";
import { EditorInspectorPanel, type EditorSelection } from "./editor-inspector";
import {
  buildEditorNativePreviewRequest,
  nativeBarRadius,
  nativePreviewRequestKey,
  nativePreviewSpecForBlock,
  nativeSidebarRadius,
  nativeStartMenuRadius,
  resolveInlineBlockIdForHit,
} from "./native-preview";

type PreviewMode = "all" | "toolbar" | "start-menu";

type DragState = {
  kind: "block" | "tools";
  blockId: string;
  startX: number;
  startY: number;
  origX: number;
  origY: number;
  w: number;
  h: number;
  curX: number;
  curY: number;
  anchor: ShellAnchor;
  snappedLabel: string | null;
  guides: SnapGuide[];
  dropContainer: ShellInlineContainer | null;
};

type PendingToolsDrag = {
  startX: number;
  startY: number;
  origX: number;
  origY: number;
  w: number;
  h: number;
  anchor: ShellAnchor;
};

type ResizeState = {
  target: "start-menu" | string;
  axis: "both" | "x" | "y";
  startX: number;
  startY: number;
  origW: number;
  origH: number;
  minW: number;
  minH: number;
  maxW: number;
  maxH: number;
  curW: number;
  curH: number;
};

export function DockEditorScreen() {
  const [dock, setDock] = useState<DockPrefs>(defaultDock);
  const [startMenu, setStartMenu] = useState<StartMenuPrefs>(defaultStartMenu);
  const [layout, setLayout] = useState<ShellLayout>(() =>
    buildLegacyShellLayout(defaultDock(), defaultStartMenu()),
  );
  const [features, setFeatures] = useState<Partial<Record<FeatureId, boolean>>>({});
  const [screenSize, setScreenSize] = useState(() => ({
    w: window.innerWidth || 1920,
    h: window.innerHeight || 1080,
  }));
  const [monitorScale, setMonitorScale] = useState(() => window.devicePixelRatio || 1);
  const [selection, setSelection] = useState<EditorSelection>({ kind: "dock", container: "apps" });
  const [previewMode, setPreviewMode] = useState<PreviewMode>("all");
  const [saving, setSaving] = useState(false);
  const [enablingFeatureId, setEnablingFeatureId] = useState<FeatureId | null>(null);
  const [nativePreviews, setNativePreviews] = useState<Record<string, EditorPreviewItemResult>>({});
  const [sourcesVersion, setSourcesVersion] = useState(0);
  const previewSeqRef = useRef(0);
  const hasNativePreviewRef = useRef(false);
  const lastSourcesVersionRef = useRef(0);
  const prevResizingRef = useRef(false);

  // Native bar sizes returned by Direct2D renderer
  const [measured, setMeasured] = useState<Record<string, { w: number; h: number }>>({});

  // Live drag / resize state
  const [drag, setDrag] = useState<DragState | null>(null);
  const [resize, setResize] = useState<ResizeState | null>(null);
  const pendingToolsDragRef = useRef<PendingToolsDrag | null>(null);
  const suppressToolsClickUntilRef = useRef(0);

  const boot = useCallback(() => {
    void api
      .dockEditorBoot()
      .then((data) => {
        const nextDock = clampDock(data.dock);
        const nextSm = clampStartMenu(data.startMenu);
        const nextLayout = clampShellLayout(data.shellLayout, nextDock, nextSm, data.prayer);
        setDock(nextDock);
        setStartMenu(nextSm);
        setLayout(nextLayout);
        setFeatures(data.features ?? {});
        if (data.monitorWidth > 200 && data.monitorHeight > 200) {
          setScreenSize({ w: data.monitorWidth, h: data.monitorHeight });
        }
        if (Number.isFinite(data.monitorScale) && data.monitorScale >= 0.5) {
          setMonitorScale(data.monitorScale);
        }
        setSourcesVersion((prev) => prev + 1);
      })
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    boot();
    const onResize = () => {
      if (window.innerWidth > 200 && window.innerHeight > 200) {
        setScreenSize({ w: window.innerWidth, h: window.innerHeight });
      }
    };
    window.addEventListener("resize", onResize);
    const subOpened = desktop() ? listen("dock-editor-opened", () => boot()) : null;
    const subSources = desktop()
      ? listen("dock-editor-preview-sources", () => setSourcesVersion((prev) => prev + 1))
      : null;
    return () => {
      window.removeEventListener("resize", onResize);
      if (subOpened) void subOpened.then((drop) => drop());
      if (subSources) void subSources.then((drop) => drop());
    };
  }, [boot]);

  // Escape closes editor without saving
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        void api.dockEditorClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const effectiveStartMenu = useMemo(
    () =>
      resize && resize.target === "start-menu"
        ? { ...startMenu, width: resize.curW, height: resize.curH }
        : startMenu,
    [startMenu, resize],
  );

  const rects = useMemo(
    () =>
      resolveShellLayout({
        screenW: screenSize.w,
        screenH: screenSize.h,
        dock,
        startMenu: effectiveStartMenu,
        layout,
        measured,
      }),
    [screenSize.w, screenSize.h, dock, effectiveStartMenu, layout, measured],
  );

  const visibleStandalone = useMemo(() => {
    const all = standaloneBlocksFor(layout, "all").filter((b) => {
      const fid = SHELL_BLOCK_CATALOG[b.kind].featureId;
      return !fid || features[fid] !== false;
    });
    if (previewMode === "all") return all;
    if (previewMode === "toolbar") return all.filter((b) => b.whenVisible === "toolbar");
    return all;
  }, [layout, previewMode, features]);

  const effectiveLayoutForStage = useMemo<ShellLayout>(
    () => ({
      ...layout,
      blocks: layout.blocks.map((b) => {
        const fid = SHELL_BLOCK_CATALOG[b.kind].featureId;
        if (fid && features[fid] === false) {
          return { ...b, enabled: false };
        }
        return b;
      }),
    }),
    [layout, features],
  );

  const showStartMenu = previewMode !== "toolbar";
  const side = edgeIsSide(dock.appsEdge);

  const nativePreviewRequest = useMemo(
    () =>
      buildEditorNativePreviewRequest({
        dock,
        startMenu: effectiveStartMenu,
        layout: effectiveLayoutForStage,
        features,
        scale: monitorScale,
        showStartMenu,
        visibleStandalone,
        rects,
        resize: resize
          ? { target: resize.target, curW: resize.curW, curH: resize.curH }
          : null,
      }),
    [
      dock,
      effectiveStartMenu,
      effectiveLayoutForStage,
      features,
      monitorScale,
      showStartMenu,
      visibleStandalone,
      rects,
      resize,
    ],
  );

  const nativePreviewKey = useMemo(
    () => nativePreviewRequestKey(nativePreviewRequest, sourcesVersion),
    [nativePreviewRequest, sourcesVersion],
  );

  const nativePreviewRequestRef = useRef(nativePreviewRequest);
  nativePreviewRequestRef.current = nativePreviewRequest;

  useEffect(() => {
    if (!desktop()) return;
    const req = nativePreviewRequestRef.current;
    if (req.items.length === 0) return;

    const resizeJustFinished = prevResizingRef.current && !resize;
    prevResizingRef.current = Boolean(resize);
    const sourcesChanged = sourcesVersion !== lastSourcesVersionRef.current;
    lastSourcesVersionRef.current = sourcesVersion;
    const immediate = !hasNativePreviewRef.current || sourcesChanged || resizeJustFinished;

    let cancelled = false;
    const run = () => {
      const seq = ++previewSeqRef.current;
      void api
        .dockEditorNativePreview(nativePreviewRequestRef.current)
        .then((res) => {
          if (cancelled || seq !== previewSeqRef.current) return;
          if (!res.items.length) return;
          hasNativePreviewRef.current = true;
          setNativePreviews((prev) => {
            const next = { ...prev };
            for (const item of res.items) {
              next[item.id] = item;
            }
            return next;
          });
          const appsItem = res.items.find((i) => i.id === "apps");
          const toolsItem = res.items.find((i) => i.id === "tools");
          if (appsItem || toolsItem) {
            setMeasured((prev) => {
              const nextApps = appsItem
                ? { w: Math.ceil(appsItem.width), h: Math.ceil(appsItem.height) }
                : prev.apps;
              const nextTools = toolsItem
                ? { w: Math.ceil(toolsItem.width), h: Math.ceil(toolsItem.height) }
                : prev.tools;
              if (
                prev.apps?.w === nextApps?.w &&
                prev.apps?.h === nextApps?.h &&
                prev.tools?.w === nextTools?.w &&
                prev.tools?.h === nextTools?.h
              ) {
                return prev;
              }
              return {
                ...prev,
                ...(nextApps ? { apps: nextApps } : {}),
                ...(nextTools ? { tools: nextTools } : {}),
              };
            });
          }
        })
        .catch((err) => {
          console.error("dockEditorNativePreview failed:", err);
        });
    };

    if (immediate) {
      run();
      return () => {
        cancelled = true;
      };
    }

    const timer = window.setTimeout(run, 55);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [nativePreviewKey, resize, sourcesVersion]);

  const updateBlock = useCallback(
    (blockId: string, updater: (block: ShellBlock) => ShellBlock) => {
      setLayout((prev) => ({
        ...prev,
        blocks: prev.blocks.map((b) => (b.id === blockId ? updater(b) : b)),
      }));
    },
    [],
  );

  const updateToolsPanel = useCallback(
    (updater: (panel: ShellToolsPanel) => ShellToolsPanel) => {
      setLayout((prev) => ({
        ...prev,
        toolsPanel: updater(prev.toolsPanel ?? defaultToolsPanel(dock)),
      }));
    },
    [dock],
  );

  const removeBlock = useCallback(
    (blockId: string) => {
      const target = layout.blocks.find((b) => b.id === blockId);
      if (!target) return;
      const next = removeShellBlock(layout, blockId, rects);
      if (next === layout) return;
      setLayout(next);
      const fallback = next.blocks.find((b) => b.kind === target.kind);
      setSelection(
        fallback ? { kind: "block", blockId: fallback.id } : { kind: "dock", container: "apps" },
      );
    },
    [layout, rects],
  );

  const toggleBlock = useCallback(
    (blockId: string) => {
      const target = layout.blocks.find((b) => b.id === blockId);
      if (!target || target.kind === "apps") return;
      const sameKindCount = layout.blocks.filter((b) => b.kind === target.kind).length;
      if (target.enabled && sameKindCount > 1) {
        removeBlock(blockId);
        return;
      }
      setLayout((prev) => ({
        ...prev,
        blocks: prev.blocks.map((b) =>
          b.id === blockId ? { ...b, enabled: !b.enabled } : b,
        ),
      }));
      setSelection({ kind: "block", blockId });
    },
    [layout, removeBlock],
  );

  const duplicateBlock = useCallback(
    (sourceBlockId: string) => {
      const result = duplicateShellBlock(layout, sourceBlockId, {
        rects,
        screenW: screenSize.w,
        screenH: screenSize.h,
        margin: dock.margin,
        dockHeight: dock.height,
      });
      if (!result) return;
      setLayout(result.layout);
      setSelection({ kind: "block", blockId: result.created.id });
      if (previewMode === "toolbar" && result.created.whenVisible === "start-menu") {
        setPreviewMode("all");
      }
    },
    [layout, rects, screenSize.w, screenSize.h, dock.margin, dock.height, previewMode],
  );

  const enableFeatureAndAdd = useCallback(async (featureId: FeatureId, blockId: string) => {
    setEnablingFeatureId(featureId);
    try {
      await api.setFeature(featureId, true);
      setFeatures((prev) => ({ ...prev, [featureId]: true }));
      setLayout((prev) => ({
        ...prev,
        blocks: prev.blocks.map((b) => (b.id === blockId ? { ...b, enabled: true } : b)),
      }));
      setSelection({ kind: "block", blockId });
    } catch {
      // Ignore if backend rejects
    } finally {
      setEnablingFeatureId(null);
    }
  }, []);

  const reorderInline = useCallback(
    (container: ShellInlineContainer, blockId: string, delta: -1 | 1) => {
      setLayout((prev) => {
        const list = inlineBlocksFor(prev, container, { showAll: true });
        const idx = list.findIndex((b) => b.id === blockId);
        const nextIdx = idx + delta;
        if (idx < 0 || nextIdx < 0 || nextIdx >= list.length) return prev;
        const swapped = [...list];
        const [item] = swapped.splice(idx, 1);
        swapped.splice(nextIdx, 0, item);
        const orderMap = new Map(swapped.map((b, i) => [b.id, i]));
        return {
          ...prev,
          blocks: prev.blocks.map((b) => {
            const o = orderMap.get(b.id);
            if (o === undefined || b.placement.mode !== "inline") return b;
            return { ...b, placement: { ...b.placement, order: o } };
          }),
        };
      });
    },
    [],
  );

  const setInlineOrder = useCallback(
    (container: ShellInlineContainer, orderedIds: string[]) => {
      setLayout((prev) => {
        const list = inlineBlocksFor(prev, container, { showAll: true });
        const validIds = new Set(list.map((b) => b.id));
        const nextOrder: string[] = [];
        for (const id of orderedIds) {
          if (validIds.has(id) && !nextOrder.includes(id)) nextOrder.push(id);
        }
        for (const b of list) {
          if (!nextOrder.includes(b.id)) nextOrder.push(b.id);
        }
        const unchanged =
          nextOrder.length === list.length &&
          nextOrder.every((id, i) => list[i]?.id === id);
        if (unchanged) return prev;
        const orderMap = new Map(nextOrder.map((id, i) => [id, i]));
        return {
          ...prev,
          blocks: prev.blocks.map((b) => {
            const o = orderMap.get(b.id);
            if (o === undefined || b.placement.mode !== "inline") return b;
            return { ...b, placement: { ...b.placement, order: o } };
          }),
        };
      });
    },
    [],
  );

  const handleSave = async () => {
    setSaving(true);
    try {
      const synced = syncLegacyFromShellLayout(layout, dock, startMenu);
      await api.setShellLayout({
        shellLayout: layout,
        dock: synced.dock,
        startMenu: synced.startMenu,
        prayerShowInToolbar: synced.prayerShowInToolbar,
        weatherShowInToolbar: synced.weatherShowInToolbar,
      });
      await api.dockEditorClose();
    } finally {
      setSaving(false);
    }
  };

  const handleReset = () => {
    const freshDock = defaultDock();
    const freshSm = defaultStartMenu();
    setDock(freshDock);
    setStartMenu(freshSm);
    setLayout(buildLegacyShellLayout(freshDock, freshSm));
    setSelection({ kind: "dock", container: "apps" });
  };

  // Pointer move/up handlers on the fullscreen stage
  const handleStagePointerMove = (e: React.PointerEvent) => {
    let activeDrag = drag;
    if (!activeDrag && pendingToolsDragRef.current) {
      const p = pendingToolsDragRef.current;
      if (Math.hypot(e.clientX - p.startX, e.clientY - p.startY) >= 4) {
        pendingToolsDragRef.current = null;
        suppressToolsClickUntilRef.current = Date.now() + 400;
        setSelection({ kind: "dock", container: "tools" });
        activeDrag = {
          kind: "tools",
          blockId: "tools",
          startX: p.startX,
          startY: p.startY,
          origX: p.origX,
          origY: p.origY,
          w: p.w,
          h: p.h,
          curX: p.origX,
          curY: p.origY,
          anchor: p.anchor,
          snappedLabel: null,
          guides: [],
          dropContainer: null,
        };
      }
    }

    if (activeDrag) {
      const rawX = activeDrag.origX + (e.clientX - activeDrag.startX);
      const rawY = activeDrag.origY + (e.clientY - activeDrag.startY);
      const isToolsDrag = activeDrag.kind === "tools";
      const block = isToolsDrag ? null : layout.blocks.find((b) => b.id === activeDrag.blockId);
      const meta = block ? SHELL_BLOCK_CATALOG[block.kind] : null;

      // Check if cursor is hovering over tools or apps bar for inline drop (standalone blocks only)
      let dropContainer: ShellInlineContainer | null = null;
      if (!isToolsDrag && meta?.allowInline) {
        const overRect = (r?: ShellRect) =>
          r &&
          e.clientX >= r.x - 6 &&
          e.clientX <= r.x + r.w + 6 &&
          e.clientY >= r.y - 6 &&
          e.clientY <= r.y + r.h + 6;
        if (overRect(rects.tools)) dropContainer = "tools";
        else if (overRect(rects.apps)) dropContainer = "apps";
      }

      const snapTargets: Record<string, ShellRect> = {};
      if (rects.apps) snapTargets.apps = rects.apps;
      if (!isToolsDrag && rects.tools) snapTargets.tools = rects.tools;
      if (showStartMenu && rects["start-menu"]) snapTargets["start-menu"] = rects["start-menu"];
      for (const b of visibleStandalone) {
        if (b.id === activeDrag.blockId || !rects[b.id]) continue;
        if (
          isToolsDrag &&
          b.placement.mode === "standalone" &&
          !isScreenAnchor(b.placement.anchor) &&
          b.placement.anchor.target === "tools"
        ) {
          continue;
        }
        snapTargets[b.id] = rects[b.id];
      }

      const snapped = computeSnapAnchor({
        blockId: activeDrag.blockId,
        dragRect: { x: rawX, y: rawY, w: activeDrag.w, h: activeDrag.h },
        targets: snapTargets,
        screenW: screenSize.w,
        screenH: screenSize.h,
        margin: dock.style === "notch" ? 0 : dock.margin,
      });

      setDrag({
        ...activeDrag,
        curX: dropContainer ? rawX : snapped.x,
        curY: dropContainer ? rawY : snapped.y,
        anchor: snapped.anchor,
        snappedLabel: dropContainer
          ? `Встроить в «${dropContainer === "tools" ? "Правую панель" : "Приложения"}»`
          : snapped.snappedLabel,
        guides: dropContainer ? [] : snapped.guides,
        dropContainer,
      });
      return;
    }

    if (resize) {
      const dx = e.clientX - resize.startX;
      const dy = e.clientY - resize.startY;
      const nextW =
        resize.axis === "y"
          ? resize.origW
          : Math.max(resize.minW, Math.min(resize.maxW, Math.round((resize.origW + dx) / 4) * 4));
      const nextH =
        resize.axis === "x"
          ? resize.origH
          : Math.max(resize.minH, Math.min(resize.maxH, Math.round((resize.origH + dy) / 4) * 4));
      setResize({ ...resize, curW: nextW, curH: nextH });
    }
  };

  const handleStagePointerUp = () => {
    pendingToolsDragRef.current = null;
    if (drag) {
      const done = drag;
      setDrag(null);
      if (done.kind === "tools") {
        suppressToolsClickUntilRef.current = Date.now() + 250;
        updateToolsPanel(() => ({
          anchor: done.anchor,
          mergeNotch: false,
        }));
      } else if (done.dropContainer) {
        const targetContainer = done.dropContainer;
        const siblings = inlineBlocksFor(layout, targetContainer, { showAll: true });
        updateBlock(done.blockId, (b) => ({
          ...b,
          placement: { mode: "inline", container: targetContainer, order: siblings.length },
        }));
      } else {
        updateBlock(done.blockId, (b) =>
          b.placement.mode === "standalone"
            ? { ...b, placement: { ...b.placement, anchor: done.anchor } }
            : b,
        );
      }
      return;
    }

    if (resize) {
      const done = resize;
      setResize(null);
      if (done.target === "start-menu") {
        setStartMenu((prev) => clampStartMenu({ ...prev, width: done.curW, height: done.curH }));
      } else {
        updateBlock(done.target, (b) =>
          b.placement.mode === "standalone"
            ? {
                ...b,
                placement: {
                  ...b.placement,
                  width: done.curW,
                  height: done.curH,
                  autoSize: false,
                },
              }
            : b,
        );
      }
    }
  };

  const selectedBlockId = selection.kind === "block" ? selection.blockId : null;
  const effectiveToolsPanel = layout.toolsPanel ?? defaultToolsPanel(dock);
  const isToolsSelected = selection.kind === "dock" && selection.container === "tools";
  const isDraggingTools = drag?.kind === "tools";
  const nativeStartPreview = nativePreviews["start-menu"] ?? null;
  const nativeAppsPreview = nativePreviews.apps ?? null;
  const nativeToolsPreview = nativePreviews.tools ?? null;
  const startMenuBorderRadius = nativeStartMenuRadius(effectiveStartMenu);
  const dockBarBorderRadius = nativeBarRadius(dock);

  const renderNativeBarHits = (
    container: ShellInlineContainer,
    hits: EditorPreviewHit[] | undefined,
    suppressClick?: () => boolean,
  ) =>
    hits?.map((hit, index) => {
      const blockId = resolveInlineBlockIdForHit(effectiveLayoutForStage, container, hit.kind);
      if (!blockId) return null;
      const isSelected = selectedBlockId === blockId;
      return (
        <div
          key={`${container}-${hit.kind}-${index}`}
          data-shell-block={blockId}
          style={{
            position: "absolute",
            left: `${hit.x}px`,
            top: `${hit.y}px`,
            width: `${hit.w}px`,
            height: `${hit.h}px`,
          }}
          onClick={(e) => {
            e.stopPropagation();
            if (suppressClick?.()) return;
            setSelection({ kind: "block", blockId });
          }}
          className={`rounded-md transition-shadow ${
            isSelected
              ? "bg-[#eabb39]/14 ring-2 ring-[#eabb39]"
              : "hover:ring-1 hover:ring-white/45"
          }`}
        />
      );
    });
  const handleMergeBlockWithNearest = (blockId: string) => {
    updateBlock(blockId, (b) =>
      mergeBlockWithNearestContainer(b, layout, rects, side),
    );
  };
  const handleMergeToolsWithNearest = () => {
    setLayout((prev) => ({
      ...prev,
      toolsPanel: mergeToolsPanelWithNearestContainer(prev, dock, rects),
    }));
  };

  return (
    <div
      className="relative h-screen w-screen overflow-hidden bg-black/58 backdrop-blur-[2px] select-none"
      onPointerMove={handleStagePointerMove}
      onPointerUp={handleStagePointerUp}
      onPointerCancel={handleStagePointerUp}
      onClick={() => setSelection({ kind: "dock", container: "apps" })}
    >
      {/* Top floating action bar */}
      <header
        className="fixed top-4 left-1/2 z-50 flex -translate-x-1/2 items-center gap-2.5 rounded-2xl border border-white/14 bg-[#111216]/95 px-3.5 py-2 text-[12px] text-white shadow-[0_16px_48px_rgba(0,0,0,0.65)] backdrop-blur-xl"
        onClick={(e) => e.stopPropagation()}
      >
        <span className="font-semibold tracking-tight text-white">Конструктор тулбара и Пуска</span>
        <span className="h-4 w-px bg-white/12" />
        <div className="flex items-center gap-0.5 rounded-lg bg-white/6 p-0.5">
          {(
            [
              { id: "all", label: "Всё вместе" },
              { id: "toolbar", label: "Только тулбар" },
              { id: "start-menu", label: "С Пуском" },
            ] as const
          ).map((m) => (
            <button
              key={m.id}
              type="button"
              onClick={() => setPreviewMode(m.id)}
              className={`rounded-md px-2 py-1 text-[11px] transition-colors ${
                previewMode === m.id
                  ? "bg-[#eabb39]/24 text-[#f7d877]"
                  : "text-white/60 hover:text-white"
              }`}
            >
              {m.label}
            </button>
          ))}
        </div>
        <span className="h-4 w-px bg-white/12" />
        <button
          type="button"
          onClick={handleReset}
          className="rounded-lg border border-white/12 bg-white/5 px-2.5 py-1 text-[11.5px] text-white/80 hover:bg-white/12 hover:text-white"
        >
          Сбросить
        </button>
        <button
          type="button"
          onClick={() => void api.dockEditorClose()}
          className="rounded-lg border border-white/12 bg-white/5 px-2.5 py-1 text-[11.5px] text-white/80 hover:bg-white/12 hover:text-white"
        >
          Отмена
        </button>
        <button
          type="button"
          disabled={saving}
          onClick={() => void handleSave()}
          className="rounded-lg bg-[#eabb39] px-3 py-1 text-[11.5px] font-semibold text-black hover:bg-[#f2ca59] disabled:opacity-60"
        >
          {saving ? "Сохраняю…" : "Сохранить"}
        </button>
      </header>

      {/* Magnetic snap guide lines */}
      {drag?.guides.map((g, idx) =>
        g.axis === "x" ? (
          <div
            key={`gx-${idx}`}
            className="pointer-events-none fixed z-30 w-px bg-[#eabb39] shadow-[0_0_8px_#eabb39]"
            style={{ left: `${g.pos}px`, top: `${g.from}px`, height: `${Math.max(4, g.to - g.from)}px` }}
          />
        ) : (
          <div
            key={`gy-${idx}`}
            className="pointer-events-none fixed z-30 h-px bg-[#eabb39] shadow-[0_0_8px_#eabb39]"
            style={{ top: `${g.pos}px`, left: `${g.from}px`, width: `${Math.max(4, g.to - g.from)}px` }}
          />
        ),
      )}

      {/* Start Menu Card on the 1:1 stage */}
      {showStartMenu && rects["start-menu"] ? (
        <div
          style={{
            position: "fixed",
            left: `${rects["start-menu"].x}px`,
            top: `${rects["start-menu"].y}px`,
            width: `${rects["start-menu"].w}px`,
            height: `${rects["start-menu"].h}px`,
            borderRadius: `${startMenuBorderRadius}px`,
          }}
          onClick={(e) => {
            e.stopPropagation();
            setSelection({ kind: "start-menu" });
          }}
          className={`z-10 transition-shadow ${
            selection.kind === "start-menu"
              ? "ring-2 ring-[#eabb39] shadow-[0_0_0_4px_rgba(234,187,57,0.18)]"
              : "hover:ring-1 hover:ring-white/45"
          }`}
        >
          <div
            className="pointer-events-none h-full w-full overflow-hidden"
            style={{ borderRadius: `${startMenuBorderRadius}px` }}
          >
            {nativeStartPreview ? (
              <img
                src={nativeStartPreview.dataUrl}
                alt="Меню «Пуск»"
                draggable={false}
                className="block h-full w-full select-none drop-shadow-[0_14px_34px_rgba(0,0,0,0.45)]"
              />
            ) : (
              <div className="flex h-full w-full items-center justify-center border border-white/10 bg-[#12141a]/80 text-[12px] text-white/45">
                Меню «Пуск»
              </div>
            )}
          </div>
          <span className="pointer-events-none absolute -top-6 left-3 rounded-md bg-black/75 px-2 py-0.5 text-[10.5px] font-medium text-white/85">
            Меню «Пуск» ({effectiveStartMenu.width} × {effectiveStartMenu.height})
          </span>
          {/* Resize handle for Start Menu */}
          <div
            title="Потяни чтобы изменить размер меню «Пуск»"
            onPointerDown={(e) => {
              e.stopPropagation();
              e.currentTarget.setPointerCapture(e.pointerId);
              setSelection({ kind: "start-menu" });
              setResize({
                target: "start-menu",
                axis: "both",
                startX: e.clientX,
                startY: e.clientY,
                origW: startMenu.width,
                origH: startMenu.height,
                minW: 520,
                minH: 400,
                maxW: 960,
                maxH: 820,
                curW: startMenu.width,
                curH: startMenu.height,
              });
            }}
            className="absolute -right-1.5 -bottom-1.5 z-20 flex size-5 cursor-nwse-resize items-center justify-center rounded-full border border-white/40 bg-[#eabb39] text-[10px] font-bold text-black shadow-lg"
          >
            ⤡
          </div>
        </div>
      ) : null}

      {/* Taskbar Apps Bar */}
      <div
        style={{
          position: "fixed",
          left: `${rects.apps.x}px`,
          top: `${rects.apps.y}px`,
          borderRadius: `${dockBarBorderRadius}px`,
        }}
        onClick={(e) => {
          e.stopPropagation();
          setSelection({ kind: "dock", container: "apps" });
        }}
        className={`z-20 transition-shadow ${
          drag?.dropContainer === "apps"
            ? "ring-2 ring-emerald-400 shadow-[0_0_24px_rgba(52,211,153,0.45)]"
            : selection.kind === "dock" && selection.container === "apps"
              ? "ring-2 ring-[#eabb39] shadow-[0_0_0_4px_rgba(234,187,57,0.18)]"
              : "hover:ring-1 hover:ring-white/45"
        }`}
      >
        <div
          className="relative"
          style={{
            width: `${nativeAppsPreview?.width ?? rects.apps.w}px`,
            height: `${nativeAppsPreview?.height ?? rects.apps.h}px`,
            borderRadius: `${dockBarBorderRadius}px`,
          }}
        >
          {nativeAppsPreview ? (
            <>
              <img
                src={nativeAppsPreview.dataUrl}
                alt="Тулбар приложений"
                draggable={false}
                className="pointer-events-none block h-full w-full select-none"
              />
              {renderNativeBarHits("apps", nativeAppsPreview.hits)}
            </>
          ) : (
            <div
              className="h-full w-full border border-white/10 bg-[#12141a]/80"
              style={{ borderRadius: `${dockBarBorderRadius}px` }}
            />
          )}
        </div>
        <span className="pointer-events-none absolute -top-6 left-2 rounded-md bg-black/75 px-1.5 py-0.5 text-[10px] text-white/80">
          Тулбар приложений
        </span>
      </div>

      {/* Taskbar Right Tools Bar (draggable + magnetic snap + notch merge) */}
      <div
        style={{
          position: "fixed",
          left: `${isDraggingTools ? drag.curX : rects.tools.x}px`,
          top: `${isDraggingTools ? drag.curY : rects.tools.y}px`,
          borderRadius: `${dockBarBorderRadius}px`,
        }}
        onClick={(e) => {
          e.stopPropagation();
          if (Date.now() < suppressToolsClickUntilRef.current) return;
          setSelection({ kind: "dock", container: "tools" });
        }}
        onPointerDown={(e) => {
          if ((e.target as HTMLElement).closest("button[data-tools-action]")) return;
          e.stopPropagation();
          pendingToolsDragRef.current = {
            startX: e.clientX,
            startY: e.clientY,
            origX: rects.tools.x,
            origY: rects.tools.y,
            w: rects.tools.w,
            h: rects.tools.h,
            anchor: effectiveToolsPanel.anchor,
          };
        }}
        className={`z-20 cursor-grab transition-shadow active:cursor-grabbing ${
          drag?.dropContainer === "tools"
            ? "ring-2 ring-emerald-400 shadow-[0_0_24px_rgba(52,211,153,0.45)]"
            : isToolsSelected
              ? "ring-2 ring-[#eabb39] shadow-[0_0_0_4px_rgba(234,187,57,0.18)]"
              : "hover:ring-1 hover:ring-white/45"
        }`}
      >
        <div
          className="relative"
          style={{
            width: `${nativeToolsPreview?.width ?? rects.tools.w}px`,
            height: `${nativeToolsPreview?.height ?? rects.tools.h}px`,
            borderRadius: `${dockBarBorderRadius}px`,
          }}
        >
          {nativeToolsPreview ? (
            <>
              <img
                src={nativeToolsPreview.dataUrl}
                alt="Правая панель"
                draggable={false}
                className="pointer-events-none block h-full w-full select-none"
              />
              {renderNativeBarHits(
                "tools",
                nativeToolsPreview.hits,
                () => Date.now() < suppressToolsClickUntilRef.current,
              )}
            </>
          ) : (
            <div
              className="h-full w-full border border-white/10 bg-[#12141a]/80"
              style={{ borderRadius: `${dockBarBorderRadius}px` }}
            />
          )}
        </div>
        <div className="pointer-events-none absolute -top-6 right-1 flex items-center gap-1.5 whitespace-nowrap">
          <span className="rounded-md bg-black/80 px-1.5 py-0.5 text-[10px] font-medium text-white">
            Правая панель
          </span>
          {isDraggingTools && drag.snappedLabel ? (
            <span className="rounded-md bg-emerald-500/90 px-1.5 py-0.5 text-[9.5px] font-medium text-black">
              {drag.snappedLabel}
            </span>
          ) : isToolsSelected ? (
            <>
              <span className="rounded-md bg-black/70 px-1.5 py-0.5 text-[9.5px] text-white/70">
                {describeAnchor(effectiveToolsPanel.anchor, layout.blocks)}
              </span>
              {dock.style === "notch" ? (
                <button
                  type="button"
                  data-tools-action="merge"
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={(e) => {
                    e.stopPropagation();
                    handleMergeToolsWithNearest();
                  }}
                  className="pointer-events-auto cursor-pointer rounded-md border border-[#eabb39]/45 bg-[#1b1912]/95 px-2 py-0.5 text-[9.5px] font-medium text-[#f7d877] transition-colors hover:bg-[#eabb39]/25"
                >
                  {effectiveToolsPanel.mergeNotch ? "Разъединить" : "Объединить с ближним"}
                </button>
              ) : null}
            </>
          ) : null}
        </div>
      </div>

      {/* Standalone Modules (draggable + resizable + magnetic snap) */}
      {visibleStandalone.map((block) => {
        const baseRect = rects[block.id];
        if (!baseRect || block.placement.mode !== "standalone") return null;
        const isDragging = drag?.blockId === block.id;
        const isResizing = resize?.target === block.id;
        const x = isDragging ? drag.curX : baseRect.x;
        const y = isDragging ? drag.curY : baseRect.y;
        const w = isResizing ? resize.curW : baseRect.w;
        const h = isResizing ? resize.curH : baseRect.h;
        const isSelected = selectedBlockId === block.id;
        const meta = SHELL_BLOCK_CATALOG[block.kind];
        const nativeSpec = nativePreviewSpecForBlock(block, w, h);
        const nativeBlockPreview = nativeSpec ? (nativePreviews[block.id] ?? null) : null;
        const blockRadius = nativeSpec
          ? nativeSpec.kind === "bar-sensors"
            ? nativeBarRadius(dock, h)
            : nativeSidebarRadius(effectiveStartMenu)
          : 16;

        return (
          <div
            key={block.id}
            style={{
              position: "fixed",
              left: `${x}px`,
              top: `${y}px`,
              width: `${w}px`,
              height: `${h}px`,
              borderRadius: `${blockRadius}px`,
            }}
            onClick={(e) => {
              e.stopPropagation();
              setSelection({ kind: "block", blockId: block.id });
            }}
            onPointerDown={(e) => {
              if ((e.target as HTMLElement).dataset.resizeHandle) return;
              e.stopPropagation();
              e.currentTarget.setPointerCapture(e.pointerId);
              setSelection({ kind: "block", blockId: block.id });
              setDrag({
                kind: "block",
                blockId: block.id,
                startX: e.clientX,
                startY: e.clientY,
                origX: baseRect.x,
                origY: baseRect.y,
                w: baseRect.w,
                h: baseRect.h,
                curX: baseRect.x,
                curY: baseRect.y,
                anchor: block.placement.mode === "standalone" ? block.placement.anchor : { target: "screen", edge: "free", x: baseRect.x, y: baseRect.y },
                snappedLabel: null,
                guides: [],
                dropContainer: null,
              });
            }}
            className={`z-30 cursor-grab active:cursor-grabbing ${
              isSelected
                ? "ring-2 ring-[#eabb39] shadow-[0_0_0_4px_rgba(234,187,57,0.2)]"
                : "ring-1 ring-white/25 hover:ring-white/60"
            }`}
          >
            <div
              className="pointer-events-none h-full w-full overflow-hidden"
              style={{ borderRadius: `${blockRadius}px` }}
            >
              {nativeBlockPreview ? (
                <img
                  src={nativeBlockPreview.dataUrl}
                  alt={blockDisplayLabel(block, layout.blocks, true)}
                  draggable={false}
                  className="block h-full w-full select-none"
                />
              ) : (
                <div
                  className="flex h-full w-full flex-col items-center justify-center gap-1 border border-white/10 bg-[#12141a]/82 px-3 text-center"
                  style={{ borderRadius: `${blockRadius}px` }}
                >
                  <span className="text-[11.5px] font-medium text-white/75">
                    {blockDisplayLabel(block, layout.blocks, true)}
                  </span>
                  {!nativeSpec ? (
                    <span className="text-[10px] text-white/40">
                      {Math.round(w)} × {Math.round(h)}
                    </span>
                  ) : null}
                </div>
              )}
            </div>

            {/* Block badge & anchor hint */}
            <div className="pointer-events-none absolute -top-6 left-1 flex items-center gap-1.5 whitespace-nowrap">
              <span className="rounded-md bg-black/80 px-1.5 py-0.5 text-[10px] font-medium text-white">
                {blockDisplayLabel(block, layout.blocks, true)}
              </span>
              <span className="rounded-md bg-[#eabb39]/25 px-1.5 py-0.5 text-[9.5px] text-[#f7d877]">
                {block.whenVisible === "start-menu" ? "Пуск" : "Тулбар"}
              </span>
              {isDragging && drag.snappedLabel ? (
                <span className="rounded-md bg-emerald-500/90 px-1.5 py-0.5 text-[9.5px] font-medium text-black">
                  {drag.snappedLabel}
                </span>
              ) : isSelected ? (
                <>
                  <span className="rounded-md bg-black/70 px-1.5 py-0.5 text-[9.5px] text-white/70">
                    {describeAnchor(block.placement.anchor, layout.blocks)}
                  </span>
                  {dock.style === "notch" && block.whenVisible === "toolbar" ? (
                    <button
                      type="button"
                      onPointerDown={(e) => e.stopPropagation()}
                      onClick={(e) => {
                        e.stopPropagation();
                        handleMergeBlockWithNearest(block.id);
                      }}
                      className="pointer-events-auto cursor-pointer rounded-md border border-[#eabb39]/45 bg-[#1b1912]/95 px-2 py-0.5 text-[9.5px] font-medium text-[#f7d877] transition-colors hover:bg-[#eabb39]/25"
                    >
                      {block.settings.mergeNotch ? "Разъединить" : "Объединить с ближним"}
                    </button>
                  ) : null}
                </>
              ) : null}
            </div>

            {/* Resize handle */}
            {meta.resizable ? (
              <div
                data-resize-handle="true"
                title="Потяни чтобы изменить размер"
                onPointerDown={(e) => {
                  e.stopPropagation();
                  e.currentTarget.setPointerCapture(e.pointerId);
                  setSelection({ kind: "block", blockId: block.id });
                  setResize({
                    target: block.id,
                    axis: "both",
                    startX: e.clientX,
                    startY: e.clientY,
                    origW: baseRect.w,
                    origH: baseRect.h,
                    minW: meta.minSize.w,
                    minH: meta.minSize.h,
                    maxW: Math.min(meta.maxSize.w, Math.max(meta.minSize.w, screenSize.w - 16)),
                    maxH: Math.min(meta.maxSize.h, Math.max(meta.minSize.h, screenSize.h - 16)),
                    curW: baseRect.w,
                    curH: baseRect.h,
                  });
                }}
                className="absolute -right-1.5 -bottom-1.5 z-20 flex size-5 cursor-nwse-resize items-center justify-center rounded-full border border-white/40 bg-[#eabb39] text-[10px] font-bold text-black shadow-lg"
              >
                ⤡
              </div>
            ) : null}

            {isResizing ? (
              <span className="pointer-events-none absolute right-2 bottom-2 rounded bg-black/85 px-1.5 py-0.5 font-mono text-[10px] text-[#f7d877]">
                {w} × {h}
              </span>
            ) : null}
          </div>
        );
      })}

      {/* Floating Left Catalog Drawer */}
      <EditorCatalogPanel
        layout={layout}
        selectedBlockId={selectedBlockId}
        features={features}
        enablingFeatureId={enablingFeatureId}
        onSelectBlock={(id) => setSelection({ kind: "block", blockId: id })}
        onToggleBlock={toggleBlock}
        onDuplicateBlock={duplicateBlock}
        onEnableFeatureAndAdd={(fid, bid) => void enableFeatureAndAdd(fid, bid)}
      />

      {/* Floating Right Inspector Panel */}
      <EditorInspectorPanel
        selection={selection}
        dock={dock}
        startMenu={effectiveStartMenu}
        layout={layout}
        onSelect={setSelection}
        onDockChange={setDock}
        onStartMenuChange={setStartMenu}
        onBlockUpdate={updateBlock}
        onToolsPanelUpdate={updateToolsPanel}
        onMergeNearest={handleMergeBlockWithNearest}
        onMergeToolsNearest={handleMergeToolsWithNearest}
        onRemoveBlock={removeBlock}
        onReorderInline={reorderInline}
        onSetInlineOrder={setInlineOrder}
      />
    </div>
  );
}
