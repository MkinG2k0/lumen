import { useEffect, useRef, useState } from "react";

import {
  defaultLayout,
  widgetMeta,
  withTheme,
  type PanelLayout,
  type PanelLive,
  type ProfileIndex,
} from "@entities/panel";
import { api, desktop } from "@shared/api";
import { usePointerDrag, type DragPayload } from "@shared/lib/drag";
import {
  addPage,
  applyDrop,
  removePage,
  removeWidget,
  type EditResult,
} from "@shared/lib/layout-edit";
import { ReloadButton } from "@shared/ui";
import { PanelCanvas } from "./canvas";
import { PanelInspector } from "./inspector";
import { usePanelMetrics } from "./metrics";
import { PanelPalette } from "./palette";

const emptyLive: PanelLive = {
  temp: null,
  condition: "",
  place: "",
  humidity: null,
  feels: null,
  wind: null,
  uv: null,
  devices: [],
  prayer: "",
  printPct: null,
  printLeft: null,
  printName: "",
  printState: "off",
  printNozzle: null,
  printBed: null,
  printError: false,
  diskUsed: 0,
  diskTotal: 0,
  host: "",
  linked: false,
};

export function PanelStudio() {
  const { stats, cursor, grok } = usePanelMetrics();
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
        .catch((reason: unknown) =>
          setNote(reason instanceof Error ? reason.message : "Не сохранилось"),
        );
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
      .catch((reason: unknown) =>
        setNote(reason instanceof Error ? reason.message : "Профиль не открылся"),
      );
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
      .catch((reason: unknown) =>
        setNote(reason instanceof Error ? reason.message : "Профиль не создался"),
      );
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
    <div
      className={`group grid h-full min-h-0 grid-cols-[minmax(280px,320px)_minmax(0,1fr)_minmax(280px,320px)] bg-panel text-[14px] text-ink${drag ? " select-none" : ""}`}
      data-dragging={drag ? "" : undefined}
    >
      <PanelPalette
        theme={layout.theme}
        stats={stats}
        cursor={cursor}
        grok={grok}
        live={live}
        onStart={start}
      />
      <section className="flex h-full min-h-0 min-w-0 flex-col gap-3 px-[18px] pt-4 pb-3.5">
        <div className="flex items-center justify-between gap-3">
          <p className="text-[13px] text-muted">Превью платы · сетка 4×N · 800×480</p>
          <div className="flex min-w-0 items-center gap-3">
            <p className="truncate text-[12px] text-muted">{note || link}</p>
            <ReloadButton />
            <button
              type="button"
              className="border-0 bg-transparent p-0 text-[12px] text-muted transition-colors duration-150 hover:text-ink shrink-0"
              onClick={() => void api.closePanelStudio()}
            >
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
              className="group-data-[dragging]:cursor-grabbing max-w-[200px] cursor-grab truncate rounded-full border-0 bg-transparent px-3 py-[7px] text-[13px] text-muted hover:bg-white/[0.06] hover:text-ink aria-selected:bg-white/[0.06] aria-selected:text-ink"
              aria-selected={item.id === profiles.active}
              onClick={() => useProfile(item.id)}
            >
              {item.name}
            </button>
          ))}
          <input
            className="w-[148px] rounded-full border border-line bg-transparent px-3 py-1.5 text-[12px] text-ink outline-none focus:border-[color-mix(in_srgb,var(--color-ink)_28%,var(--color-line))]"
            value={profileName}
            placeholder="новый профиль"
            onChange={(event) => setProfileName(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") createProfile();
            }}
          />
          <button
            type="button"
            className="group-data-[dragging]:cursor-grabbing max-w-[200px] cursor-grab truncate rounded-full border-0 bg-transparent px-3 py-[7px] text-[13px] text-muted hover:bg-white/[0.06] hover:text-ink aria-selected:bg-white/[0.06] aria-selected:text-ink"
            onClick={createProfile}
          >
            создать
          </button>
        </div>
        <div className="flex flex-wrap items-center gap-1">
          {layout.pages.map((item, index) => (
            <button
              key={index}
              type="button"
              className="group-data-[dragging]:cursor-grabbing max-w-[200px] cursor-grab truncate rounded-full border-0 bg-transparent px-3 py-[7px] text-[13px] text-muted hover:bg-white/[0.06] hover:text-ink aria-selected:bg-white/[0.06] aria-selected:text-ink"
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
          <button
            type="button"
            className="group-data-[dragging]:cursor-grabbing max-w-[200px] cursor-pointer truncate rounded-full border border-dashed border-[color-mix(in_srgb,var(--color-ink)_22%,transparent)] bg-transparent px-3 py-[7px] text-[13px] text-ink hover:bg-white/[0.08]"
            title="Добавить страницу"
            onClick={() => take(addPage(layout))}
          >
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
          Перетащите плитку на ячейку сетки · углы выбранной плитки — resize · занятые ячейки
          подсвечиваются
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
        <div
          className="pointer-events-none fixed z-50 -translate-x-1/2 -translate-y-1/2 rounded-full border border-line bg-panel px-2.5 py-1 text-[12px] text-ink shadow-lg"
          style={{ left: point.x, top: point.y }}
        >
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
  const age =
    live.frameAgeMs != null ? Math.max(0, Math.round((Date.now() - live.frameAgeMs) / 1000)) : null;
  const label = live.frameErr
    ? live.frameErr
    : live.frameJpeg
      ? `кадр с платы${age != null ? ` · ${age} с` : ""}`
      : "ждём кадр с платы…";

  return (
    <div className="flex min-h-0 min-w-0 flex-1 basis-0 flex-col gap-1.5">
      <div className="flex items-center justify-between gap-2">
        <p className="text-[13px] text-muted">Кадр с платы</p>
        <p className="truncate text-[12px] text-muted">{label}</p>
      </div>
      <div className="flex min-h-0 w-full flex-1 basis-auto items-center justify-center overflow-hidden rounded-xl border border-line bg-[#050506]">
        {live.frameJpeg ? (
          <img
            src={live.frameJpeg}
            alt="кадр с платы"
            className="h-full w-full object-contain"
            draggable={false}
          />
        ) : (
          <span className="p-2.5 text-center text-[12px] text-faint">ждём кадр с платы…</span>
        )}
      </div>
    </div>
  );
}
