import { useEffect, useRef, useState } from "react";

type Rect = { x: number; y: number; width: number; height: number };

type Props = {
  onSelect: (rect: Rect) => void;
  onCancel: () => void;
};

export function RegionSelect({ onSelect, onCancel }: Props) {
  const origin = useRef({ x: 0, y: 0 });
  const drawing = useRef(false);
  const [rect, setRect] = useState<Rect | null>(null);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);

  return (
    <div
      className="select-layer"
      onMouseDown={(event) => {
        drawing.current = true;
        origin.current = { x: event.clientX, y: event.clientY };
        setRect({ x: event.clientX, y: event.clientY, width: 0, height: 0 });
      }}
      onMouseMove={(event) => {
        if (!drawing.current) return;
        const x = Math.min(origin.current.x, event.clientX);
        const y = Math.min(origin.current.y, event.clientY);
        setRect({
          x,
          y,
          width: Math.abs(event.clientX - origin.current.x),
          height: Math.abs(event.clientY - origin.current.y),
        });
      }}
      onMouseUp={() => {
        drawing.current = false;
        if (rect && rect.width > 8 && rect.height > 8) onSelect(rect);
      }}
    >
      <p className="pointer-events-none absolute top-6 left-1/2 -translate-x-1/2 rounded-full bg-panel px-3 py-1 text-[12px] text-ink">
        Выделите область. Esc отменяет.
      </p>
      {rect && <div className="select-rect" style={{ left: rect.x, top: rect.y, width: rect.width, height: rect.height }} />}
    </div>
  );
}
