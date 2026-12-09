import type { DetectTarget } from "@shared/model/types";
import { clampRect, handlePoints } from "./geometry";
import type { Annotation, Rect } from "./types";

export type OverlayRenderState = {
  scale: number;
  selection: Rect | null;
  hoveredTarget: DetectTarget | null;
  annotations: Annotation[];
  draft: Annotation | null;
};

function drawAnnotation(
  ctx: CanvasRenderingContext2D,
  baseCanvas: HTMLCanvasElement | null,
  item: Annotation,
  screenW: number,
  screenH: number,
) {
  if (item.kind === "blur") {
    const r = clampRect(item.rect, screenW, screenH);
    if (r.width < 2 || r.height < 2) return;
    if (!baseCanvas) {
      ctx.save();
      ctx.fillStyle = "rgba(24, 24, 27, 0.55)";
      ctx.fillRect(r.x, r.y, r.width, r.height);
      ctx.restore();
      return;
    }
    ctx.save();
    ctx.beginPath();
    ctx.rect(r.x, r.y, r.width, r.height);
    ctx.clip();
    // Paint crisp background first so blur edges never fade to transparent.
    ctx.drawImage(baseCanvas, r.x, r.y, r.width, r.height, r.x, r.y, r.width, r.height);
    const pad = Math.ceil(item.strength * 2);
    const sx = Math.max(0, r.x - pad);
    const sy = Math.max(0, r.y - pad);
    const sr = Math.min(baseCanvas.width, r.x + r.width + pad);
    const sb = Math.min(baseCanvas.height, r.y + r.height + pad);
    const sw = Math.max(1, sr - sx);
    const sh = Math.max(1, sb - sy);
    ctx.filter = `blur(${item.strength}px)`;
    ctx.drawImage(baseCanvas, sx, sy, sw, sh, sx, sy, sw, sh);
    ctx.restore();
    return;
  }

  if (item.kind === "pen") {
    const pts = item.points;
    if (pts.length === 0) return;
    ctx.save();
    ctx.strokeStyle = item.color;
    ctx.fillStyle = item.color;
    ctx.lineWidth = item.width;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    if (pts.length === 1) {
      ctx.beginPath();
      ctx.arc(pts[0].x, pts[0].y, item.width / 2, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
      return;
    }
    ctx.beginPath();
    ctx.moveTo(pts[0].x, pts[0].y);
    for (let i = 1; i < pts.length - 1; i += 1) {
      const mx = (pts[i].x + pts[i + 1].x) / 2;
      const my = (pts[i].y + pts[i + 1].y) / 2;
      ctx.quadraticCurveTo(pts[i].x, pts[i].y, mx, my);
    }
    const last = pts[pts.length - 1];
    ctx.lineTo(last.x, last.y);
    ctx.stroke();
    ctx.restore();
    return;
  }

  if (item.kind === "rect") {
    if (item.rect.width < 1 || item.rect.height < 1) return;
    ctx.save();
    ctx.strokeStyle = item.color;
    ctx.lineWidth = item.width;
    ctx.lineJoin = "miter";
    ctx.strokeRect(item.rect.x, item.rect.y, item.rect.width, item.rect.height);
    ctx.restore();
    return;
  }

  if (item.kind === "arrow") {
    const dx = item.to.x - item.from.x;
    const dy = item.to.y - item.from.y;
    const len = Math.hypot(dx, dy);
    if (len < 2) return;
    const angle = Math.atan2(dy, dx);
    const headLen = Math.min(len * 0.65, Math.max(12, item.width * 3.4));
    const headHalf = headLen * 0.48;
    const shaftEndX = item.to.x - Math.cos(angle) * (headLen * 0.68);
    const shaftEndY = item.to.y - Math.sin(angle) * (headLen * 0.68);

    ctx.save();
    ctx.strokeStyle = item.color;
    ctx.fillStyle = item.color;
    ctx.lineWidth = item.width;
    ctx.lineCap = "round";
    ctx.beginPath();
    ctx.moveTo(item.from.x, item.from.y);
    ctx.lineTo(shaftEndX, shaftEndY);
    ctx.stroke();

    const baseX = item.to.x - Math.cos(angle) * headLen;
    const baseY = item.to.y - Math.sin(angle) * headLen;
    const perpX = -Math.sin(angle) * headHalf;
    const perpY = Math.cos(angle) * headHalf;

    ctx.beginPath();
    ctx.moveTo(item.to.x, item.to.y);
    ctx.lineTo(baseX + perpX, baseY + perpY);
    ctx.lineTo(baseX - perpX, baseY - perpY);
    ctx.closePath();
    ctx.fill();
    ctx.restore();
  }
}

export function renderAnnotations(
  ctx: CanvasRenderingContext2D,
  baseCanvas: HTMLCanvasElement | null,
  annotations: Annotation[],
  draft: Annotation | null,
  screenW = baseCanvas?.width ?? 0,
  screenH = baseCanvas?.height ?? 0,
) {
  for (const item of annotations) {
    drawAnnotation(ctx, baseCanvas, item, screenW, screenH);
  }
  if (draft) {
    drawAnnotation(ctx, baseCanvas, draft, screenW, screenH);
  }
}

function drawBadge(
  ctx: CanvasRenderingContext2D,
  anchor: Rect,
  text: string,
  scale: number,
  screenW: number,
  accent: string,
) {
  ctx.save();
  const fontSize = Math.round(12 * scale);
  ctx.font = `500 ${fontSize}px "Geist Variable", "Segoe UI", sans-serif`;
  const padX = Math.round(8 * scale);
  const h = Math.round(22 * scale);
  const w = Math.ceil(ctx.measureText(text).width + padX * 2);
  const gap = Math.round(6 * scale);
  let x = anchor.x;
  if (x + w > screenW - gap) x = Math.max(gap, screenW - w - gap);
  let y = anchor.y - h - gap;
  if (y < gap) y = anchor.y + gap;

  const r = Math.round(6 * scale);
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, r);
  ctx.fillStyle = "rgba(16, 16, 18, 0.88)";
  ctx.fill();
  ctx.lineWidth = Math.max(1, Math.round(scale));
  ctx.strokeStyle = accent;
  ctx.stroke();

  ctx.fillStyle = "#f4f4f5";
  ctx.textBaseline = "middle";
  ctx.fillText(text, x + padX, y + h / 2);
  ctx.restore();
}

export function renderOverlay(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  baseCanvas: HTMLCanvasElement | null,
  state: OverlayRenderState,
  drawBase = false,
) {
  const w = width;
  const h = height;
  const s = Math.max(1, state.scale);

  ctx.clearRect(0, 0, w, h);
  if (drawBase && baseCanvas) {
    ctx.drawImage(baseCanvas, 0, 0);
  } else {
    // Keep alpha >= 1/255 everywhere so WebView2 never treats cutout pixels as click-through.
    ctx.fillStyle = "rgba(0, 0, 0, 0.004)";
    ctx.fillRect(0, 0, w, h);
  }
  renderAnnotations(ctx, baseCanvas, state.annotations, state.draft, w, h);

  const cutout = state.selection ?? state.hoveredTarget;
  if (cutout) {
    const cx = Math.max(0, Math.min(w, cutout.x));
    const cy = Math.max(0, Math.min(h, cutout.y));
    const cr = Math.max(cx, Math.min(w, cutout.x + cutout.width));
    const cb = Math.max(cy, Math.min(h, cutout.y + cutout.height));
    const cw = cr - cx;
    const ch = cb - cy;

    ctx.save();
    ctx.fillStyle = "rgba(0, 0, 0, 0.42)";
    if (cy > 0) ctx.fillRect(0, 0, w, cy);
    if (cb < h) ctx.fillRect(0, cb, w, h - cb);
    if (cx > 0 && ch > 0) ctx.fillRect(0, cy, cx, ch);
    if (cr < w && ch > 0) ctx.fillRect(cr, cy, w - cr, ch);
    ctx.restore();

    if (state.selection) {
      ctx.save();
      const lw = Math.max(1.5, 1.5 * s);
      ctx.strokeStyle = "rgba(0, 0, 0, 0.65)";
      ctx.lineWidth = lw + 2 * s;
      ctx.strokeRect(cx, cy, cw, ch);
      ctx.strokeStyle = "#f4f4f5";
      ctx.lineWidth = lw;
      ctx.strokeRect(cx, cy, cw, ch);

      const handleSize = Math.round(8 * s);
      const half = handleSize / 2;
      for (const pt of handlePoints({ x: cx, y: cy, width: cw, height: ch })) {
        ctx.fillStyle = "#f4f4f5";
        ctx.strokeStyle = "#101012";
        ctx.lineWidth = Math.max(1, 1.2 * s);
        ctx.fillRect(pt.x - half, pt.y - half, handleSize, handleSize);
        ctx.strokeRect(pt.x - half, pt.y - half, handleSize, handleSize);
      }
      ctx.restore();

      drawBadge(
        ctx,
        { x: cx, y: cy, width: cw, height: ch },
        `${Math.round(cw)} × ${Math.round(ch)}`,
        s,
        w,
        "rgba(244, 244, 245, 0.25)",
      );
    } else if (state.hoveredTarget) {
      const target = state.hoveredTarget;
      ctx.save();
      const lw = Math.max(2, 2 * s);
      ctx.strokeStyle = "rgba(0, 0, 0, 0.65)";
      ctx.lineWidth = lw + 2 * s;
      ctx.strokeRect(cx, cy, cw, ch);
      ctx.strokeStyle = target.kind === "block" ? "#38bdf8" : "#60a5fa";
      ctx.lineWidth = lw;
      ctx.strokeRect(cx, cy, cw, ch);
      ctx.restore();

      const label =
        target.kind === "block" ? "Блок" : target.kind === "window" ? "Окно" : "Экран";
      drawBadge(
        ctx,
        { x: cx, y: cy, width: cw, height: ch },
        `${label} · ${Math.round(cw)} × ${Math.round(ch)}`,
        s,
        w,
        "rgba(56, 189, 248, 0.45)",
      );
    }
  }
}

export type ExportTiming = {
  drawMs: number;
  encodeMs: number;
};

export function exportCroppedPngBase64(
  baseCanvas: HTMLCanvasElement,
  annotations: Annotation[],
  bounds: Rect,
  timing?: ExportTiming,
): string {
  const t0 = performance.now();
  const safe = clampRect(bounds, baseCanvas.width, baseCanvas.height);
  const out = document.createElement("canvas");
  out.width = safe.width;
  out.height = safe.height;
  const ctx = out.getContext("2d");
  if (!ctx) throw new Error("Не удалось создать контекст экспорта");
  ctx.drawImage(
    baseCanvas,
    safe.x,
    safe.y,
    safe.width,
    safe.height,
    0,
    0,
    safe.width,
    safe.height,
  );
  ctx.save();
  ctx.translate(-safe.x, -safe.y);
  renderAnnotations(ctx, baseCanvas, annotations, null);
  ctx.restore();
  const t1 = performance.now();
  const base64 = out.toDataURL("image/png").replace(/^data:image\/png;base64,/, "");
  const t2 = performance.now();
  if (timing) {
    timing.drawMs = t1 - t0;
    timing.encodeMs = t2 - t1;
  }
  return base64;
}
