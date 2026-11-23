import { useRef, useState, type PointerEvent as ReactPointerEvent } from "react";

import type { WidgetKind } from "../panel";
import type { Lane } from "./grid";

export type DragPayload =
  | { type: "widget"; index: number }
  | { type: "kind"; kind: WidgetKind }
  | { type: "page"; index: number };

export type DropHit = { kind: "click" } | { kind: "slot"; row: number; lane: Lane } | { kind: "page"; index: number };

function parseHit(raw: string): DropHit | null {
  if (raw.startsWith("p:")) {
    const index = Number(raw.slice(2));
    if (!Number.isInteger(index)) return null;
    return { kind: "page", index };
  }
  const match = /^s:(\d+):([lrf])$/.exec(raw);
  if (!match) return null;
  const lane = match[2] === "l" ? "left" : match[2] === "r" ? "right" : "full";
  return { kind: "slot", row: Number(match[1]), lane };
}

function slotInGlass(glass: HTMLElement, rect: DOMRect, x: number, y: number): DropHit {
  const columns = glass.dataset.columns === "1" ? 1 : 2;
  const zoom = rect.width / 800;
  const rows: { top: number; bottom: number }[] = [];
  for (const node of glass.querySelectorAll(".glass-card")) {
    const box = node.getBoundingClientRect();
    const row = rows.find((item) => Math.abs(item.top - box.top) < 8);
    if (row) row.bottom = Math.max(row.bottom, box.bottom);
    else rows.push({ top: box.top, bottom: box.bottom });
  }
  rows.sort((a, b) => a.top - b.top);
  const mid = rect.left + rect.width / 2;
  for (let index = 0; index < rows.length; index += 1) {
    const row = rows[index];
    if (y < row.top || y > row.bottom) continue;
    if (columns === 1 || y < row.top + 22 * zoom) return { kind: "slot", row: index, lane: "full" };
    return { kind: "slot", row: index, lane: x < mid ? "left" : "right" };
  }
  if (columns === 1) return { kind: "slot", row: rows.length, lane: "full" };
  return { kind: "slot", row: rows.length, lane: x < mid ? "left" : "right" };
}

function slotFromPoint(x: number, y: number): DropHit | null {
  const glass = document.querySelector(".glass");
  if (glass instanceof HTMLElement) {
    const rect = glass.getBoundingClientRect();
    const inside = x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
    if (inside) return slotInGlass(glass, rect, x, y);
  }
  for (const node of document.elementsFromPoint(x, y)) {
    if (!(node instanceof Element)) continue;
    const slot = node.closest("[data-slot]");
    if (slot instanceof HTMLElement && slot.dataset.slot?.startsWith("p:")) return parseHit(slot.dataset.slot);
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
    const originX = event.clientX;
    const originY = event.clientY;
    let moved = false;
    const move = (ev: PointerEvent) => {
      if (!moved && Math.hypot(ev.clientX - originX, ev.clientY - originY) < 5) return;
      moved = true;
      setDrag(payload);
      setPoint({ x: ev.clientX, y: ev.clientY });
      setHover(slotFromPoint(ev.clientX, ev.clientY));
    };
    const up = (ev: PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      setDrag(null);
      setHover(null);
      if (!moved) onDropRef.current(payload, { kind: "click" });
      else onDropRef.current(payload, slotFromPoint(ev.clientX, ev.clientY));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  return { drag, hover, point, start };
}
