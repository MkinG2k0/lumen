import { useCallback, useEffect, useRef, useState } from "react";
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
import { exportCroppedPngBase64, renderOverlay } from "./render";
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

export function ScreenshotOverlay() {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const baseCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const metaRef = useRef<ScreenshotSessionMeta | null>(null);
  const loadedSeqRef = useRef<number>(0);

  const selectionRef = useRef<Rect | null>(null);
  const hoveredRef = useRef<DetectTarget | null>(null);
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
    const base = baseCanvasRef.current;
    const meta = metaRef.current;
    if (!canvas || !base || !meta) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    renderOverlay(ctx, base, {
      scale: meta.scale,
      selection: selectionRef.current,
      hoveredTarget: hoveredRef.current,
      annotations: annotationsRef.current,
      draft: draftRef.current,
    });
  }, []);

  const schedulePaint = useCallback(() => {
    if (rafRef.current !== null) return;
    rafRef.current = window.requestAnimationFrame(() => {
      rafRef.current = null;
      paintNow();
    });
  }, [paintNow]);

  const syncUndoCounts = useCallback(() => {
    setUndoCount(annotationsRef.current.length);
    setRedoCount(redoRef.current.length);
  }, []);

  const switchTool = useCallback(
    (next: ToolKind) => {
      setTool(next);
      if (next !== "select") {
        hoveredRef.current = null;
        selectionRef.current = null;
        schedulePaint();
      }
    },
    [schedulePaint],
  );

  const loadSession = useCallback(
    async (meta: ScreenshotSessionMeta) => {
      if (loadedSeqRef.current === meta.seq) return;
      loadedSeqRef.current = meta.seq;
      setError("");
      setBusy(false);
      try {
        const raw = await api.screenshotFrame(meta.seq);
        const bytes = new Uint8ClampedArray(raw);
        if (bytes.length !== meta.width * meta.height * 4) {
          throw new Error("Неверный размер кадра");
        }
        const base = document.createElement("canvas");
        base.width = meta.width;
        base.height = meta.height;
        const baseCtx = base.getContext("2d");
        if (!baseCtx) throw new Error("Не удалось создать холст");
        baseCtx.putImageData(new ImageData(bytes, meta.width, meta.height), 0, 0);

        baseCanvasRef.current = base;
        metaRef.current = meta;
        selectionRef.current = null;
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

        setTool("select");
        setUndoCount(0);
        setRedoCount(0);
        setReady(true);

        const canvas = canvasRef.current;
        if (canvas) {
          canvas.width = meta.width;
          canvas.height = meta.height;
        }
        paintNow();
        await api.screenshotReveal(meta.seq);
        schedulePaint();
      } catch (reason) {
        loadedSeqRef.current = 0;
        const msg = reason instanceof Error ? reason.message : "Не удалось загрузить экран";
        setError(msg);
        void api.debugLog("error", `screenshot overlay: ${msg}`);
        void api.screenshotCancel();
      }
    },
    [paintNow, schedulePaint],
  );

  useEffect(() => {
    if (!desktop()) return;
    let active = true;
    const sub = listen<ScreenshotSessionMeta>("screenshot-session", (event) => {
      if (active && event.payload) void loadSession(event.payload);
    });
    void api.screenshotPending().then((pending) => {
      if (active && pending) void loadSession(pending);
    });
    return () => {
      active = false;
      void sub.then((stop) => stop());
    };
  }, [loadSession]);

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

  const exportSelectionPng = useCallback((overrideRect?: Rect | null): string => {
    const base = baseCanvasRef.current;
    const meta = metaRef.current;
    if (!base || !meta) throw new Error("Кадр не готов");
    const target = overrideRect !== undefined ? overrideRect : selectionRef.current;
    const bounds = exportBounds(target, meta.width, meta.height);
    return exportCroppedPngBase64(base, annotationsRef.current, bounds);
  }, []);

  const handleSave = useCallback(
    async (copyToClipboard: boolean, overrideRect?: Rect | null) => {
      if (busy) return;
      setBusy(true);
      setError("");
      try {
        const png = exportSelectionPng(overrideRect);
        await api.screenshotSave(png, copyToClipboard);
        loadedSeqRef.current = 0;
        setReady(false);
      } catch (reason) {
        setError(reason instanceof Error ? reason.message : "Не удалось сохранить скриншот");
        setBusy(false);
      }
    },
    [busy, exportSelectionPng],
  );

  const handleCopyOnly = useCallback(async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      const png = exportSelectionPng();
      await api.screenshotCopyOnly(png);
      loadedSeqRef.current = 0;
      setReady(false);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "Не удалось скопировать скриншот");
      setBusy(false);
    }
  }, [busy, exportSelectionPng]);

  const handleCancel = useCallback(() => {
    if (busy) return;
    loadedSeqRef.current = 0;
    setReady(false);
    void api.screenshotCancel();
  }, [busy]);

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
