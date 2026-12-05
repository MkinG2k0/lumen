import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
  type ReactElement,
} from "react";

import {
  GRID_CELL_W,
  GRID_COLS,
  GRID_GAP,
  GRID_X,
  defaultOpts,
  defaultSize,
  digitFaceCss,
  fitsOnGrid,
  gridMetrics,
  normalizeRect,
  packGlass,
  pageMaxRow,
  rectPixels,
  resolvedFont,
  themeVars,
  type PanelChrome,
  type PanelLive,
  type PanelPage,
  type PanelTheme,
  type PanelWidget,
} from "@entities/panel";
import type { DragPayload, DropHit } from "@shared/lib/drag";
import type { CursorStatus, GrokUsage, MachineStats } from "@shared/model/types";
import { Face, shownOf } from "./widget-face";

type Props = {
  page: PanelPage;
  pageIndex: number;
  pageCount: number;
  theme: PanelTheme;
  chrome: PanelChrome;
  selected: number | null;
  drag: DragPayload | null;
  hover: DropHit | null;
  stats: MachineStats;
  cursor: CursorStatus | null;
  grok: GrokUsage | null;
  live: PanelLive;
  onStart: (event: ReactPointerEvent, payload: DragPayload) => void;
};

function footprintOf(
  page: PanelPage,
  drag: DragPayload | null,
): { w: number; h: number; ignore: number } {
  if (!drag) return { w: 1, h: 1, ignore: -1 };
  if (drag.type === "kind") {
    const size = defaultSize(drag.kind);
    return { w: size.w, h: size.h, ignore: -1 };
  }
  if (drag.type === "widget" || drag.type === "resize") {
    const widget = page.widgets[drag.index];
    return { w: widget?.w ?? 1, h: widget?.h ?? 1, ignore: drag.index };
  }
  return { w: 1, h: 1, ignore: -1 };
}

function resizeFootprint(
  page: PanelPage,
  drag: DragPayload,
  hover: DropHit | null,
): { col: number; row: number; w: number; h: number } | null {
  if (drag.type !== "resize") return null;
  const widget = page.widgets[drag.index];
  if (!widget) return null;
  if (hover?.kind !== "resize" && hover?.kind !== "cell") {
    return { col: widget.col, row: widget.row, w: widget.w, h: widget.h };
  }
  const col = hover.kind === "resize" || hover.kind === "cell" ? hover.col : widget.col;
  const row = hover.kind === "resize" || hover.kind === "cell" ? hover.row : widget.row;
  let w = widget.w;
  let h = widget.h;
  if (drag.edge === "e" || drag.edge === "se") w = Math.max(1, col - widget.col + 1);
  if (drag.edge === "s" || drag.edge === "se") h = Math.max(1, row - widget.row + 1);
  const rect = normalizeRect(widget.col, widget.row, w, h);
  return { col: rect.col, row: rect.row, w: rect.w, h: rect.h };
}

function GridOverlay({
  header,
  maxRow,
  hover,
  drag,
  page,
}: {
  header: boolean;
  maxRow: number;
  hover: DropHit | null;
  drag: DragPayload | null;
  page: PanelPage;
}) {
  const metrics = gridMetrics(header, maxRow);
  const gap = GRID_GAP;
  const cells: ReactElement[] = [];
  for (let row = 0; row < metrics.maxRow; row += 1) {
    for (let col = 0; col < GRID_COLS; col += 1) {
      cells.push(
        <div
          key={`${col}:${row}`}
          className="pointer-events-none absolute z-[2] rounded-[10px] border border-dashed border-[color-mix(in_srgb,var(--color-line)_70%,transparent)]"
          style={{
            left: GRID_X + col * (GRID_CELL_W + gap),
            top: metrics.rowY[row],
            width: GRID_CELL_W,
            height: metrics.rowH[row],
          }}
        />,
      );
    }
  }

  let preview: CSSProperties | null = null;
  let blocked = false;
  if (drag && hover && (hover.kind === "cell" || hover.kind === "resize")) {
    const resized = resizeFootprint(page, drag, hover);
    if (resized) {
      const box = rectPixels(resized.col, resized.row, resized.w, resized.h, metrics);
      preview = { left: box.x, top: box.y, width: box.w, height: box.h };
      const candidate: PanelWidget = {
        kind:
          page.widgets[drag.type === "resize" || drag.type === "widget" ? drag.index : 0]?.kind ??
          "text",
        col: resized.col,
        row: resized.row,
        w: resized.w,
        h: resized.h,
        label: "",
        opts: page.widgets[0]?.opts ?? defaultOpts("text"),
      };
      const ignore = drag.type === "resize" || drag.type === "widget" ? drag.index : -1;
      blocked = !fitsOnGrid(page.widgets, candidate, ignore);
    } else if (hover.kind === "cell") {
      const foot = footprintOf(page, drag);
      const rect = normalizeRect(hover.col, hover.row, foot.w, foot.h);
      const box = rectPixels(rect.col, rect.row, rect.w, rect.h, metrics);
      preview = { left: box.x, top: box.y, width: box.w, height: box.h };
      const candidate: PanelWidget = {
        kind:
          drag.type === "kind"
            ? drag.kind
            : page.widgets[drag.type === "widget" ? drag.index : 0]?.kind ?? "text",
        ...rect,
        label: "",
        opts: defaultOpts(drag.type === "kind" ? drag.kind : "text"),
      };
      blocked = !fitsOnGrid(page.widgets, candidate, foot.ignore);
    }
  }

  return (
    <>
      {cells}
      {preview ? (
        <div
          className={
            blocked
              ? "pointer-events-none absolute z-[3] rounded-[14px] bg-[color-mix(in_srgb,#c45c5c_22%,transparent)] shadow-[inset_0_0_0_2px_color-mix(in_srgb,#c45c5c_80%,var(--color-ink))]"
              : "pointer-events-none absolute z-[3] rounded-[14px] bg-[color-mix(in_srgb,var(--color-signal)_18%,transparent)] shadow-[inset_0_0_0_2px_var(--color-signal)]"
          }
          style={preview}
        />
      ) : null}
    </>
  );
}

export function PanelCanvas({
  page,
  pageIndex,
  pageCount,
  theme,
  chrome,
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
  const placing = drag?.type === "widget" || drag?.type === "kind" || drag?.type === "resize";
  const headerOn = chrome.header;
  const cells = packGlass(page.widgets, headerOn);
  const maxRow = Math.max(
    pageMaxRow(page.widgets),
    placing ? Math.min(6, pageMaxRow(page.widgets) + 1) : 1,
  );

  useEffect(() => {
    const node = frame.current;
    const slot = node?.parentElement;
    if (!node || !slot) return;
    const apply = () => {
      const zoom = Math.min(slot.clientWidth / 800, slot.clientHeight / 480);
      if (zoom > 0) node.style.setProperty("--glass-zoom", String(Math.max(0.45, zoom)));
    };
    apply();
    const observer = new ResizeObserver(apply);
    observer.observe(slot);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const id = window.setInterval(() => {
      setNow((prev) => {
        const next = new Date();
        return prev.getMinutes() === next.getMinutes() && prev.getSeconds() === next.getSeconds()
          ? prev
          : next;
      });
    }, 1000);
    return () => window.clearInterval(id);
  }, []);

  return (
    <div className="flex min-h-0 min-w-0 flex-1 basis-0 items-center justify-center overflow-hidden">
      <div ref={frame} className="relative shrink-0 overflow-hidden leading-none">
        <div
          className="glass"
          data-header={headerOn ? "1" : "0"}
          data-rows={String(maxRow)}
          style={themeVars(theme)}
        >
          {headerOn && (
            <div className="flex items-center px-4 pt-3">
              {chrome.title ? (
                <span className="truncate text-[18px]">{page.title || "страница"}</span>
              ) : (
                <span />
              )}
              {chrome.dots ? (
                <span className="ml-4 flex gap-1.5">
                  {Array.from({ length: pageCount }, (_, index) => (
                    <i
                      key={index}
                      className={`block h-1.5 rounded-full ${index === pageIndex ? "w-4 bg-signal" : "w-2 bg-line"}`}
                    />
                  ))}
                </span>
              ) : null}
              {chrome.clock ? (
                <span className="ml-auto font-mono text-[14px] text-muted">
                  {now.toLocaleTimeString("ru-RU", {
                    hour: "2-digit",
                    minute: "2-digit",
                    second: "2-digit",
                  })}
                </span>
              ) : null}
            </div>
          )}
          {cells.map((cell) => {
            const widget = page.widgets[cell.index];
            if (!widget) return null;
            const shown = shownOf(widget, stats, cursor, grok, live, now);
            const showLabel = widget.opts?.showLabel !== false && widget.kind !== "text";
            const picked = cell.index === selected;
            return (
              <button
                key={cell.index}
                type="button"
                className={[
                  "absolute flex min-w-0 flex-col overflow-hidden rounded-2xl border border-line bg-panel text-left",
                  showLabel ? "px-3.5 py-2.5" : "p-3.5",
                  picked ? "shadow-[inset_0_0_0_2px_var(--color-signal)]" : "",
                  drag ? "pointer-events-none cursor-grabbing" : "cursor-grab",
                ]
                  .filter(Boolean)
                  .join(" ")}
                style={{ left: cell.x, top: cell.y, width: cell.w, height: cell.h }}
                onPointerDown={(event) => onStart(event, { type: "widget", index: cell.index })}
              >
                <Face
                  widget={widget}
                  cell={cell}
                  shown={shown}
                  stats={stats}
                  digitFont={digitFaceCss(resolvedFont(theme.font, widget.opts.font))}
                  showLabel={showLabel}
                />
                {picked ? (
                  <>
                    <i
                      className="pointer-events-auto absolute top-[20%] -right-[3px] z-[4] h-[60%] w-1.5 cursor-ew-resize rounded-full bg-signal"
                      onPointerDown={(event) => {
                        event.stopPropagation();
                        onStart(event, { type: "resize", index: cell.index, edge: "e" });
                      }}
                    />
                    <i
                      className="pointer-events-auto absolute -bottom-[3px] left-[20%] z-[4] h-1.5 w-[60%] cursor-ns-resize rounded-full bg-signal"
                      onPointerDown={(event) => {
                        event.stopPropagation();
                        onStart(event, { type: "resize", index: cell.index, edge: "s" });
                      }}
                    />
                    <i
                      className="pointer-events-auto absolute -right-1 -bottom-1 z-[4] size-3 cursor-nwse-resize rounded-[3px] bg-signal"
                      onPointerDown={(event) => {
                        event.stopPropagation();
                        onStart(event, { type: "resize", index: cell.index, edge: "se" });
                      }}
                    />
                  </>
                ) : null}
              </button>
            );
          })}
          {placing && (
            <GridOverlay
              header={headerOn}
              maxRow={maxRow}
              hover={hover}
              drag={drag}
              page={page}
            />
          )}
        </div>
      </div>
    </div>
  );
}
