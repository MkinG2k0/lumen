import { useLayoutEffect, useRef, useState } from "react";

import { DockBar } from "./bar";
import { DockSensorsBar } from "./sensors-bar";
import {
  edgeIsSide,
  type DockEdge,
  type DockPrefs,
  type DockSnapshot,
  type ToolsPlace,
} from "./model";

function anchorPositionClass(edge: DockEdge, notch: boolean) {
  if (notch) {
    if (edge === "top") return "top-0 left-1/2 -translate-x-1/2";
    if (edge === "left") return "left-0 top-1/2 -translate-y-1/2";
    if (edge === "right") return "right-0 top-1/2 -translate-y-1/2";
    return "bottom-0 left-1/2 -translate-x-1/2";
  }
  if (edge === "top") return "top-3 left-1/2 -translate-x-1/2";
  if (edge === "left") return "left-3 top-1/2 -translate-y-1/2";
  if (edge === "right") return "right-3 top-1/2 -translate-y-1/2";
  return "bottom-3 left-1/2 -translate-x-1/2";
}

function pairOrigin(edge: DockEdge): string {
  if (edge === "top") return "top center";
  if (edge === "left") return "left center";
  if (edge === "right") return "right center";
  return "bottom center";
}

function pairFlexClass(place: ToolsPlace): string {
  if (place === "left") return "flex-row-reverse items-center";
  if (place === "above") return "flex-col-reverse items-center";
  if (place === "below") return "flex-col items-center";
  return "flex-row items-center";
}

export function EdgePreview({
  dock,
  snap,
  hidden,
}: {
  dock: DockPrefs;
  snap: DockSnapshot;
  hidden: boolean;
}) {
  const boxRef = useRef<HTMLDivElement>(null);
  const pairRef = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(1);

  useLayoutEffect(() => {
    const recompute = () => {
      const box = boxRef.current;
      const pair = pairRef.current;
      if (!box || !pair) return;
      const availW = Math.max(40, box.clientWidth - 24);
      const availH = Math.max(40, box.clientHeight - 24);
      const pairW = pair.scrollWidth;
      const pairH = pair.scrollHeight;
      if (pairW <= 0 || pairH <= 0) return;
      const next = Math.min(1, availW / pairW, availH / pairH);
      setScale((prev) => (Math.abs(prev - next) < 0.005 ? prev : next));
    };

    recompute();
    const obs =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(recompute) : null;
    if (boxRef.current) obs?.observe(boxRef.current);
    if (pairRef.current) obs?.observe(pairRef.current);
    return () => obs?.disconnect();
  }, [dock, snap, hidden]);

  const side = edgeIsSide(dock.appsEdge);
  const isNotch = dock.style === "notch";

  return (
    <div
      ref={boxRef}
      className="relative h-[220px] w-full overflow-hidden rounded-[12px] border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)]"
      style={{
        background:
          "radial-gradient(120% 95% at 15% 15%, rgba(44, 92, 168, 0.42), transparent 58%), radial-gradient(95% 85% at 85% 22%, rgba(92, 58, 152, 0.34), transparent 55%), radial-gradient(110% 90% at 50% 100%, rgba(24, 98, 118, 0.28), transparent 60%), linear-gradient(180deg, #0b0e14 0%, #07080b 100%)",
      }}
    >
      <div className={`absolute ${anchorPositionClass(dock.appsEdge, isNotch)}`}>
        <div
          ref={pairRef}
          className={`flex gap-2 ${pairFlexClass(dock.toolsPlace)}`}
          style={{
            transform: `scale(${scale})`,
            transformOrigin: pairOrigin(dock.appsEdge),
          }}
        >
          {dock.sensors ? (
            <DockSensorsBar prefs={dock} side={side} interactive={false} />
          ) : null}
          <DockBar
            prefs={dock}
            snapshot={snap}
            role="apps"
            side={side}
            interactive={false}
            showHidden={hidden || dock.trayHidden}
          />
          <DockBar
            prefs={dock}
            snapshot={snap}
            role="tools"
            side={side}
            interactive={false}
            showHidden={hidden || dock.trayHidden}
          />
        </div>
      </div>
    </div>
  );
}
