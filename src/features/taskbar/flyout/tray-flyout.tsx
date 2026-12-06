import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import type { DockTray, DockTrayDragEvent } from "@shared/model/types";
import { SAMPLE_DOCK } from "../model";
import { adjustMoveIndex, beginTrayPointerDrag, computeGridInsertIndex } from "../tray-dnd";
import { getCachedTray, selectTrayIcons, setCachedTray } from "./cache";
import { FlyoutCard } from "./shell";

const COLS = 5;
const CELL = 42;
const GAP = 4;
const PAD = 10;

export function trayFlyoutSize(count: number) {
  if (count <= 0) {
    return { width: 220, height: 64 };
  }
  const cols = Math.min(COLS, Math.max(1, count));
  const rows = Math.ceil(count / COLS);
  const width = Math.max(120, PAD * 2 + cols * CELL + (cols - 1) * GAP + 2);
  const height = PAD * 2 + rows * CELL + (rows - 1) * GAP + 2;
  return { width, height };
}

type FlyoutDragState = {
  dragId: string;
  source: "flyout" | "bar";
  overFlyout: boolean;
  insertIndex: number | null;
};

export function TrayFlyout({ seq }: { seq: number }) {
  const [icons, setIcons] = useState<DockTray[] | null>(() =>
    desktop() ? getCachedTray() : selectTrayIcons(SAMPLE_DOCK.tray),
  );
  const [dragState, setDragState] = useState<FlyoutDragState | null>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const iconsRef = useRef(icons);
  const suppressClickUntilRef = useRef(0);
  iconsRef.current = icons;

  useEffect(() => {
    if (!desktop()) {
      setIcons(selectTrayIcons(SAMPLE_DOCK.tray));
      return;
    }
    let stop = false;
    const cached = getCachedTray();
    let lastSize: { width: number; height: number } | null = cached ? trayFlyoutSize(cached.length) : null;
    if (lastSize) {
      void api.dockFlyoutResize(lastSize.width, lastSize.height);
    }
    const pull = () => {
      void api
        .dockSnapshot()
        .then((snap) => {
          if (stop) return;
          const list = selectTrayIcons(snap.tray);
          setCachedTray(list);
          setIcons(list);
          const { width, height } = trayFlyoutSize(list.length);
          if (!lastSize || lastSize.width !== width || lastSize.height !== height) {
            lastSize = { width, height };
            void api.dockFlyoutResize(width, height);
          }
        })
        .catch(() => undefined);
    };
    pull();
    const id = window.setInterval(pull, 1200);
    const unlistenChanged = listen("dock-tray-changed", () => {
      if (!stop) pull();
    });
    const unlistenDrag = listen<DockTrayDragEvent>("dock-tray-drag", (event) => {
      if (stop) return;
      const payload = event.payload;
      const cells = gridRef.current
        ? Array.from(gridRef.current.querySelectorAll<HTMLElement>("[data-tray-id]"))
        : [];
      const rects = cells.map((el) => el.getBoundingClientRect());

      if (payload.phase === "move") {
        if (payload.over === "flyout") {
          const insertIndex = computeGridInsertIndex(rects, payload.flyoutX, payload.flyoutY);
          setDragState({
            dragId: payload.id,
            source: payload.source,
            overFlyout: true,
            insertIndex,
          });
        } else {
          setDragState({
            dragId: payload.id,
            source: payload.source,
            overFlyout: false,
            insertIndex: null,
          });
        }
        return;
      }

      suppressClickUntilRef.current = Date.now() + 350;
      setDragState(null);

      if (payload.phase === "drop" && payload.over === "flyout") {
        const rawIndex = computeGridInsertIndex(rects, payload.flyoutX, payload.flyoutY);
        const fromIndex =
          payload.source === "flyout"
            ? (iconsRef.current ?? []).findIndex((item) => item.id === payload.id)
            : -1;
        const targetIndex =
          payload.source === "flyout" ? adjustMoveIndex(rawIndex, fromIndex) : rawIndex;
        void api.dockTrayMove(payload.id, true, targetIndex);
      }
    });
    return () => {
      stop = true;
      window.clearInterval(id);
      void unlistenChanged.then((drop) => drop());
      void unlistenDrag.then((drop) => drop());
    };
  }, [seq]);

  const count = icons?.length ?? 0;
  const { width } = trayFlyoutSize(count);
  const cols = Math.min(COLS, Math.max(1, count));

  return (
    <FlyoutCard className={dragState?.overFlyout ? "is-drop-target" : ""} style={{ width }}>
      {icons === null ? (
        <div className="flyout-tray-empty" aria-hidden="true">
          &nbsp;
        </div>
      ) : icons.length === 0 ? (
        <div className="flyout-tray-empty">Нет скрытых значков</div>
      ) : (
        <div
          ref={gridRef}
          className="flyout-tray-grid"
          style={{ gridTemplateColumns: `repeat(${cols}, ${CELL}px)` }}
        >
          {icons.map((icon, idx) => {
            const dropBefore = Boolean(dragState?.overFlyout && dragState.insertIndex === idx);
            const dropAfter = Boolean(
              dragState?.overFlyout &&
                dragState.insertIndex === icons.length &&
                idx === icons.length - 1,
            );
            return (
              <button
                key={icon.id}
                data-tray-id={icon.id}
                type="button"
                className={`flyout-tray-cell${dragState?.dragId === icon.id ? " is-dragging" : ""}${dropBefore ? " is-drop-before" : ""}${dropAfter ? " is-drop-after" : ""}`}
                title={icon.tip || "Значок"}
                aria-label={icon.tip || "Значок"}
                onPointerDown={(event) => {
                  if (!desktop()) return;
                  beginTrayPointerDrag(
                    event,
                    () => void api.dockTrayDragStart(icon.id, "flyout", icon.icon),
                    () => {
                      suppressClickUntilRef.current = Date.now() + 350;
                    },
                  );
                }}
                onClick={() => {
                  if (Date.now() < suppressClickUntilRef.current) return;
                  void api.dockTrayAction(icon.id, "left");
                }}
                onDoubleClick={() => {
                  if (Date.now() < suppressClickUntilRef.current) return;
                  void api.dockTrayAction(icon.id, "double");
                }}
                onContextMenu={(event) => {
                  event.preventDefault();
                  void api.dockTrayAction(icon.id, "right");
                }}
              >
                {icon.icon ? (
                  <img src={icon.icon} alt="" draggable={false} />
                ) : (
                  <span className="dock-dot" />
                )}
              </button>
            );
          })}
        </div>
      )}
    </FlyoutCard>
  );
}
