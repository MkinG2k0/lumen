import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { listen } from "@tauri-apps/api/event";

import { desktop } from "@shared/api";
import type { DockEdge } from "@shared/model/types";

export const NOTCH_FLARE_PX = 22;
const NOTCH_DEFAULT_ENTER_MS = 280;
const NOTCH_DEFAULT_EXIT_MS = 180;

export type DockNotchRevealPayload = {
  open: boolean;
  ms: number;
  fresh?: boolean;
};

export type DockNotchJoin = {
  joinStart: boolean;
  joinEnd: boolean;
};

/**
 * Builds the concave-ear notch SVG path in canonical orientation:
 * - horizontal: flat against y = 0, protruding downward to y = height * progress
 *   (flipped with scaleY(-1) for bottom edge)
 * - vertical: flat against x = 0, protruding rightward to x = width * progress
 *   (flipped with scaleX(-1) for right edge)
 *
 * When `joinStart` or `joinEnd` is true, that side is straight/square with no ear
 * so visually merged notch windows touch seamlessly with one continuous background.
 */
export function buildDockNotchPath(
  width: number,
  height: number,
  progress: number,
  radius: number,
  vertical: boolean,
  joinStart = false,
  joinEnd = false,
): string {
  const w = Math.max(1, width);
  const h = Math.max(1, height);
  const t = Math.max(0, Math.min(1, progress));
  const f = (n: number) => n.toFixed(2);

  if (!vertical) {
    const leftFlare = joinStart ? 0 : Math.min(NOTCH_FLARE_PX, w * 0.25);
    const rightFlare = joinEnd ? 0 : Math.min(NOTCH_FLARE_PX, w * 0.25);
    const left = leftFlare;
    const right = w - rightFlare;
    const bodyW = Math.max(4, right - left);
    if (t <= 0.001) {
      return `M ${f(left)} 0 L ${f(right)} 0 Z`;
    }
    const curH = h * t;
    const maxR = Math.min(Math.max(4, radius), curH * 0.65, bodyW * 0.45);
    const rL = joinStart ? 0 : maxR;
    const rR = joinEnd ? 0 : maxR;
    const yArcL = curH - rL;
    const yArcR = curH - rR;
    const flareWStart = leftFlare * (0.25 + 0.75 * Math.pow(t, 0.85));
    const flareWEnd = rightFlare * (0.25 + 0.75 * Math.pow(t, 0.85));
    const x0 = Math.max(0, left - flareWStart);
    const x1 = Math.min(w, right + flareWEnd);
    const cp1L = flareWStart * (0.45 + 0.15 * t);
    const cp2L = yArcL * (0.42 - 0.2 * t);
    const cp1R = flareWEnd * (0.45 + 0.15 * t);
    const cp2R = yArcR * (0.42 - 0.2 * t);

    const startSeg = joinStart
      ? `M -1 -1 L -1 ${f(curH)}`
      : `M ${f(x0)} -1 L ${f(x0)} 0 C ${f(x0 + cp1L)} 0 ${f(left)} ${f(cp2L)} ${f(left)} ${f(yArcL)} A ${f(rL)} ${f(rL)} 0 0 0 ${f(left + rL)} ${f(curH)}`;
    const endSeg = joinEnd
      ? `L ${f(w + 1)} ${f(curH)} L ${f(w + 1)} -1 Z`
      : `L ${f(right - rR)} ${f(curH)} A ${f(rR)} ${f(rR)} 0 0 0 ${f(right)} ${f(yArcR)} C ${f(right)} ${f(cp2R)} ${f(x1 - cp1R)} 0 ${f(x1)} 0 L ${f(x1)} -1 Z`;
    return `${startSeg} ${endSeg}`;
  }

  const topFlare = joinStart ? 0 : Math.min(NOTCH_FLARE_PX, h * 0.25);
  const bottomFlare = joinEnd ? 0 : Math.min(NOTCH_FLARE_PX, h * 0.25);
  const top = topFlare;
  const bottom = h - bottomFlare;
  const bodyH = Math.max(4, bottom - top);
  if (t <= 0.001) {
    return `M 0 ${f(top)} L 0 ${f(bottom)} Z`;
  }
  const curW = w * t;
  const maxR = Math.min(Math.max(4, radius), curW * 0.65, bodyH * 0.45);
  const rT = joinStart ? 0 : maxR;
  const rB = joinEnd ? 0 : maxR;
  const xArcT = curW - rT;
  const xArcB = curW - rB;
  const flareHStart = topFlare * (0.25 + 0.75 * Math.pow(t, 0.85));
  const flareHEnd = bottomFlare * (0.25 + 0.75 * Math.pow(t, 0.85));
  const y0 = Math.max(0, top - flareHStart);
  const y1 = Math.min(h, bottom + flareHEnd);
  const cp1T = flareHStart * (0.45 + 0.15 * t);
  const cp2T = xArcT * (0.42 - 0.2 * t);
  const cp1B = flareHEnd * (0.45 + 0.15 * t);
  const cp2B = xArcB * (0.42 - 0.2 * t);

  const startSeg = joinStart
    ? `M -1 -1 L ${f(curW)} -1`
    : `M -1 ${f(y0)} L 0 ${f(y0)} C 0 ${f(y0 + cp1T)} ${f(cp2T)} ${f(top)} ${f(xArcT)} ${f(top)} A ${f(rT)} ${f(rT)} 0 0 1 ${f(curW)} ${f(top + rT)}`;
  const endSeg = joinEnd
    ? `L ${f(curW)} ${f(h + 1)} L -1 ${f(h + 1)} Z`
    : `L ${f(curW)} ${f(bottom - rB)} A ${f(rB)} ${f(rB)} 0 0 1 ${f(xArcB)} ${f(bottom)} C ${f(cp2B)} ${f(bottom)} 0 ${f(y1 - cp1B)} 0 ${f(y1)} L -1 ${f(y1)} Z`;
  return `${startSeg} ${endSeg}`;
}

export function dockNotchContentTransform(
  progress: number,
  edge: DockEdge,
  thickness: number,
): string {
  const shift = (1 - Math.max(0, Math.min(1, progress))) * Math.max(16, thickness);
  if (edge === "bottom") return `translate3d(0, ${shift.toFixed(2)}px, 0)`;
  if (edge === "top") return `translate3d(0, ${(-shift).toFixed(2)}px, 0)`;
  if (edge === "right") return `translate3d(${shift.toFixed(2)}px, 0, 0)`;
  return `translate3d(${(-shift).toFixed(2)}px, 0, 0)`;
}

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
  );
}

export function DockNotchBody({
  hostRef,
  edge,
  radius,
  interactive,
  join,
  children,
}: {
  hostRef: RefObject<HTMLDivElement | null>;
  edge: DockEdge;
  radius: number;
  interactive: boolean;
  join?: DockNotchJoin;
  children: ReactNode;
}) {
  const vertical = edge === "left" || edge === "right";
  const pathRef = useRef<SVGPathElement | null>(null);
  const contentRef = useRef<HTMLDivElement | null>(null);
  const progressRef = useRef(1);
  const rafRef = useRef<number | null>(null);
  const [size, setSize] = useState<{ w: number; h: number }>({ w: 240, h: 52 });
  const sizeRef = useRef(size);
  sizeRef.current = size;
  const edgeRef = useRef(edge);
  edgeRef.current = edge;
  const radiusRef = useRef(radius);
  radiusRef.current = radius;
  const effectiveJoin: DockNotchJoin = join ?? { joinStart: false, joinEnd: false };
  const joinRef = useRef(effectiveJoin);
  joinRef.current = effectiveJoin;

  const paint = useCallback((progress: number) => {
    const t = Math.max(0, Math.min(1, progress));
    progressRef.current = t;
    const { w, h } = sizeRef.current;
    const curEdge = edgeRef.current;
    const isVert = curEdge === "left" || curEdge === "right";
    const { joinStart, joinEnd } = joinRef.current;
    if (pathRef.current) {
      pathRef.current.setAttribute(
        "d",
        buildDockNotchPath(w, h, t, radiusRef.current, isVert, joinStart, joinEnd),
      );
    }
    if (contentRef.current) {
      const thickness = isVert ? w : h;
      contentRef.current.style.transform = dockNotchContentTransform(t, curEdge, thickness);
      contentRef.current.style.opacity = t >= 0.25 ? "1" : (t * 4).toFixed(3);
    }
  }, []);

  const animate = useCallback(
    (target: 0 | 1, ms: number, fromOverride?: number) => {
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
      if (prefersReducedMotion() || ms === 0) {
        paint(target);
        return;
      }
      const from = fromOverride ?? progressRef.current;
      paint(from);
      if (Math.abs(target - from) < 0.001) {
        paint(target);
        return;
      }
      const duration = Math.max(
        1,
        ms > 0 ? ms : target === 1 ? NOTCH_DEFAULT_ENTER_MS : NOTCH_DEFAULT_EXIT_MS,
      );
      let startTime: number | null = null;
      let primed = fromOverride === undefined;
      const step = (now: number) => {
        if (!primed) {
          primed = true;
          paint(from);
          rafRef.current = requestAnimationFrame(step);
          return;
        }
        if (startTime === null) startTime = now;
        const raw = Math.min(1, (now - startTime) / duration);
        const eased = target === 1 ? 1 - Math.pow(1 - raw, 3.4) : raw * raw;
        const value = from + (target - from) * eased;
        paint(value);
        if (raw < 1) {
          rafRef.current = requestAnimationFrame(step);
        } else {
          rafRef.current = null;
          paint(target);
        }
      };
      rafRef.current = requestAnimationFrame(step);
    },
    [paint],
  );

  useLayoutEffect(() => {
    const el = hostRef.current;
    if (!el) return;
    const measure = () => {
      const rect = el.getBoundingClientRect();
      const w = Math.max(1, Math.round(rect.width));
      const h = Math.max(1, Math.round(rect.height));
      if (w !== sizeRef.current.w || h !== sizeRef.current.h) {
        sizeRef.current = { w, h };
        setSize({ w, h });
      }
      paint(progressRef.current);
    };
    measure();
    const obs = typeof ResizeObserver !== "undefined" ? new ResizeObserver(measure) : null;
    obs?.observe(el);
    return () => obs?.disconnect();
  }, [hostRef, paint]);

  useLayoutEffect(() => {
    const el = hostRef.current;
    if (el) {
      el.classList.toggle("is-join-start", effectiveJoin.joinStart);
      el.classList.toggle("is-join-end", effectiveJoin.joinEnd);
    }
    paint(progressRef.current);
  }, [hostRef, edge, radius, size, effectiveJoin.joinStart, effectiveJoin.joinEnd, paint]);

  useEffect(() => {
    if (!interactive || !desktop()) return;
    let stop = false;
    const unlistenReveal = listen<DockNotchRevealPayload>("dock-notch-reveal", (event) => {
      if (stop || !event.payload) return;
      const nextOpen = Boolean(event.payload.open);
      const nextMs = Math.max(0, Math.round(event.payload.ms ?? 280));
      if (nextOpen) {
        const startFromZero = Boolean(event.payload.fresh) || progressRef.current < 0.05;
        animate(1, nextMs, startFromZero ? 0 : undefined);
      } else {
        animate(0, nextMs);
      }
    });
    return () => {
      stop = true;
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
      void unlistenReveal.then((drop) => drop());
    };
  }, [interactive, animate]);

  const flipClass =
    edge === "bottom" ? "scale-y-[-1]" : edge === "right" ? "scale-x-[-1]" : "";

  return (
    <>
      <svg
        viewBox={`0 0 ${size.w} ${size.h}`}
        preserveAspectRatio="none"
        aria-hidden="true"
        className={`dock-notch-svg ${flipClass}`}
      >
        <path
          ref={pathRef}
          d={buildDockNotchPath(
            size.w,
            size.h,
            progressRef.current,
            radius,
            vertical,
            effectiveJoin.joinStart,
            effectiveJoin.joinEnd,
          )}
          fill="var(--shell-bg, rgba(32, 32, 32, 0.92))"
        />
      </svg>
      <div ref={contentRef} className="dock-notch-content">
        {children}
      </div>
    </>
  );
}
