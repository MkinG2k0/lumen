import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { defaultStartMenu } from "@features/start-menu/model";
import { api, desktop } from "@shared/api";
import type { EditorPreviewItemRequest, EditorPreviewItemResult } from "@shared/model/types";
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
  if (edge === "top") return "top-2 left-1/2 -translate-x-1/2";
  if (edge === "left") return "left-2 top-1/2 -translate-y-1/2";
  if (edge === "right") return "right-2 top-1/2 -translate-y-1/2";
  return "bottom-2 left-1/2 -translate-x-1/2";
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
  hidden,
}: {
  dock: DockPrefs;
  snap?: DockSnapshot;
  hidden: boolean;
}) {
  const boxRef = useRef<HTMLDivElement>(null);
  const pairRef = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(1);
  const [previews, setPreviews] = useState<Record<string, EditorPreviewItemResult>>({});
  const [sourcesVersion, setSourcesVersion] = useState(0);
  const seqRef = useRef(0);
  const loadedRef = useRef(false);

  const effectiveDock = useMemo<DockPrefs>(
    () => ({ ...dock, trayHidden: hidden || dock.trayHidden }),
    [dock, hidden],
  );

  const requestKey = useMemo(
    () => JSON.stringify({ dock: effectiveDock, v: sourcesVersion }),
    [effectiveDock, sourcesVersion],
  );

  useEffect(() => {
    if (!desktop()) return;
    const sub = listen("dock-editor-preview-sources", () => {
      setSourcesVersion((prev) => prev + 1);
    });
    return () => {
      void sub.then((drop) => drop());
    };
  }, []);

  useEffect(() => {
    if (!desktop()) return;
    let cancelled = false;
    const items: EditorPreviewItemRequest[] = [
      { id: "apps", kind: "bar-apps" },
      { id: "tools", kind: "bar-tools" },
    ];
    if (effectiveDock.sensors) {
      items.push({ id: "sensors", kind: "bar-sensors" });
    }

    const run = () => {
      const seq = ++seqRef.current;
      void api
        .dockEditorNativePreview({
          dock: effectiveDock,
          startMenu: defaultStartMenu(),
          scale: Math.max(1, window.devicePixelRatio || 1),
          startOpen: false,
          items,
        })
        .then((res) => {
          if (cancelled || seq !== seqRef.current || !res.items.length) return;
          loadedRef.current = true;
          const next: Record<string, EditorPreviewItemResult> = {};
          for (const item of res.items) {
            next[item.id] = item;
          }
          setPreviews(next);
        })
        .catch(() => undefined);
    };

    if (!loadedRef.current) {
      run();
      return () => {
        cancelled = true;
      };
    }

    const timer = window.setTimeout(run, 60);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [requestKey, effectiveDock]);

  useLayoutEffect(() => {
    const recompute = () => {
      const box = boxRef.current;
      const pair = pairRef.current;
      if (!box || !pair) return;
      const availW = Math.max(0, box.clientWidth - 16);
      const availH = Math.max(0, box.clientHeight - 16);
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
  }, [dock, hidden, previews]);

  const side = edgeIsSide(dock.appsEdge);
  const isNotch = dock.style === "notch";
  const stacked = dock.toolsPlace === "above" || dock.toolsPlace === "below";
  const height = side ? "h-[164px]" : stacked ? "h-[132px]" : "h-[100px]";
  const apps = previews.apps;
  const tools = previews.tools;
  const sensors = dock.sensors ? previews.sensors : null;

  return (
    <div
      ref={boxRef}
      className={`relative ${height} w-full overflow-hidden rounded-lg border border-line bg-[linear-gradient(120deg,#223149,#18212e_55%,#111821)]`}
      inert
    >
      <div className={`absolute ${anchorPositionClass(dock.appsEdge, isNotch)}`}>
        <div
          ref={pairRef}
          className={`flex w-max gap-2 ${pairFlexClass(dock.toolsPlace)}`}
          style={{
            transform: `scale(${scale})`,
            transformOrigin: pairOrigin(dock.appsEdge),
          }}
        >
          {sensors ? (
            <img
              src={sensors.dataUrl}
              alt=""
              draggable={false}
              className="block select-none"
              style={{ width: `${sensors.width}px`, height: `${sensors.height}px` }}
            />
          ) : null}
          {apps ? (
            <img
              src={apps.dataUrl}
              alt=""
              draggable={false}
              className="block select-none"
              style={{ width: `${apps.width}px`, height: `${apps.height}px` }}
            />
          ) : (
            <div
              className="rounded-xl border border-white/10 bg-[#12141a]/80"
              style={{ width: "260px", height: `${dock.height}px` }}
            />
          )}
          {tools ? (
            <img
              src={tools.dataUrl}
              alt=""
              draggable={false}
              className="block select-none"
              style={{ width: `${tools.width}px`, height: `${tools.height}px` }}
            />
          ) : (
            <div
              className="rounded-xl border border-white/10 bg-[#12141a]/80"
              style={{ width: "160px", height: `${dock.height}px` }}
            />
          )}
        </div>
      </div>
    </div>
  );
}
