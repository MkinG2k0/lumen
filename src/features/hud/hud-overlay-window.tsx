import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useEffect, useMemo, useRef, useState } from "react";

import { useHwMon } from "@features/sensors/use-hwmon";
import { desktop } from "@shared/api";
import { activeSceneOf, moveWidgetInScene, snapCoord } from "./model";
import { useHud } from "./use-hud";
import { HudWidgetView } from "./hud-widget-view";

export function HudOverlayWindow() {
  const [active, setActive] = useState(() => !desktop());

  useEffect(() => {
    if (!desktop()) return;
    const hud = getCurrentWebviewWindow();
    let mounted = true;
    let receivedVisibility = false;
    const subscription = hud.listen<boolean>("hud-window-visibility", ({ payload }) => {
      receivedVisibility = true;
      if (mounted) setActive(payload);
    });
    void subscription.then(async () => {
      const visible = await hud.isVisible();
      if (mounted && !receivedVisibility) setActive(visible);
    }).catch(() => undefined);
    return () => {
      mounted = false;
      void subscription.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, []);

  // Keep the native window warm, but stop widget timers, telemetry and sensor
  // subscriptions while it is hidden. Reopening pulls fresh snapshots.
  return active ? <ActiveHud /> : null;
}

function ActiveHud() {
  const { config, telemetry, saveConfig, setEditMode } = useHud();
  const { snapshot: hwmon, getHistory } = useHwMon();
  const [, setTick] = useState(0);

  // Обновляем часы в системном виджете раз в секунду
  useEffect(() => {
    const timer = window.setInterval(() => setTick((t) => t + 1), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const scene = activeSceneOf(config);
  const scale = scene.style.scale || 1;

  const [dragOverride, setDragOverride] = useState<{
    widgetId: string;
    x: number;
    y: number;
  } | null>(null);

  const widgets = useMemo(() => {
    if (!dragOverride) return scene.widgets;
    return scene.widgets.map((w) =>
      w.id === dragOverride.widgetId ? { ...w, x: dragOverride.x, y: dragOverride.y } : w,
    );
  }, [scene.widgets, dragOverride]);

  const bounds = useMemo(() => {
    let maxW = 0;
    let maxH = 0;
    for (const w of widgets) {
      maxW = Math.max(maxW, w.x + w.w);
      maxH = Math.max(maxH, w.y + w.h);
    }
    return { w: Math.max(maxW, 120), h: Math.max(maxH, 40) };
  }, [widgets]);

  const dragRef = useRef<{
    widgetId: string;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
    lastX: number;
    lastY: number;
  } | null>(null);

  const containerPosStyle = useMemo(() => {
    const ox = config.offsetX;
    const oy = config.offsetY;
    const base = {
      width: `${bounds.w}px`,
      height: `${bounds.h}px`,
      transform: `scale(${scale})`,
    };
    switch (config.anchor) {
      case "top-right":
        return { ...base, top: `${oy}px`, right: `${ox}px`, transformOrigin: "top right" };
      case "bottom-left":
        return { ...base, bottom: `${oy}px`, left: `${ox}px`, transformOrigin: "bottom left" };
      case "bottom-right":
        return { ...base, bottom: `${oy}px`, right: `${ox}px`, transformOrigin: "bottom right" };
      case "free":
      case "top-left":
      default:
        return { ...base, top: `${oy}px`, left: `${ox}px`, transformOrigin: "top left" };
    }
  }, [bounds.h, bounds.w, config.anchor, config.offsetX, config.offsetY, scale]);

  const handlePointerMove = (e: React.PointerEvent) => {
    const drag = dragRef.current;
    if (!drag || !config.editMode) return;
    const dx = (e.clientX - drag.startX) / scale;
    const dy = (e.clientY - drag.startY) / scale;
    const nx = snapCoord(drag.origX + dx);
    const ny = snapCoord(drag.origY + dy);
    if (nx === drag.lastX && ny === drag.lastY) return;
    drag.lastX = nx;
    drag.lastY = ny;
    setDragOverride({ widgetId: drag.widgetId, x: nx, y: ny });
  };

  const handlePointerUp = () => {
    const drag = dragRef.current;
    dragRef.current = null;
    setDragOverride(null);
    if (!drag) return;
    if (drag.lastX !== drag.origX || drag.lastY !== drag.origY) {
      void saveConfig(moveWidgetInScene(config, drag.widgetId, drag.lastX, drag.lastY, true));
    }
  };

  return (
    <div
      className={`relative h-screen w-screen overflow-hidden select-none ${
        config.editMode ? "bg-black/20" : "bg-transparent pointer-events-none"
      }`}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
    >
      {config.editMode && (
        <div className="fixed top-4 left-1/2 z-50 -translate-x-1/2 flex items-center gap-3 rounded-xl border border-white/15 bg-[#0d0d0f]/95 px-3.5 py-2 text-[12px] text-white shadow-2xl">
          <span className="font-medium">Режим перемещения оверлея</span>
          <span className="text-white/55">Перетащите блоки мышью</span>
          <button
            type="button"
            onClick={() => void setEditMode(false)}
            className="rounded-lg bg-white px-2.5 py-1 text-[11px] font-semibold text-black hover:bg-white/90"
          >
            Зафиксировать
          </button>
        </div>
      )}

      <div className="absolute" style={containerPosStyle}>
        {widgets.map((widget) => (
          <div
            key={widget.id}
            style={{
              position: "absolute",
              left: `${widget.x}px`,
              top: `${widget.y}px`,
              width: `${widget.w}px`,
              height: `${widget.h}px`,
            }}
            className={
              config.editMode
                ? "cursor-move ring-1 ring-white/40 hover:ring-white/80 rounded-lg"
                : ""
            }
            onPointerDown={(e) => {
              if (!config.editMode) return;
              e.currentTarget.setPointerCapture(e.pointerId);
              dragRef.current = {
                widgetId: widget.id,
                startX: e.clientX,
                startY: e.clientY,
                origX: widget.x,
                origY: widget.y,
                lastX: widget.x,
                lastY: widget.y,
              };
            }}
          >
            <HudWidgetView
              widget={widget}
              style={scene.style}
              telemetry={telemetry}
              hwmon={hwmon}
              getSensorHistory={getHistory}
            />
          </div>
        ))}
      </div>
    </div>
  );
}
