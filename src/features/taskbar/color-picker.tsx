import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";

import { normalizeHex6 } from "./themes";

export type RgbColor = { r: number; g: number; b: number };
export type HsvColor = { h: number; s: number; v: number };

const CHECKERBOARD_STYLE: CSSProperties = {
  backgroundColor: "#1b1b1e",
  backgroundImage:
    "linear-gradient(45deg, rgba(255,255,255,0.14) 25%, transparent 25%), linear-gradient(-45deg, rgba(255,255,255,0.14) 25%, transparent 25%), linear-gradient(45deg, transparent 75%, rgba(255,255,255,0.14) 75%), linear-gradient(-45deg, transparent 75%, rgba(255,255,255,0.14) 75%)",
  backgroundSize: "8px 8px",
  backgroundPosition: "0 0, 0 4px, 4px -4px, -4px 0",
};

function clampByte(n: number): number {
  if (!Number.isFinite(n)) return 0;
  return Math.min(255, Math.max(0, Math.round(n)));
}

function clampPct(n: number): number {
  if (!Number.isFinite(n)) return 0;
  return Math.min(100, Math.max(0, n));
}

export function hexToRgb(hex: string): RgbColor {
  const clean = normalizeHex6(hex) ?? "#202020";
  const raw = clean.slice(1);
  return {
    r: Number.parseInt(raw.slice(0, 2), 16),
    g: Number.parseInt(raw.slice(2, 4), 16),
    b: Number.parseInt(raw.slice(4, 6), 16),
  };
}

export function rgbToHex(r: number, g: number, b: number): string {
  const part = (v: number) => clampByte(v).toString(16).padStart(2, "0");
  return `#${part(r)}${part(g)}${part(b)}`;
}

export function rgbToHsv(r: number, g: number, b: number): HsvColor {
  const rn = clampByte(r) / 255;
  const gn = clampByte(g) / 255;
  const bn = clampByte(b) / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  let h = 0;
  if (d > 0) {
    if (max === rn) {
      h = 60 * (((gn - bn) / d) % 6);
    } else if (max === gn) {
      h = 60 * ((bn - rn) / d + 2);
    } else {
      h = 60 * ((rn - gn) / d + 4);
    }
    if (h < 0) h += 360;
  }
  const s = max === 0 ? 0 : (d / max) * 100;
  const v = max * 100;
  return { h, s, v };
}

export function hsvToRgb(h: number, s: number, v: number): RgbColor {
  const hn = ((Number.isFinite(h) ? h : 0) % 360 + 360) % 360;
  const sn = clampPct(s) / 100;
  const vn = clampPct(v) / 100;
  const c = vn * sn;
  const x = c * (1 - Math.abs(((hn / 60) % 2) - 1));
  const m = vn - c;

  let rp = 0;
  let gp = 0;
  let bp = 0;
  if (hn < 60) {
    rp = c;
    gp = x;
  } else if (hn < 120) {
    rp = x;
    gp = c;
  } else if (hn < 180) {
    gp = c;
    bp = x;
  } else if (hn < 240) {
    gp = x;
    bp = c;
  } else if (hn < 300) {
    rp = x;
    bp = c;
  } else {
    rp = c;
    bp = x;
  }
  return {
    r: clampByte((rp + m) * 255),
    g: clampByte((gp + m) * 255),
    b: clampByte((bp + m) * 255),
  };
}

export function hexToHsv(hex: string): HsvColor {
  const { r, g, b } = hexToRgb(hex);
  return rgbToHsv(r, g, b);
}

export function hsvToHex(h: number, s: number, v: number): string {
  const { r, g, b } = hsvToRgb(h, s, v);
  return rgbToHex(r, g, b);
}

type EyeDropperInstance = {
  open: () => Promise<{ sRGBHex: string }>;
};

function getEyeDropperCtor(): (new () => EyeDropperInstance) | null {
  if (typeof window === "undefined" || !("EyeDropper" in window)) return null;
  const win = window as Window & { EyeDropper?: new () => EyeDropperInstance };
  return typeof win.EyeDropper === "function" ? win.EyeDropper : null;
}

export function ColorPickerButton({
  label,
  value,
  onChange,
  opacity,
  onOpacityChange,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  opacity?: number;
  onOpacityChange?: (opacity: number) => void;
}) {
  const hasOpacity = opacity !== undefined && onOpacityChange !== undefined;
  const cleanHex = normalizeHex6(value) ?? "#202020";
  const rgb = hexToRgb(cleanHex);
  const clampedOpacity =
    opacity !== undefined ? Math.min(100, Math.max(0, Math.round(opacity))) : 100;

  const [open, setOpen] = useState(false);
  const [hsv, setHsv] = useState<HsvColor>(() => hexToHsv(cleanHex));
  const [hexDraft, setHexDraft] = useState(cleanHex);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: 8, top: 8 });

  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const padRef = useRef<HTMLDivElement>(null);
  const hueRef = useRef<HTMLDivElement>(null);
  const alphaRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setHexDraft(cleanHex);
    setHsv((prev) => {
      const currentHex = hsvToHex(prev.h, prev.s, prev.v);
      return currentHex === cleanHex ? prev : hexToHsv(cleanHex);
    });
  }, [cleanHex]);

  const updatePosition = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;
    const rect = trigger.getBoundingClientRect();
    const popW = popoverRef.current?.offsetWidth ?? 252;
    const popH = popoverRef.current?.offsetHeight ?? (hasOpacity ? 290 : 264);
    const margin = 8;
    const left = Math.min(
      Math.max(margin, rect.left),
      Math.max(margin, window.innerWidth - popW - margin),
    );
    const spaceBelow = window.innerHeight - rect.bottom - margin;
    const spaceAbove = rect.top - margin;
    const placeAbove = spaceBelow < popH && spaceAbove > spaceBelow;
    const top = placeAbove
      ? Math.max(margin, rect.top - popH - 6)
      : Math.min(rect.bottom + 6, Math.max(margin, window.innerHeight - popH - margin));
    setPos({ left: Math.round(left), top: Math.round(top) });
  }, [hasOpacity]);

  useLayoutEffect(() => {
    if (!open) return;
    updatePosition();
    const onScrollOrResize = () => updatePosition();
    window.addEventListener("resize", onScrollOrResize);
    window.addEventListener("scroll", onScrollOrResize, true);
    return () => {
      window.removeEventListener("resize", onScrollOrResize);
      window.removeEventListener("scroll", onScrollOrResize, true);
    };
  }, [open, updatePosition]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (triggerRef.current?.contains(target) || popoverRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const commitHsv = (next: HsvColor) => {
    setHsv(next);
    const nextHex = hsvToHex(next.h, next.s, next.v);
    setHexDraft(nextHex);
    if (nextHex !== cleanHex) onChange(nextHex);
  };

  const commitRgb = (patch: Partial<RgbColor>) => {
    const nextRgb = {
      r: patch.r !== undefined ? clampByte(patch.r) : rgb.r,
      g: patch.g !== undefined ? clampByte(patch.g) : rgb.g,
      b: patch.b !== undefined ? clampByte(patch.b) : rgb.b,
    };
    const nextHex = rgbToHex(nextRgb.r, nextRgb.g, nextRgb.b);
    const derived = rgbToHsv(nextRgb.r, nextRgb.g, nextRgb.b);
    setHsv((prev) => ({
      h: derived.s === 0 ? prev.h : derived.h,
      s: derived.s,
      v: derived.v,
    }));
    setHexDraft(nextHex);
    if (nextHex !== cleanHex) onChange(nextHex);
  };

  const commitHexDraft = () => {
    const raw = hexDraft.trim();
    const prefixed = raw.startsWith("#") ? raw : `#${raw}`;
    const normalized = normalizeHex6(prefixed);
    if (!normalized) {
      setHexDraft(cleanHex);
      return;
    }
    setHexDraft(normalized);
    setHsv(hexToHsv(normalized));
    if (normalized !== cleanHex) onChange(normalized);
  };

  const handlePadPointer = (clientX: number, clientY: number) => {
    const pad = padRef.current;
    if (!pad) return;
    const rect = pad.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const s = Math.min(100, Math.max(0, ((clientX - rect.left) / rect.width) * 100));
    const v = Math.min(100, Math.max(0, (1 - (clientY - rect.top) / rect.height) * 100));
    commitHsv({ h: hsv.h, s, v });
  };

  const handleHuePointer = (clientX: number) => {
    const track = hueRef.current;
    if (!track) return;
    const rect = track.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    commitHsv({ h: ratio * 360, s: hsv.s, v: hsv.v });
  };

  const handleAlphaPointer = (clientX: number) => {
    const track = alphaRef.current;
    if (!track || !onOpacityChange) return;
    const rect = track.getBoundingClientRect();
    if (rect.width <= 0) return;
    const next = Math.min(100, Math.max(0, Math.round(((clientX - rect.left) / rect.width) * 100)));
    onOpacityChange(next);
  };

  const eyeDropperCtor = getEyeDropperCtor();
  const swatchOverlayStyle: CSSProperties = {
    backgroundColor: `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, ${clampedOpacity / 100})`,
  };

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        className="flex items-center gap-2 rounded-xl border border-line bg-surface px-2 py-1.5 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:bg-[var(--color-hover)]"
        aria-expanded={open}
        aria-label={label}
        onClick={() => setOpen((prev) => !prev)}
      >
        <span
          className="relative size-8 shrink-0 overflow-hidden rounded-md border border-line"
          style={hasOpacity ? CHECKERBOARD_STYLE : undefined}
        >
          <span className="absolute inset-0 block" style={swatchOverlayStyle} />
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[11px] text-muted">{label}</span>
          <span className="block truncate font-mono text-[10px] text-faint">
            {hasOpacity ? `${cleanHex} · ${clampedOpacity}%` : cleanHex}
          </span>
        </span>
      </button>

      {open && typeof document !== "undefined"
        ? createPortal(
            <div
              ref={popoverRef}
              role="dialog"
              aria-label={`Выбор цвета: ${label}`}
              className="fixed z-[1000] w-[252px] rounded-xl border border-line bg-[#18181b] p-3 text-ink shadow-[0_14px_36px_rgba(0,0,0,0.65)]"
              style={{ left: `${pos.left}px`, top: `${pos.top}px` }}
            >
              <div
                ref={padRef}
                className="relative h-[132px] w-full cursor-crosshair select-none touch-none overflow-hidden rounded-lg border border-line"
                style={{ backgroundColor: `hsl(${hsv.h}, 100%, 50%)` }}
                onPointerDown={(event) => {
                  event.currentTarget.setPointerCapture(event.pointerId);
                  handlePadPointer(event.clientX, event.clientY);
                }}
                onPointerMove={(event) => {
                  if (event.buttons !== 1) return;
                  handlePadPointer(event.clientX, event.clientY);
                }}
              >
                <div
                  className="pointer-events-none absolute inset-0"
                  style={{ background: "linear-gradient(to right, #fff, transparent)" }}
                />
                <div
                  className="pointer-events-none absolute inset-0"
                  style={{ background: "linear-gradient(to top, #000, transparent)" }}
                />
                <span
                  className="pointer-events-none absolute size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-[0_0_0_1px_rgba(0,0,0,0.6)]"
                  style={{
                    left: `${hsv.s}%`,
                    top: `${100 - hsv.v}%`,
                  }}
                />
              </div>

              <div className="mt-2.5 flex items-center gap-2">
                {eyeDropperCtor ? (
                  <button
                    type="button"
                    title="Пипетка"
                    aria-label="Пипетка"
                    className="inline-flex size-7 shrink-0 items-center justify-center rounded-lg border border-line bg-surface text-muted transition-colors hover:text-ink"
                    onClick={() => {
                      const picker = new eyeDropperCtor();
                      void picker
                        .open()
                        .then((result) => {
                          const picked = normalizeHex6(result.sRGBHex);
                          if (!picked) return;
                          setHexDraft(picked);
                          setHsv(hexToHsv(picked));
                          if (picked !== cleanHex) onChange(picked);
                        })
                        .catch(() => undefined);
                    }}
                  >
                    <svg viewBox="0 0 16 16" className="size-3.5 fill-none stroke-current" strokeWidth="1.4">
                      <path d="M10.5 2.5l3 3-1.4 1.4-3-3 1.4-1.4z" />
                      <path d="M8.8 4.2l3 3-5.9 5.9H3v-2.9l5.8-6z" />
                    </svg>
                  </button>
                ) : null}

                <span
                  className="relative size-7 shrink-0 overflow-hidden rounded-full border border-line"
                  style={hasOpacity ? CHECKERBOARD_STYLE : undefined}
                >
                  <span className="absolute inset-0 block" style={swatchOverlayStyle} />
                </span>

                <div className="flex min-w-0 flex-1 flex-col gap-2">
                  <div
                    ref={hueRef}
                    className="relative h-3 w-full cursor-pointer select-none touch-none rounded-full border border-line"
                    style={{
                      background:
                        "linear-gradient(to right, #ff0000 0%, #ffff00 17%, #00ff00 33%, #00ffff 50%, #0000ff 67%, #ff00ff 83%, #ff0000 100%)",
                    }}
                    onPointerDown={(event) => {
                      event.currentTarget.setPointerCapture(event.pointerId);
                      handleHuePointer(event.clientX);
                    }}
                    onPointerMove={(event) => {
                      if (event.buttons !== 1) return;
                      handleHuePointer(event.clientX);
                    }}
                  >
                    <span
                      className="pointer-events-none absolute top-1/2 size-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white bg-transparent shadow-[0_0_0_1px_rgba(0,0,0,0.65)]"
                      style={{ left: `${(hsv.h / 360) * 100}%` }}
                    />
                  </div>

                  {hasOpacity ? (
                    <div
                      ref={alphaRef}
                      className="relative h-3 w-full cursor-pointer select-none touch-none overflow-hidden rounded-full border border-line"
                      style={CHECKERBOARD_STYLE}
                      onPointerDown={(event) => {
                        event.currentTarget.setPointerCapture(event.pointerId);
                        handleAlphaPointer(event.clientX);
                      }}
                      onPointerMove={(event) => {
                        if (event.buttons !== 1) return;
                        handleAlphaPointer(event.clientX);
                      }}
                    >
                      <div
                        className="pointer-events-none absolute inset-0"
                        style={{
                          background: `linear-gradient(to right, rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 0), rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 1))`,
                        }}
                      />
                      <span
                        className="pointer-events-none absolute top-1/2 size-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white bg-transparent shadow-[0_0_0_1px_rgba(0,0,0,0.65)]"
                        style={{ left: `${clampedOpacity}%` }}
                      />
                    </div>
                  ) : null}
                </div>
              </div>

              <div className={`mt-2.5 grid gap-1.5 ${hasOpacity ? "grid-cols-4" : "grid-cols-3"}`}>
                {(
                  [
                    ["R", rgb.r, (v: number) => commitRgb({ r: v })],
                    ["G", rgb.g, (v: number) => commitRgb({ g: v })],
                    ["B", rgb.b, (v: number) => commitRgb({ b: v })],
                  ] as const
                ).map(([axis, num, apply]) => (
                  <label key={axis} className="flex flex-col items-center gap-0.5">
                    <input
                      type="number"
                      min={0}
                      max={255}
                      value={num}
                      aria-label={`${label}: ${axis}`}
                      className="w-full rounded-md border border-line bg-surface px-1 py-1 text-center font-mono text-[11px] text-ink outline-none focus:border-[color-mix(in_srgb,var(--color-ink)_24%,var(--color-line))]"
                      onChange={(event) => {
                        const parsed = Number(event.target.value);
                        if (Number.isFinite(parsed)) apply(parsed);
                      }}
                    />
                    <span className="text-[10px] text-faint">{axis}</span>
                  </label>
                ))}
                {hasOpacity ? (
                  <label className="flex flex-col items-center gap-0.5">
                    <input
                      type="number"
                      min={0}
                      max={100}
                      value={clampedOpacity}
                      aria-label={`${label}: Прозрачность %`}
                      className="w-full rounded-md border border-line bg-surface px-1 py-1 text-center font-mono text-[11px] text-ink outline-none focus:border-[color-mix(in_srgb,var(--color-ink)_24%,var(--color-line))]"
                      onChange={(event) => {
                        const parsed = Number(event.target.value);
                        if (Number.isFinite(parsed)) {
                          onOpacityChange(Math.min(100, Math.max(0, Math.round(parsed))));
                        }
                      }}
                    />
                    <span className="text-[10px] text-faint">A%</span>
                  </label>
                ) : null}
              </div>

              <label className="mt-2 flex items-center gap-2">
                <span className="text-[10px] text-faint">HEX</span>
                <input
                  type="text"
                  spellCheck={false}
                  value={hexDraft}
                  aria-label={`${label}: HEX`}
                  className="min-w-0 flex-1 rounded-md border border-line bg-surface px-2 py-1 font-mono text-[11px] text-ink outline-none focus:border-[color-mix(in_srgb,var(--color-ink)_24%,var(--color-line))]"
                  onChange={(event) => {
                    const next = event.target.value;
                    setHexDraft(next);
                    const normalized = normalizeHex6(
                      next.trim().startsWith("#") ? next.trim() : `#${next.trim()}`,
                    );
                    if (normalized) {
                      setHsv(hexToHsv(normalized));
                      if (normalized !== cleanHex) onChange(normalized);
                    }
                  }}
                  onBlur={commitHexDraft}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      commitHexDraft();
                      event.currentTarget.blur();
                    }
                  }}
                />
              </label>
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
