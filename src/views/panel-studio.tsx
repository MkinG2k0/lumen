import { useEffect, useRef, useState } from "react";

import { api, desktop } from "../api";
import { columnsOf, defaultLayout, widgetMeta, withTheme, type PanelLayout, type PanelLive } from "../panel";
import type { CursorStatus, GrokUsage, MachineStats } from "../types";
import { usePointerDrag, type DragPayload } from "../lib/drag";
import { addPage, applyDrop, removePage, removeWidget, setColumns, type EditResult } from "../lib/layout-edit";
import { PanelCanvas } from "./panel-canvas";
import { PanelInspector } from "./panel-inspector";
import { PanelPalette } from "./panel-palette";

const emptyLive: PanelLive = {
  temp: null,
  condition: "",
  place: "",
  humidity: null,
  diskUsed: 0,
  diskTotal: 0,
  host: "",
  linked: false,
};

type Props = {
  stats: MachineStats;
  cursor: CursorStatus | null;
  grok: GrokUsage | null;
};

export function PanelStudio({ stats, cursor, grok }: Props) {
  const [layout, setLayout] = useState<PanelLayout>(defaultLayout);
  const [page, setPage] = useState(0);
  const [selected, setSelected] = useState<number | null>(0);
  const [live, setLive] = useState<PanelLive>(emptyLive);
  const [ready, setReady] = useState(false);
  const [note, setNote] = useState("");
  const touched = useRef(false);

  useEffect(() => {
    if (!desktop()) {
      setReady(true);
      return;
    }
    void api
      .panelLayout()
      .then((next) => {
        setLayout(withTheme(next));
        setReady(true);
      })
      .catch(() => setReady(true));
  }, []);

  useEffect(() => {
    if (!ready || !desktop() || !touched.current) return;
    const timer = window.setTimeout(() => {
      void api
        .panelSave(layout)
        .then(() => setNote("на панели"))
        .catch((reason: unknown) => setNote(reason instanceof Error ? reason.message : "Не сохранилось"));
    }, 400);
    return () => window.clearTimeout(timer);
  }, [layout, ready]);

  useEffect(() => {
    const pull = () => {
      void api.panelLive().then(setLive).catch(() => undefined);
    };
    pull();
    if (!desktop()) return;
    const timer = window.setInterval(pull, 1500);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (!desktop()) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      void api.closePanelStudio();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const commit = (next: PanelLayout) => {
    touched.current = true;
    setLayout(next);
  };

  const take = (result: EditResult | null) => {
    if (!result) return;
    if (result.layout !== layout) commit(result.layout);
    setPage(result.page);
    setSelected(result.selected);
    if (result.note) setNote(result.note);
  };

  const { drag, hover, point, start } = usePointerDrag((payload, hit) => {
    if (!hit) return;
    take(applyDrop(layout, page, payload, hit));
  });

  const current = layout.pages[page] ?? layout.pages[0];
  const link = live.linked ? "Плата на связи" : "Плата не на USB";
  const ghost = drag ? ghostLabel(layout, page, drag) : "";

  return (
    <div className={drag ? "studio is-dragging" : "studio"}>
      <PanelPalette theme={layout.theme} stats={stats} cursor={cursor} grok={grok} live={live} onStart={start} />
      <section className="studio-stage">
        <div className="flex items-center justify-between gap-3">
          <p className="text-[12px] text-faint">Стекло 800×480</p>
          <div className="seg">
            <button
              type="button"
              aria-pressed={current ? columnsOf(current) === 1 : false}
              onClick={() => {
                if (current && columnsOf(current) !== 1) commit(setColumns(layout, page, 1));
              }}
            >
              1 колонка
            </button>
            <button
              type="button"
              aria-pressed={current ? columnsOf(current) === 2 : false}
              onClick={() => {
                if (current && columnsOf(current) !== 2) commit(setColumns(layout, page, 2));
              }}
            >
              2 колонки
            </button>
          </div>
          <div className="flex min-w-0 items-center gap-3">
            <p className="truncate text-[12px] text-muted">{note || link}</p>
            <button type="button" className="quiet shrink-0" onClick={() => void api.closePanelStudio()}>
              закрыть
            </button>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-1">
          {layout.pages.map((item, index) => (
            <button
              key={index}
              type="button"
              className="chip"
              data-slot={`p:${index}`}
              aria-selected={index === page}
              onPointerDown={(event) => start(event, { type: "page", index })}
            >
              {item.title || "страница"}
            </button>
          ))}
          <button type="button" className="chip" disabled={layout.pages.length >= 6} onClick={() => take(addPage(layout))}>
            новая
          </button>
        </div>
        {current && (
          <PanelCanvas
            page={current}
            pageIndex={Math.min(page, layout.pages.length - 1)}
            pageCount={layout.pages.length}
            theme={layout.theme}
            selected={selected}
            drag={drag}
            hover={hover}
            stats={stats}
            cursor={cursor}
            grok={grok}
            live={live}
            onStart={start}
          />
        )}
        <BoardShot live={live} />
        <p className="text-[12px] leading-relaxed text-faint">
          Тяните виджет на левую или правую половину. Верхняя полоса ряда ставит его на всю ширину. На плате левая половина стекла листает назад, правая — вперёд.
        </p>
      </section>
      <PanelInspector
        layout={layout}
        page={page}
        selected={selected}
        onLayout={commit}
        onRemovePage={() => take(removePage(layout, page))}
        onRemoveWidget={() => {
          if (selected == null) return;
          take(removeWidget(layout, page, selected));
        }}
      />
      {drag && (
        <div className="drag-ghost" style={{ left: point.x, top: point.y }}>
          {ghost}
        </div>
      )}
    </div>
  );
}

function ghostLabel(layout: PanelLayout, page: number, drag: DragPayload) {
  if (drag.type === "page") return layout.pages[drag.index]?.title || "страница";
  if (drag.type === "kind") return widgetMeta(drag.kind).label;
  const widget = layout.pages[page]?.widgets[drag.index];
  return widget ? widgetMeta(widget.kind).label : "виджет";
}

function BoardShot({ live }: { live: PanelLive }) {
  const age =
    live.frameAgeMs != null ? Math.max(0, Math.round((Date.now() - live.frameAgeMs) / 1000)) : null;
  const label = !live.linked
    ? "плата не на USB"
    : live.frameErr
      ? live.frameErr
      : live.frameJpeg
        ? `кадр с платы${age != null ? ` · ${age} с назад` : ""}${live.frameW && live.frameH ? ` · ${live.frameW}×${live.frameH}` : ""}`
        : "ждём первый кадр с платы…";
  return (
    <div className="board-shot">
      <div className="flex items-center justify-between gap-2">
        <p className="text-[12px] text-faint">Реальный экран</p>
        <p className="truncate text-[12px] text-muted">{label}</p>
      </div>
      <div className="board-shot-frame">
        {live.frameJpeg ? (
          <img src={live.frameJpeg} alt="кадр с платы" draggable={false} />
        ) : (
          <span className="board-shot-empty">{live.linked ? "снимок идёт по UART…" : "подключите плату"}</span>
        )}
      </div>
    </div>
  );
}
