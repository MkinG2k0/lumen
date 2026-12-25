import { useCallback, useEffect, useLayoutEffect, useRef, useState, type PointerEvent, type WheelEvent } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import type { AudioVolumeOsdSide, AudioVolumeOsdStyle } from "@shared/model/types";

type VolumeOsdPayload = {
  id: number;
  volume: number;
  muted: boolean;
  fresh: boolean;
  kind?: "volume" | "mic";
  label?: string;
  style?: AudioVolumeOsdStyle;
  side?: AudioVolumeOsdSide;
};

const PREVIEW_STATE: VolumeOsdPayload = {
  id: 0,
  volume: 42,
  muted: false,
  fresh: false,
  kind: "volume",
  label: "",
  style: "bar",
  side: "left",
};

const NOTCH_ENTER_MS = 280;
const NOTCH_EXIT_MS = 180;

function buildNotchPath(progress: number, horizontal: boolean): string {
  const t = Math.max(0, Math.min(1, progress));
  if (t <= 0.001) {
    return horizontal ? "M 40 0 L 180 0 Z" : "M 0 40 L 0 180 Z";
  }
  const h = 42 * t;
  const r = Math.min(15, h * 0.65);
  const yArc = h - r;
  const flareW = 10 + 30 * Math.pow(t, 0.85);
  const x0 = 40 - flareW;
  const x1 = 180 + flareW;
  const cp1 = flareW * (0.45 + 0.15 * t);
  const cp2 = yArc * (0.42 - 0.2 * t);
  const a0 = 40 + r;
  const a1 = 180 - r;
  const f = (n: number) => n.toFixed(2);

  if (horizontal) {
    return `M ${f(x0)} 0 C ${f(x0 + cp1)} 0 40 ${f(cp2)} 40 ${f(yArc)} A ${f(r)} ${f(r)} 0 0 0 ${f(a0)} ${f(h)} L ${f(a1)} ${f(h)} A ${f(r)} ${f(r)} 0 0 0 180 ${f(yArc)} C 180 ${f(cp2)} ${f(x1 - cp1)} 0 ${f(x1)} 0 Z`;
  }
  return `M 0 ${f(x0)} C 0 ${f(x0 + cp1)} ${f(cp2)} 40 ${f(yArc)} 40 A ${f(r)} ${f(r)} 0 0 1 ${f(h)} ${f(a0)} L ${f(h)} ${f(a1)} A ${f(r)} ${f(r)} 0 0 1 ${f(yArc)} 180 C ${f(cp2)} 180 0 ${f(x1 - cp1)} 0 ${f(x1)} Z`;
}

function notchTrackTransform(progress: number, side: AudioVolumeOsdSide): string {
  const shift = (1 - Math.max(0, Math.min(1, progress))) * 42;
  if (side === "bottom") return `translate3d(0, ${shift.toFixed(2)}px, 0)`;
  if (side === "top") return `translate3d(0, ${(-shift).toFixed(2)}px, 0)`;
  if (side === "right") return `translate3d(${shift.toFixed(2)}px, 0, 0)`;
  return `translate3d(${(-shift).toFixed(2)}px, 0, 0)`;
}

function prefersReducedMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
}

function parseSide(value: unknown): AudioVolumeOsdSide {
  return value === "right" || value === "top" || value === "bottom" ? value : "left";
}

export function VolumeOsdWindow() {
  const [state, setState] = useState<VolumeOsdPayload>(PREVIEW_STATE);
  const [animKey, setAnimKey] = useState(0);
  const [dragging, setDragging] = useState(false);
  const draggingRef = useRef(false);
  const trackRef = useRef<HTMLDivElement | null>(null);
  const notchPathRef = useRef<SVGPathElement | null>(null);
  const notchProgressRef = useRef(1);
  const notchRafRef = useRef<number | null>(null);
  const notchSideRef = useRef<AudioVolumeOsdSide>(parseSide(PREVIEW_STATE.side));
  const lastSentRef = useRef<number>(-1);
  const readySentRef = useRef(false);
  const kindRef = useRef<"volume" | "mic">("volume");
  kindRef.current = state.kind === "mic" ? "mic" : "volume";

  const paintNotch = useCallback((progress: number, side: AudioVolumeOsdSide) => {
    const t = Math.max(0, Math.min(1, progress));
    notchProgressRef.current = t;
    const horizontal = side === "top" || side === "bottom";
    if (notchPathRef.current) {
      notchPathRef.current.setAttribute("d", buildNotchPath(t, horizontal));
    }
    if (trackRef.current) {
      trackRef.current.style.transform = notchTrackTransform(t, side);
      trackRef.current.style.opacity = t >= 0.25 ? "1" : (t * 4).toFixed(3);
    }
  }, []);

  const animateNotch = useCallback(
    (target: 0 | 1, side: AudioVolumeOsdSide, fromOverride?: number) => {
      notchSideRef.current = side;
      if (notchRafRef.current != null) {
        cancelAnimationFrame(notchRafRef.current);
        notchRafRef.current = null;
      }
      if (prefersReducedMotion()) {
        paintNotch(target, side);
        return;
      }
      const from = fromOverride ?? notchProgressRef.current;
      paintNotch(from, side);
      if (Math.abs(target - from) < 0.001) {
        paintNotch(target, side);
        return;
      }
      const duration = target === 1 ? NOTCH_ENTER_MS : NOTCH_EXIT_MS;
      let startTime: number | null = null;
      const step = (now: number) => {
        if (startTime === null) startTime = now;
        const raw = Math.min(1, (now - startTime) / duration);
        const eased = target === 1 ? 1 - Math.pow(1 - raw, 3.4) : raw * raw;
        const value = from + (target - from) * eased;
        paintNotch(value, notchSideRef.current);
        if (raw < 1) {
          notchRafRef.current = requestAnimationFrame(step);
        } else {
          notchRafRef.current = null;
          paintNotch(target, notchSideRef.current);
        }
      };
      notchRafRef.current = requestAnimationFrame(step);
    },
    [paintNotch],
  );

  useEffect(() => {
    if (!desktop()) {
      return;
    }

    let alive = true;
    const applyOsd = (p: Partial<VolumeOsdPayload> | null | undefined) => {
      if (!alive || !p) return;
      const next: VolumeOsdPayload = {
        id: typeof p.id === "number" ? p.id : Date.now(),
        volume: typeof p.volume === "number" ? Math.max(0, Math.min(100, Math.round(p.volume))) : 0,
        muted: p.muted === true,
        fresh: p.fresh === true,
        kind: p.kind === "mic" ? "mic" : "volume",
        label: typeof p.label === "string" ? p.label : "",
        style: p.style === "notch" ? "notch" : "bar",
        side: parseSide(p.side),
      };
      if (!draggingRef.current) {
        setState(next);
      }
      if (!readySentRef.current) {
        readySentRef.current = true;
        window.requestAnimationFrame(() => {
          if (alive) {
            void api.popupReady("volume-osd").catch(() => undefined);
          }
        });
      }
      if (next.style === "notch") {
        const nextSide = parseSide(next.side);
        if (next.fresh) {
          animateNotch(1, nextSide, 0);
        } else if (notchProgressRef.current < 0.999) {
          animateNotch(1, nextSide);
        }
      } else if (next.fresh) {
        setAnimKey((k) => k + 1);
      }
    };

    const unlistenOsd = listen<Partial<VolumeOsdPayload>>("volume-osd-show", (event) => {
      applyOsd(event.payload);
    });
    void api
      .volumeOsdSnapshot()
      .then((snap) => applyOsd(snap))
      .catch(() => undefined);

    const unlistenHide = listen("volume-osd-hide", () => {
      animateNotch(0, notchSideRef.current);
    });

    return () => {
      alive = false;
      if (notchRafRef.current != null) {
        cancelAnimationFrame(notchRafRef.current);
        notchRafRef.current = null;
      }
      void unlistenOsd.then((stop) => stop());
      void unlistenHide.then((stop) => stop());
    };
  }, [animateNotch]);

  const applyLevel = useCallback((raw: number) => {
    const clamped = Math.max(0, Math.min(100, Math.round(raw)));
    setState((prev) => ({ ...prev, volume: clamped, muted: false }));
    if (clamped !== lastSentRef.current) {
      lastSentRef.current = clamped;
      void api.volumeOsdSetLevel(clamped, kindRef.current).catch(() => undefined);
    }
  }, []);

  const levelFromPointer = useCallback(
    (clientX: number, clientY: number, vertical: boolean): number | null => {
      const el = trackRef.current;
      if (!el) return null;
      const rect = el.getBoundingClientRect();
      if (vertical) {
        if (rect.height <= 0) return null;
        const ratio = (rect.bottom - clientY) / rect.height;
        return Math.max(0, Math.min(100, Math.round(ratio * 100)));
      }
      if (rect.width <= 0) return null;
      const ratio = (clientX - rect.left) / rect.width;
      return Math.max(0, Math.min(100, Math.round(ratio * 100)));
    },
    [],
  );

  const isNotch = state.style === "notch";
  const side: AudioVolumeOsdSide = parseSide(state.side);
  const isVertical = isNotch && (side === "left" || side === "right");

  useLayoutEffect(() => {
    if (isNotch) {
      notchSideRef.current = side;
      paintNotch(notchProgressRef.current, side);
    }
  }, [isNotch, paintNotch, side]);

  const handleTrackPointerDown = useCallback(
    (event: PointerEvent<HTMLDivElement>) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      draggingRef.current = true;
      setDragging(true);
      lastSentRef.current = -1;
      void api.volumeOsdHover(true).catch(() => undefined);
      const next = levelFromPointer(event.clientX, event.clientY, isVertical);
      if (next != null) applyLevel(next);
    },
    [applyLevel, isVertical, levelFromPointer],
  );

  const handleTrackPointerMove = useCallback(
    (event: PointerEvent<HTMLDivElement>) => {
      if (!draggingRef.current) return;
      const next = levelFromPointer(event.clientX, event.clientY, isVertical);
      if (next != null) applyLevel(next);
    },
    [applyLevel, isVertical, levelFromPointer],
  );

  const handleTrackPointerUp = useCallback((event: PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    setDragging(false);
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  }, []);

  const handleToggleMute = useCallback(() => {
    setState((prev) => ({ ...prev, muted: !prev.muted }));
    void api.volumeOsdToggleMute(kindRef.current).catch(() => undefined);
  }, []);

  const handleWheel = useCallback(
    (event: WheelEvent<HTMLDivElement>) => {
      event.preventDefault();
      const step = event.deltaY < 0 ? 2 : -2;
      lastSentRef.current = -1;
      applyLevel(state.volume + step);
    },
    [applyLevel, state.volume],
  );

  const isMic = state.kind === "mic";
  const silent = state.muted || state.volume === 0;
  const fill = state.muted ? 0 : state.volume;
  const ariaLabel = isMic
    ? state.muted
      ? "Микрофон выключен"
      : `Микрофон ${state.volume}%`
    : state.muted
      ? "Звук выключен"
      : `Громкость ${state.volume}%`;
  const muteTitle = isMic
    ? state.muted
      ? "Включить микрофон"
      : "Выключить микрофон"
    : state.muted
      ? "Включить звук"
      : "Выключить звук";

  if (isNotch) {
    const horizontal = side === "top" || side === "bottom";
    const iconOnLight = fill >= 20;
    const iconColor =
      isMic && state.muted
        ? "text-[#ff453a]"
        : iconOnLight
          ? "text-[#545458]"
          : "text-[#a1a1a6]";

    return (
      <div
        role="status"
        aria-live="polite"
        aria-label={ariaLabel}
        onMouseEnter={() => {
          void api.volumeOsdHover(true).catch(() => undefined);
          if (notchProgressRef.current < 0.999) {
            animateNotch(1, side);
          }
        }}
        onMouseLeave={() => {
          if (!draggingRef.current) {
            void api.volumeOsdHover(false).catch(() => undefined);
          }
        }}
        onWheel={handleWheel}
        className="relative h-full w-full select-none overflow-hidden"
      >
        <svg
          viewBox={horizontal ? "0 0 220 44" : "0 0 44 220"}
          preserveAspectRatio="none"
          aria-hidden="true"
          className={`pointer-events-none absolute inset-0 h-full w-full ${
            side === "right" ? "scale-x-[-1]" : side === "bottom" ? "scale-y-[-1]" : ""
          }`}
        >
          <path ref={notchPathRef} d={buildNotchPath(notchProgressRef.current, horizontal)} fill="#000000" />
        </svg>

        <div
          ref={trackRef}
          role="slider"
          tabIndex={-1}
          aria-label={isMic ? "Микрофон" : "Громкость"}
          aria-orientation={horizontal ? "horizontal" : "vertical"}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={fill}
          onPointerDown={handleTrackPointerDown}
          onPointerMove={handleTrackPointerMove}
          onPointerUp={handleTrackPointerUp}
          onPointerCancel={handleTrackPointerUp}
          style={{
            transform: notchTrackTransform(notchProgressRef.current, side),
            opacity: notchProgressRef.current >= 0.25 ? 1 : notchProgressRef.current * 4,
          }}
          className={`absolute cursor-pointer overflow-hidden rounded-[10px] bg-[#323234] touch-none will-change-transform ${
            horizontal
              ? `left-[45px] h-[32px] w-[130px] ${side === "bottom" ? "bottom-[5px]" : "top-[5px]"}`
              : `top-[45px] h-[130px] w-[32px] ${side === "right" ? "right-[5px]" : "left-[5px]"}`
          }`}
        >
          <div
            className={`pointer-events-none absolute bg-[#f2f2f2] ${
              horizontal
                ? `inset-y-0 left-0 ${dragging ? "" : "transition-[width] duration-75 ease-out"}`
                : `inset-x-0 bottom-0 ${dragging ? "" : "transition-[height] duration-75 ease-out"}`
            }`}
            style={horizontal ? { width: `${fill}%` } : { height: `${fill}%` }}
          />
          <button
            type="button"
            onPointerDown={(event) => event.stopPropagation()}
            onClick={handleToggleMute}
            title={muteTitle}
            aria-label={muteTitle}
            aria-pressed={state.muted}
            className={`absolute flex size-6 cursor-pointer items-center justify-center rounded-md border-0 bg-transparent p-0 transition-colors duration-100 ${
              horizontal ? "inset-y-0 left-1 my-auto" : "inset-x-0 bottom-1 mx-auto"
            } ${iconColor}`}
          >
            {isMic ? (
              <MicOsdGlyph muted={state.muted} className="size-[15px]" />
            ) : (
              <NotchVolumeGlyph volume={state.volume} muted={state.muted} />
            )}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="h-full w-full p-1.5">
      <div
        key={animKey}
        role="status"
        aria-live="polite"
        aria-label={ariaLabel}
        onMouseEnter={() => void api.volumeOsdHover(true).catch(() => undefined)}
        onMouseLeave={() => {
          if (!draggingRef.current) {
            void api.volumeOsdHover(false).catch(() => undefined);
          }
        }}
        onWheel={handleWheel}
        className={`relative flex h-full w-full select-none items-center gap-2.5 overflow-hidden rounded-[14px] border-2 bg-panel bg-[linear-gradient(180deg,var(--color-sheen),transparent_56%)] px-2.5 text-ink ${
          isMic && state.muted
            ? "border-[color-mix(in_srgb,var(--color-warn)_48%,var(--color-line))]"
            : "border-[color-mix(in_srgb,var(--color-signal)_36%,var(--color-line))]"
        } ${animKey > 0 ? "notice-enter-bottom" : ""}`}
      >
        <button
          type="button"
          onClick={handleToggleMute}
          title={muteTitle}
          aria-label={muteTitle}
          aria-pressed={state.muted}
          className={`flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent p-0 transition-colors duration-150 hover:bg-[var(--color-hover)] ${
            isMic && state.muted ? "text-warn" : silent ? "text-faint hover:text-ink" : "text-ink"
          }`}
        >
          {isMic ? <MicOsdGlyph muted={state.muted} /> : <VolumeGlyph volume={state.volume} muted={state.muted} />}
        </button>

        <div
          ref={trackRef}
          role="slider"
          tabIndex={-1}
          aria-label="Громкость"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={fill}
          onPointerDown={handleTrackPointerDown}
          onPointerMove={handleTrackPointerMove}
          onPointerUp={handleTrackPointerUp}
          onPointerCancel={handleTrackPointerUp}
          className="group relative flex h-7 min-w-0 flex-1 cursor-pointer items-center touch-none"
        >
          <div className="relative h-[5px] w-full overflow-hidden rounded-full bg-[color-mix(in_srgb,var(--color-ink)_13%,transparent)] transition-[height] duration-100 group-hover:h-[6px]">
            <div
              className={`h-full rounded-full ${
                dragging ? "" : "transition-[width,background-color] duration-75 ease-out"
              } ${silent ? "bg-faint/60" : "bg-signal"}`}
              style={{ width: `${fill}%` }}
            />
          </div>
          <span
            aria-hidden="true"
            className={`pointer-events-none absolute top-1/2 size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border border-panel bg-ink shadow-[0_1px_4px_rgba(0,0,0,0.45)] transition-opacity duration-100 ${
              dragging ? "opacity-100 scale-110" : "opacity-0 group-hover:opacity-100"
            }`}
            style={{ left: `${fill}%` }}
          />
        </div>

        <span
          className={`min-w-[26px] shrink-0 pr-0.5 text-right font-mono text-[13px] font-[480] leading-none tabular-nums transition-colors duration-150 ${
            silent ? "text-faint" : "text-ink"
          }`}
        >
          {state.volume}
        </span>
      </div>
    </div>
  );
}

function VolumeGlyph({ volume, muted }: { volume: number; muted: boolean }) {
  if (muted || volume === 0) {
    return (
      <svg className="size-[17px]" viewBox="0 0 18 18" fill="none" aria-hidden="true">
        <path
          d="M3 6.75H5.8L9.5 3.75V14.25L5.8 11.25H3C2.59 11.25 2.25 10.91 2.25 10.5V7.5C2.25 7.09 2.59 6.75 3 6.75Z"
          stroke="currentColor"
          strokeWidth="1.4"
          strokeLinejoin="round"
        />
        <path
          d="M12.25 6.75L15.75 11.25M15.75 6.75L12.25 11.25"
          stroke="currentColor"
          strokeWidth="1.45"
          strokeLinecap="round"
        />
      </svg>
    );
  }
  return (
    <svg className="size-[17px]" viewBox="0 0 18 18" fill="none" aria-hidden="true">
      <path
        d="M3 6.75H5.8L9.5 3.75V14.25L5.8 11.25H3C2.59 11.25 2.25 10.91 2.25 10.5V7.5C2.25 7.09 2.59 6.75 3 6.75Z"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <path
        d="M12.2 6.6C13 7.25 13.45 8.08 13.45 9C13.45 9.92 13 10.75 12.2 11.4"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
      />
      {volume >= 50 ? (
        <path
          d="M14.1 4.8C15.35 5.85 16 7.3 16 9C16 10.7 15.35 12.15 14.1 13.2"
          stroke="currentColor"
          strokeWidth="1.4"
          strokeLinecap="round"
        />
      ) : null}
    </svg>
  );
}

function NotchVolumeGlyph({ volume, muted }: { volume: number; muted: boolean }) {
  if (muted || volume === 0) {
    return (
      <svg className="size-[16px]" viewBox="0 0 20 20" fill="none" aria-hidden="true">
        <path
          d="M3.2 7.5H6.2L10.3 4.1C10.75 3.72 11.4 4.04 11.4 4.62V15.38C11.4 15.96 10.75 16.28 10.3 15.9L6.2 12.5H3.2C2.65 12.5 2.2 12.05 2.2 11.5V8.5C2.2 7.95 2.65 7.5 3.2 7.5Z"
          fill="currentColor"
        />
        <path
          d="M13.6 7.4L17.4 12.6M17.4 7.4L13.6 12.6"
          stroke="currentColor"
          strokeWidth="1.65"
          strokeLinecap="round"
        />
      </svg>
    );
  }
  return (
    <svg className="size-[16px]" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <path
        d="M3.2 7.5H6.2L10.3 4.1C10.75 3.72 11.4 4.04 11.4 4.62V15.38C11.4 15.96 10.75 16.28 10.3 15.9L6.2 12.5H3.2C2.65 12.5 2.2 12.05 2.2 11.5V8.5C2.2 7.95 2.65 7.5 3.2 7.5Z"
        fill="currentColor"
      />
      <path
        d="M13.5 7.25C14.35 8 14.85 8.95 14.85 10C14.85 11.05 14.35 12 13.5 12.75"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
      />
      {volume >= 50 ? (
        <path
          d="M15.65 5.3C17 6.5 17.75 8.15 17.75 10C17.75 11.85 17 13.5 15.65 14.7"
          stroke="currentColor"
          strokeWidth="1.6"
          strokeLinecap="round"
        />
      ) : null}
    </svg>
  );
}

function MicOsdGlyph({ muted, className = "size-[17px]" }: { muted: boolean; className?: string }) {
  return (
    <svg className={className} viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="6.75" y="2.25" width="4.5" height="8.25" rx="2.25" />
      <path d="M3.75 8.25a5.25 5.25 0 0 0 10.5 0" />
      <path d="M9 13.5v2.25" />
      <path d="M6.5 15.75h5" />
      {muted ? <path d="M3 3l12 12" strokeWidth="1.5" /> : null}
    </svg>
  );
}
