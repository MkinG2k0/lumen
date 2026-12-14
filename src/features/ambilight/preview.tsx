import { useMemo } from "react";

import type { AmbilightFrameEvent, AmbilightZone } from "@shared/model/types";

type Props = {
  zones: AmbilightZone[];
  frame: AmbilightFrameEvent | null;
  enabled: boolean;
  highlightStart?: boolean;
};

function decodeRgbB64(b64: string, expected: number): Uint8Array | null {
  try {
    const bin = atob(b64);
    const len = Math.min(bin.length, expected * 3);
    const out = new Uint8Array(len);
    for (let i = 0; i < len; i++) {
      out[i] = bin.charCodeAt(i);
    }
    return out;
  } catch {
    return null;
  }
}

export function AmbilightPreview({ zones, frame, enabled, highlightStart = false }: Props) {
  const colors = useMemo(() => {
    if (!enabled || !frame || !frame.rgbB64) return null;
    return decodeRgbB64(frame.rgbB64, zones.length);
  }, [enabled, frame, zones.length]);

  const firstActiveIdx = useMemo(() => zones.findIndex((z) => z.enabled), [zones]);

  return (
    <div className="aw-widget flex flex-col gap-2 rounded-[18px] border border-line bg-surface p-3">
      <div className="flex items-center justify-between text-[11px] text-muted">
        <span>Живое превью ленты</span>
        <span>
          {zones.length} LED
          {enabled && frame && frame.fps > 0 ? ` · ${Math.round(frame.fps)} fps` : ""}
        </span>
      </div>

      <div className="relative mx-auto aspect-[21/9] w-full max-w-[540px] rounded-xl bg-black/45 p-4">
        {/* Экран монитора */}
        <div className="relative h-full w-full rounded-lg border border-white/15 bg-gradient-to-br from-white/[0.06] via-white/[0.02] to-black/50 shadow-inner">
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center text-[11px] text-white/25">
            {enabled ? "Экран" : "Подсветка выключена"}
          </div>
        </div>

        {/* Точки диодов по координатам зон */}
        <div className="pointer-events-none absolute inset-2">
          {zones.map((z, idx) => {
            if (!z.enabled) return null;
            const cx = ((z.left + z.right) / 2) * 100;
            const cy = ((z.top + z.bottom) / 2) * 100;
            let r = 36;
            let g = 42;
            let b = 52;
            let lit = false;
            if (colors && idx * 3 + 2 < colors.length) {
              r = colors[idx * 3];
              g = colors[idx * 3 + 1];
              b = colors[idx * 3 + 2];
              lit = r + g + b > 18;
            } else if (enabled) {
              // В превью без live-кадра показываем мягкий градиент по периметру
              const hue = (idx / Math.max(1, zones.length)) * 360;
              return (
                <span
                  key={idx}
                  className="absolute -translate-x-1/2 -translate-y-1/2 rounded-full transition-transform"
                  style={{
                    left: `${cx}%`,
                    top: `${cy}%`,
                    width: highlightStart && idx === firstActiveIdx ? 8 : 5,
                    height: highlightStart && idx === firstActiveIdx ? 8 : 5,
                    backgroundColor: `hsl(${hue}, 80%, 55%)`,
                    boxShadow:
                      highlightStart && idx === firstActiveIdx
                        ? "0 0 0 2px #fff, 0 0 10px #fff"
                        : `0 0 6px hsla(${hue}, 80%, 55%, 0.7)`,
                  }}
                />
              );
            }

            const isFirst = highlightStart && idx === firstActiveIdx;
            const colorStr = `rgb(${r}, ${g}, ${b})`;
            return (
              <span
                key={idx}
                className="absolute -translate-x-1/2 -translate-y-1/2 rounded-full"
                style={{
                  left: `${cx}%`,
                  top: `${cy}%`,
                  width: isFirst ? 8 : 5,
                  height: isFirst ? 8 : 5,
                  backgroundColor: enabled ? colorStr : "rgba(255,255,255,0.12)",
                  boxShadow: isFirst
                    ? "0 0 0 2px #fff, 0 0 10px #fff"
                    : lit
                      ? `0 0 8px 1px rgba(${r}, ${g}, ${b}, 0.85)`
                      : "none",
                }}
              />
            );
          })}
        </div>
      </div>
    </div>
  );
}
