import { useEffect, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent } from "react";

import type { DragPayload, DropHit } from "../lib/drag";
import type { Lane } from "../lib/grid";
import { columnsOf, fontScale, packGlass, themeVars, widgetMeta, type PanelLive, type PanelPage, type PanelTheme } from "../panel";
import type { CursorStatus, GrokUsage, MachineStats } from "../types";
import { Face, shownOf } from "./widget-face";

type Props = {
  page: PanelPage;
  pageIndex: number;
  pageCount: number;
  theme: PanelTheme;
  selected: number | null;
  drag: DragPayload | null;
  hover: DropHit | null;
  stats: MachineStats;
  cursor: CursorStatus | null;
  grok: GrokUsage | null;
  live: PanelLive;
  onStart: (event: ReactPointerEvent, payload: DragPayload) => void;
};

function isHot(hover: DropHit | null, row: number, lane: Lane) {
  return hover?.kind === "slot" && hover.row === row && hover.lane === lane;
}

function Zone({ slot, hot, style }: { slot: string; hot: boolean; style: CSSProperties }) {
  return <div data-slot={slot} className={hot ? "drop-zone is-hot" : "drop-zone"} style={style} />;
}

function framesOf(page: PanelPage) {
  const cells = packGlass(page.widgets);
  const frames: { y: number; h: number }[] = [];
  for (const cell of cells) {
    if (frames.some((frame) => frame.y === cell.y)) continue;
    frames.push({ y: cell.y, h: cell.h });
  }
  return { cells, frames };
}

function Zones({ frames, columns, hover }: { frames: { y: number; h: number }[]; columns: 1 | 2; hover: DropHit | null }) {
  const end = frames.length;
  const last = frames[frames.length - 1];
  const endTop = last ? Math.min(last.y + last.h + 6, 428) : 52;
  return (
    <>
      {frames.map((frame, row) =>
        columns === 1 ? (
          <Zone key={row} slot={`s:${row}:f`} hot={isHot(hover, row, "full")} style={{ left: 12, top: frame.y, width: 776, height: frame.h }} />
        ) : (
          <span key={row}>
            <Zone slot={`s:${row}:f`} hot={isHot(hover, row, "full")} style={{ left: 12, top: frame.y, width: 776, height: 22 }} />
            <Zone slot={`s:${row}:l`} hot={isHot(hover, row, "left")} style={{ left: 12, top: frame.y + 22, width: 382, height: Math.max(28, frame.h - 22) }} />
            <Zone slot={`s:${row}:r`} hot={isHot(hover, row, "right")} style={{ left: 406, top: frame.y + 22, width: 382, height: Math.max(28, frame.h - 22) }} />
          </span>
        ),
      )}
      <Zone slot={`s:${end}:f`} hot={isHot(hover, end, "full")} style={{ left: 12, top: endTop, width: 776, height: 16 }} />
      {columns === 2 && (
        <>
          <Zone slot={`s:${end}:l`} hot={isHot(hover, end, "left")} style={{ left: 12, top: endTop + 16, width: 382, height: 28 }} />
          <Zone slot={`s:${end}:r`} hot={isHot(hover, end, "right")} style={{ left: 406, top: endTop + 16, width: 382, height: 28 }} />
        </>
      )}
    </>
  );
}

export function PanelCanvas({
  page,
  pageIndex,
  pageCount,
  theme,
  selected,
  drag,
  hover,
  stats,
  cursor,
  grok,
  live,
  onStart,
}: Props) {
  const frame = useRef<HTMLDivElement>(null);
  const [now, setNow] = useState(() => new Date());
  const columns = columnsOf(page);
  const placing = drag?.type === "widget" || drag?.type === "kind";
  const { cells, frames } = framesOf(page);

  useEffect(() => {
    const node = frame.current;
    if (!node) return;
    const apply = () => {
      const width = node.clientWidth;
      if (width > 0) node.style.setProperty("--glass-zoom", String(width / 800));
    };
    apply();
    const observer = new ResizeObserver(apply);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);

  return (
    <div className="glass-slot">
      <div ref={frame} className="glass-frame">
        <div className="glass" data-columns={columns} style={themeVars(theme)}>
          <div className="flex items-center px-4 pt-3">
            <span className="truncate text-[18px]">{page.title || "страница"}</span>
            <span className="ml-4 flex gap-1.5">
              {Array.from({ length: pageCount }, (_, index) => (
                <i key={index} className={`block h-1.5 rounded-full ${index === pageIndex ? "w-4 bg-signal" : "w-2 bg-line"}`} />
              ))}
            </span>
            <span className="ml-auto font-mono text-[14px] text-muted">
              {now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit", second: "2-digit" })}
            </span>
          </div>
          {columns === 2 && <i className="glass-guide" />}
          {cells.map((cell) => {
            const widget = page.widgets[cell.index];
            if (!widget) return null;
            const shown = shownOf(widget, stats, cursor, grok, live, now);
            return (
              <button
                key={cell.index}
                type="button"
                className={cell.index === selected ? "glass-card is-picked" : "glass-card"}
                style={{ left: cell.x, top: cell.y, width: cell.w, height: cell.h }}
                onPointerDown={(event) => onStart(event, { type: "widget", index: cell.index })}
              >
                <span className="text-[13px] text-faint">{widget.kind === "text" ? "надпись" : widgetMeta(widget.kind).label.toLowerCase()}</span>
                <span className="min-h-0 flex-1">
                  <Face widget={widget} cell={cell} shown={shown} stats={stats} scale={fontScale(theme.font)} />
                </span>
              </button>
            );
          })}
          {placing && <Zones frames={frames} columns={columns} hover={hover} />}
        </div>
      </div>
    </div>
  );
}
