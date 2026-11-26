import { useEffect, useRef, useState } from "react";

import { api, desktop } from "../api";
import { defaultLayout, widgetMeta, withTheme, type PanelLayout, type PanelLive, type ProfileIndex } from "../panel";
import type { CursorStatus, GrokUsage, MachineStats } from "../types";
import { usePointerDrag, type DragPayload } from "../lib/drag";
import { addPage, applyDrop, removePage, removeWidget, type EditResult } from "../lib/layout-edit";
import { PanelCanvas } from "./panel-canvas";
import { PanelInspector } from "./panel-inspector";
import { PanelPalette } from "./panel-palette";

const emptyLive: PanelLive = {
  temp: null,
  condition: "",
  place: "",
  humidity: null,
  feels: null,
  wind: null,
  prayer: "",
  printPct: null,
  printLeft: null,
  printName: "",
  printState: "off",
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
  const [profiles, setProfiles] = useState<ProfileIndex>({ active: "", items: [] });
  const [profileName, setProfileName] = useState("");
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
    void api.panelProfiles().then(setProfiles).catch(() => undefined);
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
    const timer = window.setInterval(pull, 2500);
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

  const applyRemote = (next: PanelLayout) => {
    touched.current = false;
    setLayout(withTheme(next));
    setPage(0);
    setSelected(0);
    void api.panelGotoPage(0);
  };

  const useProfile = (id: string) => {
    void api
      .panelProfileUse(id)
      .then((next) => {
        applyRemote(next);
        setProfiles((current) => ({ ...current, active: id }));
        setNote("профиль на панели");
      })
      .catch((reason: unknown) => setNote(reason instanceof Error ? reason.message : "Профиль не открылся"));
  };

  const createProfile = () => {
    const name = profileName.trim();
    void api
      .panelProfileCreate(name, layout)
      .then((bundle) => {
        touched.current = false;
        setProfiles({ active: bundle.active, items: bundle.items });
        setLayout(withTheme(bundle.layout));
        setProfileName("");
        setNote("профиль создан");
      })
      .catch((reason: unknown) => setNote(reason instanceof Error ? reason.message : "Профиль не создался"));
  };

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
          <p className="text-[13px] text-muted">Превью платы · сетка 4×N · 800×480</p>
          <div className="flex min-w-0 items-center gap-3">
            <p className="truncate text-[12px] text-muted">{note || link}</p>
            <button type="button" className="quiet shrink-0" onClick={() => void api.closePanelStudio()}>
              закрыть
            </button>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-1">
          <span className="px-1 text-[12px] text-faint">Профиль</span>
          {profiles.items.map((item) => (
            <button
              key={item.id}
              type="button"
              className="chip"
              aria-selected={item.id === profiles.active}
              onClick={() => useProfile(item.id)}
            >
              {item.name}
            </button>
          ))}
          <input
            className="profile-name"
            value={profileName}
            placeholder="новый профиль"
            onChange={(event) => setProfileName(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") createProfile();
            }}
          />
          <button type="button" className="chip" onClick={createProfile}>
            создать
          </button>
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
              onClick={() => {
                setPage(index);
                void api.panelGotoPage(index);
              }}
            >
              {item.title || "страница"}
            </button>
          ))}
          <button type="button" className="chip chip-add" title="Добавить страницу" onClick={() => take(addPage(layout))}>
            новая
          </button>
        </div>
        {current && (
          <PanelCanvas
            page={current}
            pageIndex={Math.min(page, layout.pages.length - 1)}
            pageCount={layout.pages.length}
            theme={layout.theme}
            chrome={layout.chrome}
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
          Перетащите плитку на ячейку сетки · углы выбранной плитки — resize · занятые ячейки подсвечиваются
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
  if (drag.type === "resize") return "размер";
  const widget = layout.pages[page]?.widgets[drag.index];
  return widget ? widgetMeta(widget.kind).label : "виджет";
}

function BoardShot({ live }: { live: PanelLive }) {
  const age = live.frameAgeMs != null ? Math.max(0, Math.round((Date.now() - live.frameAgeMs) / 1000)) : null;
  const label = live.frameErr
    ? live.frameErr
    : live.frameJpeg
      ? `кадр с платы${age != null ? ` · ${age} с` : ""}`
      : "ждём кадр с платы…";

  return (
    <div className="board-shot">
      <div className="flex items-center justify-between gap-2">
        <p className="text-[13px] text-muted">Кадр с платы</p>
        <p className="truncate text-[12px] text-muted">{label}</p>
      </div>
      <div className="board-shot-frame">
        {live.frameJpeg ? (
          <img src={live.frameJpeg} alt="кадр с платы" draggable={false} />
        ) : (
          <span className="board-shot-empty">ждём кадр с платы…</span>
        )}
      </div>
    </div>
  );
}
