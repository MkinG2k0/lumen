import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { api, desktop } from "@shared/api";

type Rect = { x: number; y: number; width: number; height: number };

type Props = {
  onSelect: (rect: Rect) => void;
  onCancel: () => void;
};

function normalizeRect(origin: { x: number; y: number }, x: number, y: number): Rect {
  return {
    x: Math.min(origin.x, x),
    y: Math.min(origin.y, y),
    width: Math.abs(x - origin.x),
    height: Math.abs(y - origin.y),
  };
}

export function RegionSelect({ onSelect, onCancel }: Props) {
  const origin = useRef({ x: 0, y: 0 });
  const drawing = useRef(false);
  const latest = useRef<Rect | null>(null);
  const onSelectRef = useRef(onSelect);
  const onCancelRef = useRef(onCancel);
  const [rect, setRect] = useState<Rect | null>(null);

  onSelectRef.current = onSelect;
  onCancelRef.current = onCancel;

  useLayoutEffect(() => {
    if (!desktop()) return;
    void api.captureReveal();
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onCancelRef.current();
    };
    const onMove = (event: MouseEvent) => {
      if (!drawing.current) return;
      const next = normalizeRect(origin.current, event.clientX, event.clientY);
      latest.current = next;
      setRect(next);
    };
    const onUp = () => {
      if (!drawing.current) return;
      drawing.current = false;
      const current = latest.current;
      if (current && current.width > 8 && current.height > 8) {
        onSelectRef.current(current);
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, []);

  return (
    <div
      className="select-layer"
      onMouseDown={(event) => {
        if (event.button !== 0) return;
        drawing.current = true;
        origin.current = { x: event.clientX, y: event.clientY };
        const next = { x: event.clientX, y: event.clientY, width: 0, height: 0 };
        latest.current = next;
        setRect(next);
      }}
    >
      <p className="pointer-events-none absolute top-6 left-1/2 -translate-x-1/2 rounded-full bg-panel px-3 py-1 text-[12px] text-ink">
        Выделите область. Esc отменяет.
      </p>
      {rect && (
        <div
          className="select-rect"
          style={{ left: rect.x, top: rect.y, width: rect.width, height: rect.height }}
        />
      )}
    </div>
  );
}
