import { useEffect, useState } from "react";

import { api, desktop } from "@shared/api";
import type { DockTray } from "@shared/model/types";
import { SAMPLE_DOCK } from "../model";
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

export function TrayFlyout({ seq }: { seq: number }) {
  const [icons, setIcons] = useState<DockTray[] | null>(() =>
    desktop() ? getCachedTray() : selectTrayIcons(SAMPLE_DOCK.tray),
  );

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
    return () => {
      stop = true;
      window.clearInterval(id);
    };
  }, [seq]);

  const count = icons?.length ?? 0;
  const { width } = trayFlyoutSize(count);
  const cols = Math.min(COLS, Math.max(1, count));

  return (
    <FlyoutCard style={{ width }}>
      {icons === null ? (
        <div className="flyout-tray-empty" aria-hidden="true">
          &nbsp;
        </div>
      ) : icons.length === 0 ? (
        <div className="flyout-tray-empty">Нет скрытых значков</div>
      ) : (
        <div
          className="flyout-tray-grid"
          style={{ gridTemplateColumns: `repeat(${cols}, ${CELL}px)` }}
        >
          {icons.map((icon) => (
            <button
              key={icon.id}
              type="button"
              className="flyout-tray-cell"
              title={icon.tip || "Значок"}
              aria-label={icon.tip || "Значок"}
              onClick={() => void api.dockTrayAction(icon.id, "left")}
              onDoubleClick={() => void api.dockTrayAction(icon.id, "double")}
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
          ))}
        </div>
      )}
    </FlyoutCard>
  );
}
