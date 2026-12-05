import { useRef, useState, type PointerEvent as ReactPointerEvent } from "react";

import { glassTop, hitGridCell, MAX_GRID_ROWS, type WidgetKind } from "@entities/panel";

export type DragPayload =
  | { type: "widget"; index: number }
  | { type: "kind"; kind: WidgetKind }
  | { type: "page"; index: number }
  | { type: "resize"; index: number; edge: ResizeEdge };

export type ResizeEdge = "e" | "s" | "se";

export type DropHit =
  | { kind: "click" }
  | { kind: "cell"; col: number; row: number }
  | { kind: "page"; index: number }
  | { kind: "resize"; index: number; col: number; row: number };

function parseHit(raw: string): DropHit | null {
  if (raw.startsWith("p:")) {
    const index = Number(raw.slice(2));
    if (!Number.isInteger(index)) return null;
    return { kind: "page", index };
  }
  return null;
}

function cellFromPoint(x: number, y: number): DropHit | null {
  const glass = document.querySelector(".glass");
  if (glass instanceof HTMLElement) {
    const rect = glass.getBoundingClientRect();
    const inside = x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
    if (inside) {
      const zoom = rect.width / 800;
      const localX = (x - rect.left) / zoom;
      const localY = (y - rect.top) / zoom;
      const header = glass.dataset.header !== "0";
      const maxRow = Number(glass.dataset.rows) || MAX_GRID_ROWS;
      const { col, row } = hitGridCell(localX, localY, header, maxRow);
      return { kind: "cell", col, row };
    }
  }
  for (const node of document.elementsFromPoint(x, y)) {
    if (!(node instanceof Element)) continue;
    const slot = node.closest("[data-slot]");
    if (slot instanceof HTMLElement && slot.dataset.slot?.startsWith("p:")) {
      return parseHit(slot.dataset.slot);
    }
  }
  return null;
}

export function usePointerDrag(onDrop: (payload: DragPayload, hit: DropHit | null) => void) {
  const onDropRef = useRef(onDrop);
  onDropRef.current = onDrop;
  const [drag, setDrag] = useState<DragPayload | null>(null);
  const [hover, setHover] = useState<DropHit | null>(null);
  const [point, setPoint] = useState({ x: 0, y: 0 });

  const start = (event: ReactPointerEvent, payload: DragPayload) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const originX = event.clientX;
    const originY = event.clientY;
    let moved = false;
    const move = (ev: PointerEvent) => {
      if (!moved && Math.hypot(ev.clientX - originX, ev.clientY - originY) < 5) return;
      moved = true;
      setDrag(payload);
      setPoint({ x: ev.clientX, y: ev.clientY });
      const hit = cellFromPoint(ev.clientX, ev.clientY);
      if (payload.type === "resize" && hit?.kind === "cell") {
        setHover({ kind: "resize", index: payload.index, col: hit.col, row: hit.row });
      } else {
        setHover(hit);
      }
    };
    const up = (ev: PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      setDrag(null);
      setHover(null);
      if (!moved) onDropRef.current(payload, { kind: "click" });
      else {
        const hit = cellFromPoint(ev.clientX, ev.clientY);
        if (payload.type === "resize" && hit?.kind === "cell") {
          onDropRef.current(payload, {
            kind: "resize",
            index: payload.index,
            col: hit.col,
            row: hit.row,
          });
        } else {
          onDropRef.current(payload, hit);
        }
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  return { drag, hover, point, start };
}

export function previewOriginY(header: boolean) {
  return glassTop(header);
}
