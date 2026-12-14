import { useEffect, useRef } from "react";

type EscapeEntry = {
  id: number;
  onClose: () => void;
};

let nextId = 1;
const stack: EscapeEntry[] = [];
let attached = false;

function handleDocumentKeyDown(event: KeyboardEvent) {
  if (event.key !== "Escape" || event.defaultPrevented) return;
  const top = stack[stack.length - 1];
  if (!top) return;
  event.preventDefault();
  event.stopPropagation();
  top.onClose();
}

function ensureAttached() {
  if (attached || typeof document === "undefined") return;
  document.addEventListener("keydown", handleDocumentKeyDown);
  attached = true;
}

function detachIfEmpty() {
  if (!attached || stack.length > 0 || typeof document === "undefined") return;
  document.removeEventListener("keydown", handleDocumentKeyDown);
  attached = false;
}

export function registerEscapeHandler(onClose: () => void): () => void {
  const id = nextId++;
  stack.push({ id, onClose });
  ensureAttached();
  return () => {
    const idx = stack.findIndex((entry) => entry.id === id);
    if (idx !== -1) stack.splice(idx, 1);
    detachIfEmpty();
  };
}

export function useEscapeClose(active: boolean, onClose: () => void) {
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    if (!active) return;
    return registerEscapeHandler(() => onCloseRef.current());
  }, [active]);
}
