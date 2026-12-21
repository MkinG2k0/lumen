import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import type { DetectTarget, ScreenshotSessionMeta } from "@shared/model/types";
import {
  clampRect,
  constrainSquareRect,
  exportBounds,
  findTargetAt,
  normalizeRect,
  snapArrowEnd,
} from "./geometry";
import { exportCroppedPngBase64, renderOverlay, type ExportTiming } from "./render";
import { OverlayToolbar } from "./toolbar";
import {
  COLOR_PALETTE,
  SIZE_PRESETS,
  type Annotation,
  type Point,
  type Rect,
  type SizePreset,
  type ToolKind,
} from "./types";

type DragState =
  | { kind: "new-select"; startPt: Point; moved: boolean }
  | { kind: "draw"; tool: Exclude<ToolKind, "select">; startPt: Point };

type ScreenshotTargetsUpdate = {
  seq: number;
  targets: DetectTarget[];
};

async function loadBmpImage(seq: number): Promise<HTMLImageElement> {
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.decoding = "sync";
  img.src = convertFileSrc(String(seq), "lumenshot");
  await img.decode();
  return img;
}

export function ScreenshotOverlay() {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const baseCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const baseSeqRef = useRef<number>(0);
  const basePromiseRef = useRef<{ seq: number; promise: Promise<HTMLCanvasElement> } | null>(null);
  const metaRef = useRef<ScreenshotSessionMeta | null>(null);
  const loadedSeqRef = useRef<number>(0);

  const selectionRef = useRef<Rect | null>(null);
  const hoveredRef = useRef<DetectTarget | null>(null);
  const pointerPtRef = useRef<Point | null>(null);
  const toolRef = useRef<ToolKind>("select");
  const depthOffsetRef = useRef(0);
  const lastWheelPtRef = useRef<Point | null>(null);
  const annotationsRef = useRef<Annotation[]>([]);
  const redoRef = useRef<Annotation[]>([]);
  const draftRef = useRef<Annotation | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const rafRef = useRef<number | null>(null);

  const [ready, setReady] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [tool, setTool] = useState<ToolKind>("select");
  const [color, setColor] = useState<string>(COLOR_PALETTE[0]);
  const [sizePreset, setSizePreset] = useState<SizePreset>("m");
  const [undoCount, setUndoCount] = useState(0);
  const [redoCount, setRedoCount] = useState(0);

  const paintNow = useCallback(() => {
    const canvas = canvasRef.current;
    const meta = metaRef.current;
    if (!canvas || !meta) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const base = baseSeqRef.current === meta.seq ? baseCanvasRef.current : null;
    renderOverlay(
      ctx,
      meta.width,
      meta.height,
      base,
      {
        scale: meta.scale,
        selection: selectionRef.current,
        hoveredTarget: hoveredRef.current,
        annotations: annotationsRef.current,
        draft: draftRef.current,
      },
      false,
    );
  }, []);

  const schedulePaint = useCallback(() => {
    if (rafRef.current !== null) return;
    rafRef.current = window.requestAnimationFrame(() => {
      rafRef.current = null;
      paintNow();
    });
  }, [paintNow]);

  const clearOverlayCanvas = useCallback(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (ctx) {
      ctx.clearRect(0, 0, canvas.width, canvas.height);
    }
  }, []);

  const releaseCanvases = useCallback(() => {
    if (rafRef.current !== null) {
      window.cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
    const canvas = canvasRef.current;
    if (canvas) {
      canvas.width = 0;
      canvas.height = 0;
    }
    const base = baseCanvasRef.current;
    if (base) {
      base.width = 0;
      base.height = 0;
    }
    baseCanvasRef.current = null;
    basePromiseRef.current = null;
    baseSeqRef.current = 0;
    loadedSeqRef.current = 0;
    metaRef.current = null;
    selectionRef.current = null;
    hoveredRef.current = null;
    annotationsRef.current = [];
    redoRef.current = [];
    draftRef.current = null;
    dragRef.current = null;
    setReady(false);
  }, []);

  const syncUndoCounts = useCallback(() => {
    setUndoCount(annotationsRef.current.length);
    setRedoCount(redoRef.current.length);
  }, []);

  const switchTool = useCallback(
    (next: ToolKind) => {
      toolRef.current = next;
      setTool(next);
      if (next !== "select") {
        hoveredRef.current = null;
        selectionRef.current = null;
        schedulePaint();
      }
    },
    [schedulePaint],
  );

  const ensureBaseCanvas = useCallback(
    async (meta: ScreenshotSessionMeta): Promise<HTMLCanvasElement> => {
      if (baseSeqRef.current === meta.seq && baseCanvasRef.current) {
        return baseCanvasRef.current;
      }
      if (basePromiseRef.current?.seq === meta.seq) {
        return basePromiseRef.current.promise;
      }
      const promise = (async () => {
        let base = baseCanvasRef.current;
        if (!base) {
          base = document.createElement("canvas");
          baseCanvasRef.current = base;
        }
        if (base.width !== meta.width) base.width = meta.width;
        if (base.height !== meta.height) base.height = meta.height;
        const baseCtx = base.getContext("2d");
        if (!baseCtx) throw new Error("Не удалось создать холст");

        try {
          const img = await loadBmpImage(meta.seq);
          baseCtx.drawImage(img, 0, 0);
        } catch (protoErr) {
          if (loadedSeqRef.current !== meta.seq) {
            throw protoErr;
          }
          const raw = await api.screenshotFrame(meta.seq);
          const bytes = new Uint8ClampedArray(raw);
          if (bytes.length !== meta.width * meta.height * 4) {
            throw new Error("Неверный размер кадра");
          }
          baseCtx.putImageData(new ImageData(bytes, meta.width, meta.height), 0, 0);
        }

        if (loadedSeqRef.current === meta.seq) {
          baseSeqRef.current = meta.seq;
        }
        return base;
      })();
      basePromiseRef.current = { seq: meta.seq, promise };
      return promise;
    },
    [],
  );

  const loadSession = useCallback(
    async (meta: ScreenshotSessionMeta) => {
      if (loadedSeqRef.current === meta.seq) return;
      loadedSeqRef.current = meta.seq;
      baseSeqRef.current = 0;
      basePromiseRef.current = null;
      setError("");
      setBusy(false);
      const tLoad = performance.now();
      try {
        metaRef.current = meta;
        selectionRef.current = null;
        pointerPtRef.current = null;
        hoveredRef.current = findTargetAt(
          meta.targets,
          meta.width / 2,
          meta.height / 2,
          meta.width,
          meta.height,
          0,
        );
        depthOffsetRef.current = 0;
        lastWheelPtRef.current = null;
        annotationsRef.current = [];
        redoRef.current = [];
        draftRef.current = null;
        dragRef.current = null;

        toolRef.current = "select";
        setTool("select");
        setUndoCount(0);
        setRedoCount(0);
        setReady(true);

        const canvas = canvasRef.current;
        if (canvas) {
          if (canvas.width !== meta.width) canvas.width = meta.width;
          if (canvas.height !== meta.height) canvas.height = meta.height;
        }
        const tPaint0 = performance.now();
        paintNow();
        const tPaint1 = performance.now();
        const tReveal0 = performance.now();
        await api.screenshotReveal(meta.seq);
        const tReveal1 = performance.now();
        void api
          .debugLog(
            "info",
            `[perf:shot:ui] seq=${meta.seq} load_total=${(tReveal1 - tLoad).toFixed(1)}ms mode=backdrop (paint=${(tPaint1 - tPaint0).toFixed(1)} reveal_ipc=${(tReveal1 - tReveal0).toFixed(1)}) ${meta.width}x${meta.height}`,
          )
          .catch(() => undefined);

        // Догружаем пиксели в фоне только для blur-аннотаций и экспорта с пометками.
        void ensureBaseCanvas(meta)
          .then(() => {
            if (
              loadedSeqRef.current === meta.seq &&
              (annotationsRef.current.some((item) => item.kind === "blur") ||
                draftRef.current?.kind === "blur")
            ) {
              schedulePaint();
            }
          })
          .catch(() => undefined);
      } catch (reason) {
        loadedSeqRef.current = 0;
        baseSeqRef.current = 0;
        basePromiseRef.current = null;
        const msg = reason instanceof Error ? reason.message : "Не удалось загрузить экран";
        setError(msg);
        void api.debugLog("error", `screenshot overlay: ${msg}`);
        void api.screenshotCancel();
      }
    },
    [ensureBaseCanvas, paintNow, schedulePaint],
  );

  useEffect(() => {
    if (!desktop()) return;
    let active = true;
    const subSession = listen<ScreenshotSessionMeta>("screenshot-session", (event) => {
      if (active && event.payload) void loadSession(event.payload);
    });
    const subTargets = listen<ScreenshotTargetsUpdate>("screenshot-targets", (event) => {
      if (!active || !event.payload) return;
      const current = metaRef.current;
      if (!current || current.seq !== event.payload.seq) return;
      const nextMeta: ScreenshotSessionMeta = {
        ...current,
        targets: event.payload.targets,
      };
      metaRef.current = nextMeta;
      if (toolRef.current === "select" && !selectionRef.current && !dragRef.current) {
        const pt = pointerPtRef.current ?? { x: nextMeta.width / 2, y: nextMeta.height / 2 };
        hoveredRef.current = findTargetAt(
          nextMeta.targets,
          pt.x,
          pt.y,
          nextMeta.width,
          nextMeta.height,
          depthOffsetRef.current,
        );
        schedulePaint();
      }
    });
    const subClear = listen("screenshot-clear", () => {
      if (active) releaseCanvases();
    });
    void api.screenshotPending().then((pending) => {
      if (active && pending) void loadSession(pending);
    });
    return () => {
      active = false;
      void subSession.then((stop) => stop());
      void subTargets.then((stop) => stop());
      void subClear.then((stop) => stop());
    };
  }, [loadSession, releaseCanvases, schedulePaint]);

  const toImagePoint = useCallback((clientX: number, clientY: number): Point => {
    const canvas = canvasRef.current;
    const meta = metaRef.current;
    if (!canvas || !meta) return { x: 0, y: 0 };
    const rect = canvas.getBoundingClientRect();
    const rx = rect.width > 0 ? (clientX - rect.left) / rect.width : 0;
    const ry = rect.height > 0 ? (clientY - rect.top) / rect.height : 0;
    return {
      x: Math.max(0, Math.min(meta.width, Math.round(rx * meta.width))),
      y: Math.max(0, Math.min(meta.height, Math.round(ry * meta.height))),
    };
  }, []);

  const resolveRegion = useCallback((overrideRect?: Rect | null): { seq: number; bounds: Rect } => {
    const meta = metaRef.current;
    if (!meta) throw new Error("Кадр не готов");
    const target = overrideRect !== undefined ? overrideRect : selectionRef.current;
    const bounds = clampRect(exportBounds(target, meta.width, meta.height), meta.width, meta.height);
    return { seq: meta.seq, bounds };
  }, []);

  const exportSelectionPng = useCallback(
    async (overrideRect?: Rect | null, timing?: ExportTiming): Promise<string> => {
      const meta = metaRef.current;
      if (!meta) throw new Error("Кадр не готов");
      const base = await ensureBaseCanvas(meta);
      const target = overrideRect !== undefined ? overrideRect : selectionRef.current;
      const bounds = exportBounds(target, meta.width, meta.height);
      return exportCroppedPngBase64(base, annotationsRef.current, bounds, timing);
    },
    [ensureBaseCanvas],
  );

  const handleSave = useCallback(
    async (copyToClipboard: boolean, overrideRect?: Rect | null) => {
      if (busy) return;
      setBusy(true);
      setError("");
      const t0 = performance.now();
      const timing: ExportTiming = { drawMs: 0, encodeMs: 0 };
      try {
        if (annotationsRef.current.length === 0) {
          const { seq, bounds } = resolveRegion(overrideRect);
          clearOverlayCanvas();
          const tIpc0 = performance.now();
          await api.screenshotSaveRegion(seq, bounds, copyToClipboard);
          const tIpc1 = performance.now();
          loadedSeqRef.current = 0;
          baseSeqRef.current = 0;
          basePromiseRef.current = null;
          setReady(false);
          void api
            .debugLog(
              "info",
              `[perf:shot:ui] save_region total=${(tIpc1 - t0).toFixed(1)}ms (ipc=${(tIpc1 - tIpc0).toFixed(1)}) ${bounds.width}x${bounds.height}`,
            )
            .catch(() => undefined);
          return;
        }
        const png = await exportSelectionPng(overrideRect, timing);
        const tIpc0 = performance.now();
        await api.screenshotSave(png, copyToClipboard);
        const tIpc1 = performance.now();
        loadedSeqRef.current = 0;
        baseSeqRef.current = 0;
        basePromiseRef.current = null;
        setReady(false);
        void api
          .debugLog(
            "info",
            `[perf:shot:ui] save total=${(tIpc1 - t0).toFixed(1)}ms (crop_draw=${timing.drawMs.toFixed(1)} to_data_url=${timing.encodeMs.toFixed(1)} ipc=${(tIpc1 - tIpc0).toFixed(1)}) b64_kb=${(png.length / 1024).toFixed(1)} ann=${annotationsRef.current.length}`,
          )
          .catch(() => undefined);
      } catch (reason) {
        setError(reason instanceof Error ? reason.message : "Не удалось сохранить скриншот");
        setBusy(false);
      }
    },
    [busy, exportSelectionPng, resolveRegion],
  );

  const handleCopyOnly = useCallback(async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    const t0 = performance.now();
    const timing: ExportTiming = { drawMs: 0, encodeMs: 0 };
    try {
      if (annotationsRef.current.length === 0) {
        const { seq, bounds } = resolveRegion();
        clearOverlayCanvas();
        const tIpc0 = performance.now();
        await api.screenshotCopyRegion(seq, bounds);
        const tIpc1 = performance.now();
        loadedSeqRef.current = 0;
        baseSeqRef.current = 0;
        basePromiseRef.current = null;
        setReady(false);
        void api
          .debugLog(
            "info",
            `[perf:shot:ui] copy_region total=${(tIpc1 - t0).toFixed(1)}ms (ipc=${(tIpc1 - tIpc0).toFixed(1)}) ${bounds.width}x${bounds.height}`,
          )
          .catch(() => undefined);
        return;
      }
      const png = await exportSelectionPng(undefined, timing);
      const tIpc0 = performance.now();
      await api.screenshotCopyOnly(png);
      const tIpc1 = performance.now();
      loadedSeqRef.current = 0;
      baseSeqRef.current = 0;
      basePromiseRef.current = null;
      setReady(false);
      void api
        .debugLog(
          "info",
          `[perf:shot:ui] copy total=${(tIpc1 - t0).toFixed(1)}ms (crop_draw=${timing.drawMs.toFixed(1)} to_data_url=${timing.encodeMs.toFixed(1)} ipc=${(tIpc1 - tIpc0).toFixed(1)}) b64_kb=${(png.length / 1024).toFixed(1)} ann=${annotationsRef.current.length}`,
        )
        .catch(() => undefined);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "Не удалось скопировать скриншот");
      setBusy(false);
    }
  }, [busy, exportSelectionPng, resolveRegion]);

  const handleCancel = useCallback(() => {
    if (busy) return;
    loadedSeqRef.current = 0;
    baseSeqRef.current = 0;
    basePromiseRef.current = null;
    clearOverlayCanvas();
    setReady(false);
    void api.screenshotCancel();
  }, [busy, clearOverlayCanvas]);

  const handleUndo = useCallback(() => {
    if (annotationsRef.current.length === 0) return;
    const last = annotationsRef.current[annotationsRef.current.length - 1];
    annotationsRef.current = annotationsRef.current.slice(0, -1);
    redoRef.current = [...redoRef.current, last];
    syncUndoCounts();
    schedulePaint();
  }, [schedulePaint, syncUndoCounts]);

  const handleRedo = useCallback(() => {
    if (redoRef.current.length === 0) return;
    const last = redoRef.current[redoRef.current.length - 1];
    redoRef.current = redoRef.current.slice(0, -1);
    annotationsRef.current = [...annotationsRef.current, last];
    syncUndoCounts();
    schedulePaint();
  }, [schedulePaint, syncUndoCounts]);

  useEffect(() => {
    if (!ready) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        handleCancel();
        return;
      }
      if (event.key === "Enter" || (event.ctrlKey && event.code === "KeyS")) {
        event.preventDefault();
        void handleSave(true);
        return;
      }
      if (event.ctrlKey && event.code === "KeyC") {
        event.preventDefault();
        void handleCopyOnly();
        return;
      }
      if (event.ctrlKey && event.code === "KeyZ" && !event.shiftKey) {
        event.preventDefault();
        handleUndo();
        return;
      }
      if (
        (event.ctrlKey && event.code === "KeyY") ||
        (event.ctrlKey && event.shiftKey && event.code === "KeyZ")
      ) {
        event.preventDefault();
        handleRedo();
        return;
      }
      if (!event.ctrlKey && !event.altKey && !event.metaKey) {
        if (event.key === "1") switchTool("select");
        else if (event.key === "2") switchTool("pen");
        else if (event.key === "3") switchTool("rect");
        else if (event.key === "4") switchTool("arrow");
        else if (event.key === "5") switchTool("blur");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleCancel, handleCopyOnly, handleRedo, handleSave, handleUndo, ready, switchTool]);

  const handleMouseDown = (event: React.MouseEvent<HTMLCanvasElement>) => {
    if (busy || !ready || event.button !== 0) return;
    const meta = metaRef.current;
    if (!meta) return;
    const pt = toImagePoint(event.clientX, event.clientY);

    if (tool === "select") {
      dragRef.current = { kind: "new-select", startPt: pt, moved: false };
      return;
    }

    const preset = SIZE_PRESETS[sizePreset];
    const strokeW = Math.round(preset.stroke * meta.scale);
    const blurR = Math.round(preset.blur * meta.scale);
    const id = `a-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    dragRef.current = { kind: "draw", tool, startPt: pt };
    if (tool === "pen") {
      draftRef.current = { id, kind: "pen", color, width: strokeW, points: [pt] };
    } else if (tool === "rect") {
      draftRef.current = {
        id,
        kind: "rect",
        color,
        width: strokeW,
        rect: { x: pt.x, y: pt.y, width: 0, height: 0 },
      };
    } else if (tool === "arrow") {
      draftRef.current = { id, kind: "arrow", color, width: strokeW, from: pt, to: pt };
    } else {
      draftRef.current = {
        id,
        kind: "blur",
        strength: blurR,
        rect: { x: pt.x, y: pt.y, width: 0, height: 0 },
      };
    }
    schedulePaint();
  };

  const handleMouseMove = (event: React.MouseEvent<HTMLCanvasElement>) => {
    if (busy || !ready) return;
    const meta = metaRef.current;
    if (!meta) return;
    const pt = toImagePoint(event.clientX, event.clientY);
    pointerPtRef.current = pt;
    const drag = dragRef.current;

    if (!drag) {
      if (tool === "select") {
        if (
          lastWheelPtRef.current &&
          Math.hypot(pt.x - lastWheelPtRef.current.x, pt.y - lastWheelPtRef.current.y) > 12
        ) {
          depthOffsetRef.current = 0;
          lastWheelPtRef.current = null;
        }
        hoveredRef.current = findTargetAt(
          meta.targets,
          pt.x,
          pt.y,
          meta.width,
          meta.height,
          depthOffsetRef.current,
        );
        schedulePaint();
      }
      return;
    }

    if (drag.kind === "new-select") {
      const dist = Math.hypot(pt.x - drag.startPt.x, pt.y - drag.startPt.y);
      if (dist >= 5) {
        drag.moved = true;
        selectionRef.current = clampRect(
          normalizeRect(drag.startPt, pt.x, pt.y),
          meta.width,
          meta.height,
        );
        schedulePaint();
      }
      return;
    }

    const draft = draftRef.current;
    if (!draft) return;
    if (draft.kind === "pen") {
      const last = draft.points[draft.points.length - 1];
      if (!last || Math.hypot(pt.x - last.x, pt.y - last.y) >= 2) {
        draft.points = [...draft.points, pt];
      }
    } else if (draft.kind === "rect" || draft.kind === "blur") {
      const raw = event.shiftKey
        ? constrainSquareRect(drag.startPt, pt.x, pt.y)
        : normalizeRect(drag.startPt, pt.x, pt.y);
      draft.rect = clampRect(raw, meta.width, meta.height);
    } else if (draft.kind === "arrow") {
      draft.to = event.shiftKey ? snapArrowEnd(drag.startPt, pt.x, pt.y) : pt;
    }
    schedulePaint();
  };

  const handleMouseUp = (event: React.MouseEvent<HTMLCanvasElement>) => {
    if (busy || event.button !== 0) return;
    const meta = metaRef.current;
    const drag = dragRef.current;
    dragRef.current = null;
    if (!drag || !meta) return;

    if (drag.kind === "new-select") {
      const pt = toImagePoint(event.clientX, event.clientY);
      if (!drag.moved) {
        const target = clampRect(
          findTargetAt(
            meta.targets,
            pt.x,
            pt.y,
            meta.width,
            meta.height,
            depthOffsetRef.current,
          ),
          meta.width,
          meta.height,
        );
        selectionRef.current = target;
        void handleSave(true, target);
      } else {
        const sel = selectionRef.current;
        if (sel && sel.width >= 8 && sel.height >= 8) {
          void handleSave(true, sel);
        } else {
          selectionRef.current = null;
          schedulePaint();
        }
      }
      return;
    }

    if (drag.kind === "draw") {
      const draft = draftRef.current;
      draftRef.current = null;
      if (!draft) return;
      const valid =
        draft.kind === "pen"
          ? draft.points.length >= 1
          : draft.kind === "arrow"
            ? Math.hypot(draft.to.x - draft.from.x, draft.to.y - draft.from.y) >= 6
            : draft.rect.width >= 3 && draft.rect.height >= 3;
      if (valid) {
        annotationsRef.current = [...annotationsRef.current, draft];
        redoRef.current = [];
        syncUndoCounts();
      }
      schedulePaint();
    }
  };

  const handleWheel = (event: React.WheelEvent<HTMLCanvasElement>) => {
    if (tool !== "select" || selectionRef.current || !metaRef.current) return;
    const meta = metaRef.current;
    const pt = toImagePoint(event.clientX, event.clientY);
    lastWheelPtRef.current = pt;
    const dir = event.deltaY > 0 ? 1 : -1;
    depthOffsetRef.current = Math.max(0, Math.min(12, depthOffsetRef.current + dir));
    hoveredRef.current = findTargetAt(
      meta.targets,
      pt.x,
      pt.y,
      meta.width,
      meta.height,
      depthOffsetRef.current,
    );
    schedulePaint();
  };

  return (
    <div className="fixed inset-0 select-none overflow-hidden bg-transparent">
      <canvas
        ref={canvasRef}
        className="block h-full w-full cursor-crosshair"
        onMouseDown={handleMouseDown}
        onMouseMove={handleMouseMove}
        onMouseUp={handleMouseUp}
        onWheel={handleWheel}
        onContextMenu={(event) => {
          event.preventDefault();
          handleCancel();
        }}
      />

      {ready && (
        <OverlayToolbar
          tool={tool}
          color={color}
          size={sizePreset}
          canUndo={undoCount > 0}
          canRedo={redoCount > 0}
          busy={busy}
          onTool={switchTool}
          onColor={setColor}
          onSize={setSizePreset}
          onUndo={handleUndo}
          onRedo={handleRedo}
          onConfirm={() => void handleSave(true)}
          onCancel={handleCancel}
        />
      )}

      {ready && (
        <div className="pointer-events-none fixed bottom-4 left-1/2 z-20 -translate-x-1/2 rounded-full border border-white/12 bg-[#101012]/86 px-3.5 py-1.5 text-[11px] text-[#d4d4d8] shadow-[0_8px_24px_rgba(0,0,0,0.45)] backdrop-blur-md">
          {tool === "select"
            ? "Клик по окну/блоку или выделение области — сразу сохранит и скопирует · колесо меняет вложенность · Esc отмена"
            : "Нарисуйте пометки и выберите «Область» (1) или нажмите Enter для снимка · Esc отмена"}
        </div>
      )}

      {error && (
        <div className="fixed top-16 left-1/2 z-30 -translate-x-1/2 rounded-xl border border-red-400/35 bg-[#101012]/95 px-3.5 py-2 text-[12px] text-red-200 shadow-lg">
          {error}
        </div>
      )}
    </div>
  );
}
