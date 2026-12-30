import { useMemo, useRef, useState } from "react";

import { useHwMon } from "@features/sensors/use-hwmon";
import type { Hotkeys } from "@shared/lib/hotkeys";
import type { HudWidgetKind } from "@shared/model/types";
import { HudInspector } from "./hud-inspector";
import { HudWidgetView } from "./hud-widget-view";
import {
  activeSceneOf,
  addWidgetToScene,
  createSceneInConfig,
  deleteActiveScene,
  duplicateActiveScene,
  HUD_GRID_STEP,
  importSceneJson,
  moveWidgetInScene,
  renameActiveScene,
  resizeWidgetInScene,
  snapCoord,
} from "./model";
import { useHud } from "./use-hud";

type Props = {
  hotkeys: Hotkeys;
};

export function HudScreen({ hotkeys }: Props) {
  const {
    config,
    telemetry,
    processes,
    monitors,
    saveConfig,
    setVisible,
    setEditMode,
    resetStats,
    refreshProcesses,
    elevate,
  } = useHud();
  const { snapshot: hwmon, getHistory } = useHwMon();

  const scene = activeSceneOf(config);
  const [selectedId, setSelectedId] = useState<string | null>(() => scene.widgets[0]?.id ?? null);
  const [renaming, setRenaming] = useState(false);
  const [renameDraft, setRenameDraft] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const importRef = useRef<HTMLInputElement>(null);

  const selectedWidget = useMemo(
    () => scene.widgets.find((w) => w.id === selectedId) ?? scene.widgets[0] ?? null,
    [scene.widgets, selectedId],
  );

  const canvasHeight = useMemo(() => {
    const maxBottom = scene.widgets.reduce((acc, w) => Math.max(acc, w.y + w.h), 280);
    return Math.max(360, Math.min(600, maxBottom + 72));
  }, [scene.widgets]);

  const [liveOp, setLiveOp] = useState<{
    widgetId: string;
    x: number;
    y: number;
    w: number;
    h: number;
  } | null>(null);

  const interactionRef = useRef<{
    kind: "drag" | "resize";
    widgetId: string;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
    origW: number;
    origH: number;
    lastX: number;
    lastY: number;
    lastW: number;
    lastH: number;
  } | null>(null);

  const handleCanvasPointerMove = (e: React.PointerEvent) => {
    const op = interactionRef.current;
    if (!op) return;
    const dx = e.clientX - op.startX;
    const dy = e.clientY - op.startY;
    if (op.kind === "drag") {
      const nx = snapCoord(op.origX + dx);
      const ny = snapCoord(op.origY + dy);
      if (nx === op.lastX && ny === op.lastY) return;
      op.lastX = nx;
      op.lastY = ny;
      setLiveOp({ widgetId: op.widgetId, x: nx, y: ny, w: op.origW, h: op.origH });
    } else {
      const nw = Math.max(96, snapCoord(op.origW + dx));
      const nh = Math.max(28, snapCoord(op.origH + dy));
      if (nw === op.lastW && nh === op.lastH) return;
      op.lastW = nw;
      op.lastH = nh;
      setLiveOp({ widgetId: op.widgetId, x: op.origX, y: op.origY, w: nw, h: nh });
    }
  };

  const handleCanvasPointerUp = () => {
    const op = interactionRef.current;
    interactionRef.current = null;
    setLiveOp(null);
    if (!op) return;
    if (op.kind === "drag") {
      if (op.lastX !== op.origX || op.lastY !== op.origY) {
        void saveConfig(moveWidgetInScene(config, op.widgetId, op.lastX, op.lastY, true));
      }
    } else if (op.lastW !== op.origW || op.lastH !== op.origH) {
      void saveConfig(resizeWidgetInScene(config, op.widgetId, op.lastW, op.lastH, true));
    }
  };

  const handleAddWidget = (kind: HudWidgetKind) => {
    const { config: next, widgetId } = addWidgetToScene(config, kind);
    setSelectedId(widgetId);
    void saveConfig(next);
  };

  const handleExportScene = () => {
    const blob = new Blob([JSON.stringify(scene, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${scene.name.replace(/[^a-zа-я0-9_-]+/gi, "_") || "hud-scene"}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const handleImportFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const text = await file.text();
      const next = importSceneJson(config, text);
      void saveConfig(next);
      setNotice("Сцена импортирована");
      window.setTimeout(() => setNotice(null), 2500);
    } catch (err) {
      setNotice(err instanceof Error ? err.message : "Ошибка импорта JSON");
    }
  };

  const etwBadge =
    telemetry.etwStatus === "running"
      ? { text: "ETW активен", cls: "text-emerald-400 border-emerald-400/25 bg-emerald-400/10" }
      : telemetry.etwStatus === "access_denied"
        ? { text: "ETW: нужны права", cls: "text-mid border-mid/30 bg-mid/10" }
        : telemetry.etwStatus === "error"
          ? { text: "ETW ошибка", cls: "text-warn border-warn/30 bg-warn/10" }
          : { text: "ETW остановлен", cls: "text-faint border-line bg-panel" };

  return (
    <div className="flex h-full flex-col gap-2.5 overflow-y-auto pr-0.5">
      {/* Верхняя панель управления оверлеем */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-line bg-surface px-3 py-2">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void setVisible(!config.visible)}
            className={`inline-grid shrink-0 whitespace-nowrap rounded-lg border px-2.5 py-1 text-[12px] font-medium transition-colors ${
              config.visible
                ? "border-transparent bg-signal text-panel"
                : "border-line bg-panel text-ink hover:bg-[var(--color-hover)]"
            }`}
          >
            <span className={`col-start-1 row-start-1 ${config.visible ? "invisible" : ""}`}>
              Показать оверлей
            </span>
            <span className={`col-start-1 row-start-1 ${config.visible ? "" : "invisible"}`}>
              Оверлей включён
            </span>
          </button>
          <button
            type="button"
            onClick={() => void setEditMode(!config.editMode)}
            className={`inline-grid shrink-0 whitespace-nowrap rounded-lg border px-2.5 py-1 text-[11px] transition-colors ${
              config.editMode
                ? "border-mid/50 bg-mid/15 text-mid"
                : "border-line bg-panel text-muted hover:text-ink"
            }`}
          >
            <span className={`col-start-1 row-start-1 ${config.editMode ? "invisible" : ""}`}>
              Двигать на экране
            </span>
            <span className={`col-start-1 row-start-1 ${config.editMode ? "" : "invisible"}`}>
              Зафиксировать
            </span>
          </button>
        </div>

        <div className="flex items-center gap-2">
          <span className={`rounded-md border px-2 py-0.5 font-mono text-[10px] ${etwBadge.cls}`}>
            {etwBadge.text}
          </span>
          {telemetry.fps > 0 && (
            <span className="font-mono text-[11px] tabular-nums text-ink">
              {Math.round(telemetry.fps)} FPS
            </span>
          )}
        </div>
      </div>

      {/* Предупреждение о правах для ETW (без падения — датчики hwmon продолжают работать) */}
      {telemetry.etwStatus === "access_denied" && (
        <div className="flex items-center justify-between gap-2 rounded-xl border border-mid/30 bg-mid/10 px-3 py-2 text-[11px] text-ink">
          <span className="leading-snug text-muted">
            {telemetry.etwError ??
              "Для захвата FPS игр через Windows ETW нужны права администратора. Датчики hwmon работают."}
          </span>
          <button
            type="button"
            onClick={() => {
              void elevate().catch((err: unknown) => {
                setNotice(err instanceof Error ? err.message : "Запуск UAC отменён");
              });
            }}
            className="shrink-0 rounded-lg bg-mid px-2.5 py-1 text-[11px] font-semibold text-black hover:opacity-90"
          >
            Повысить права
          </button>
        </div>
      )}

      {notice && (
        <div className="rounded-lg border border-line bg-raised px-2.5 py-1.5 text-[11px] text-muted">
          {notice}
        </div>
      )}

      {/* Панель сцен */}
      <div className="flex flex-wrap items-center gap-1.5 rounded-xl border border-line bg-surface px-2.5 py-2 text-[11px]">
        {renaming ? (
          <div className="flex flex-1 items-center gap-1.5">
            <input
              autoFocus
              className="flex-1 rounded-lg border border-line bg-panel px-2 py-1 text-ink outline-none"
              value={renameDraft}
              onChange={(e) => setRenameDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  void saveConfig(renameActiveScene(config, renameDraft));
                  setRenaming(false);
                } else if (e.key === "Escape") {
                  setRenaming(false);
                }
              }}
            />
            <button
              type="button"
              onClick={() => {
                void saveConfig(renameActiveScene(config, renameDraft));
                setRenaming(false);
              }}
              className="rounded-lg bg-[var(--color-hover-strong)] px-2 py-1 text-ink"
            >
              OK
            </button>
          </div>
        ) : (
          <select
            aria-label="Сцена оверлея"
            className="min-w-[150px] flex-1 rounded-lg border border-line bg-panel px-2 py-1 text-[12px] text-ink outline-none"
            value={scene.id}
            onChange={(e) => {
              const nextId = e.target.value;
              const target = config.scenes.find((s) => s.id === nextId);
              setSelectedId(target?.widgets[0]?.id ?? null);
              void saveConfig({ ...config, activeSceneId: nextId });
            }}
          >
            {config.scenes.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        )}

        <button
          type="button"
          onClick={() => {
            const next = createSceneInConfig(config, `Сцена ${config.scenes.length + 1}`);
            setSelectedId(next.scenes[next.scenes.length - 1]?.widgets[0]?.id ?? null);
            void saveConfig(next);
          }}
          className="rounded-lg border border-line bg-panel px-2 py-1 text-ink hover:bg-[var(--color-hover)]"
          title="Создать новую сцену"
        >
          + Сцена
        </button>
        <button
          type="button"
          onClick={() => void saveConfig(duplicateActiveScene(config))}
          className="rounded-lg border border-line bg-panel px-2 py-1 text-muted hover:text-ink"
          title="Дублировать сцену"
        >
          Копия
        </button>
        <button
          type="button"
          onClick={() => {
            setRenameDraft(scene.name);
            setRenaming(true);
          }}
          className="rounded-lg border border-line bg-panel px-2 py-1 text-muted hover:text-ink"
          title="Переименовать"
        >
          Имя
        </button>
        {config.scenes.length > 1 && (
          <button
            type="button"
            onClick={() => void saveConfig(deleteActiveScene(config))}
            className="rounded-lg border border-line bg-panel px-2 py-1 text-muted hover:text-warn"
            title="Удалить сцену"
          >
            Удалить
          </button>
        )}
        <button
          type="button"
          onClick={handleExportScene}
          className="rounded-lg border border-line bg-panel px-2 py-1 text-muted hover:text-ink"
          title="Экспорт сцены в JSON"
        >
          Экспорт
        </button>
        <button
          type="button"
          onClick={() => importRef.current?.click()}
          className="rounded-lg border border-line bg-panel px-2 py-1 text-muted hover:text-ink"
          title="Импорт сцены из JSON"
        >
          Импорт
        </button>
        <input
          ref={importRef}
          type="file"
          accept=".json,application/json"
          className="hidden"
          onChange={(e) => void handleImportFile(e)}
        />
      </div>

      {/* Панель добавления виджетов */}
      <div className="flex items-center justify-between gap-2 px-0.5 text-[11px]">
        <span className="text-muted">Живой холст (шаг сетки {HUD_GRID_STEP}px)</span>
        <div className="flex flex-wrap gap-1">
          {(
            [
              ["fps", "+ FPS"],
              ["hardware", "+ Датчики"],
              ["graph", "+ График"],
              ["system", "+ Сессия"],
            ] as const
          ).map(([kind, label]) => (
            <button
              key={kind}
              type="button"
              onClick={() => handleAddWidget(kind)}
              className="rounded-md border border-line bg-surface px-2 py-0.5 text-[11px] text-ink hover:bg-[var(--color-hover)]"
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {/* WYSIWYG-холст с сеткой и живыми цифрами */}
      <div
        className="relative w-full shrink-0 overflow-auto rounded-xl border border-line select-none"
        style={{
          height: `${canvasHeight}px`,
          minHeight: "360px",
          backgroundColor: "#0a0a0d",
          backgroundImage:
            "radial-gradient(rgba(255,255,255,0.09) 1px, transparent 0), linear-gradient(135deg, rgba(35,45,65,0.35), rgba(15,15,20,0.9))",
          backgroundSize: `${HUD_GRID_STEP * 2}px ${HUD_GRID_STEP * 2}px, 100% 100%`,
        }}
        onPointerMove={handleCanvasPointerMove}
        onPointerUp={handleCanvasPointerUp}
        onPointerCancel={handleCanvasPointerUp}
      >
        <div className="relative min-w-[680px] min-h-full p-3">
          {scene.widgets.map((rawWidget) => {
            const widget =
              liveOp && liveOp.widgetId === rawWidget.id
                ? { ...rawWidget, x: liveOp.x, y: liveOp.y, w: liveOp.w, h: liveOp.h }
                : rawWidget;
            const isSelected = selectedWidget?.id === widget.id;
            return (
              <div
                key={widget.id}
                style={{
                  position: "absolute",
                  left: `${widget.x + 12}px`,
                  top: `${widget.y + 12}px`,
                  width: `${widget.w}px`,
                  height: `${widget.h}px`,
                }}
                className={`group cursor-move rounded-lg transition-shadow ${
                  isSelected
                    ? "ring-2 ring-signal/80 shadow-lg"
                    : "hover:ring-1 hover:ring-white/35"
                }`}
                onPointerDown={(e) => {
                  if ((e.target as HTMLElement).dataset.resizeHandle === "1") return;
                  setSelectedId(widget.id);
                  e.currentTarget.setPointerCapture(e.pointerId);
                  interactionRef.current = {
                    kind: "drag",
                    widgetId: widget.id,
                    startX: e.clientX,
                    startY: e.clientY,
                    origX: widget.x,
                    origY: widget.y,
                    origW: widget.w,
                    origH: widget.h,
                    lastX: widget.x,
                    lastY: widget.y,
                    lastW: widget.w,
                    lastH: widget.h,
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
                {/* Ручка изменения размера в правом нижнем углу */}
                <div
                  data-resize-handle="1"
                  title="Изменить размер"
                  onPointerDown={(e) => {
                    e.stopPropagation();
                    setSelectedId(widget.id);
                    e.currentTarget.setPointerCapture(e.pointerId);
                    interactionRef.current = {
                      kind: "resize",
                      widgetId: widget.id,
                      startX: e.clientX,
                      startY: e.clientY,
                      origX: widget.x,
                      origY: widget.y,
                      origW: widget.w,
                      origH: widget.h,
                      lastX: widget.x,
                      lastY: widget.y,
                      lastW: widget.w,
                      lastH: widget.h,
                    };
                  }}
                  className="absolute right-0.5 bottom-0.5 h-3 w-3 cursor-nwse-resize rounded-sm bg-white/20 opacity-0 transition-opacity group-hover:opacity-100"
                />
              </div>
            );
          })}
        </div>
      </div>

      {/* Инспектор свойств */}
      <HudInspector
        config={config}
        scene={scene}
        selectedWidget={selectedWidget}
        telemetry={telemetry}
        hwmon={hwmon}
        processes={processes}
        monitors={monitors}
        hotkeys={hotkeys}
        onSaveConfig={(next) => void saveConfig(next)}
        onRefreshProcesses={() => void refreshProcesses()}
        onResetStats={() => void resetStats()}
      />
    </div>
  );
}
