import { useEffect, useState } from "react";

import { api, desktop } from "../api";
import {
  WIDGETS,
  defaultLayout,
  defaultSpan,
  isWidgetKind,
  widgetMeta,
  type PanelLayout,
  type PanelLive,
  type WidgetKind,
} from "../panel";
import type { CursorStatus, GrokUsage, MachineStats } from "../types";
import { PanelPreview } from "./panel-preview";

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

export function PanelView({ stats, cursor, grok }: Props) {
  const [layout, setLayout] = useState<PanelLayout>(defaultLayout);
  const [page, setPage] = useState(0);
  const [live, setLive] = useState<PanelLive>(emptyLive);
  const [ready, setReady] = useState(false);
  const [note, setNote] = useState("");
  const [kind, setKind] = useState<WidgetKind>("clock");

  useEffect(() => {
    if (!desktop()) {
      setReady(true);
      return;
    }
    void api
      .panelLayout()
      .then((next) => {
        setLayout(next);
        setReady(true);
      })
      .catch(() => setReady(true));
  }, []);

  useEffect(() => {
    if (!ready || !desktop()) return;
    const timer = window.setTimeout(() => {
      void api
        .panelSave(layout)
        .then(() => setNote("на панели"))
        .catch((reason: unknown) => setNote(reason instanceof Error ? reason.message : "Не сохранилось"));
    }, 400);
    return () => window.clearTimeout(timer);
  }, [layout, ready]);

  useEffect(() => {
    if (!desktop()) return;
    const pull = () => {
      void api.panelLive().then(setLive).catch(() => undefined);
    };
    pull();
    const timer = window.setInterval(pull, 3000);
    return () => window.clearInterval(timer);
  }, []);

  const current = layout.pages[page] ?? layout.pages[0];

  const editPage = (patch: Partial<PanelLayout["pages"][number]>) => {
    setLayout((prev) => ({
      ...prev,
      pages: prev.pages.map((item, index) => (index === page ? { ...item, ...patch } : item)),
    }));
  };

  return (
    <div className="flex flex-col gap-3 px-1 pt-1">
      <PanelPreview page={current} stats={stats} cursor={cursor} grok={grok} live={live} />
      <p className="px-1 text-[12px] leading-relaxed text-faint">
        Касание левой половины экрана — предыдущая страница, правой — следующая.
        {live.linked ? " Плата на связи." : " Плата получит раскладку, когда появится на USB."} {note}
      </p>
      <label className="flex flex-col gap-1">
        <span className="px-1 text-[12px] text-faint">Город для погоды</span>
        <input
          className="field"
          value={layout.city}
          placeholder="Москва"
          onChange={(event) => setLayout((prev) => ({ ...prev, city: event.target.value }))}
        />
      </label>
      <div className="flex flex-wrap gap-1">
        {layout.pages.map((item, index) => (
          <button key={index} type="button" className="row w-auto px-3" aria-selected={index === page} onClick={() => setPage(index)}>
            {item.title || "страница"}
          </button>
        ))}
        <button
          type="button"
          className="row w-auto px-3 text-muted"
          disabled={layout.pages.length >= 6}
          onClick={() => {
            setLayout((prev) => ({
              ...prev,
              pages: [...prev.pages, { title: "Страница", widgets: [{ kind: "clock", span: "full", label: "" }] }],
            }));
            setPage(layout.pages.length);
          }}
        >
          страница
        </button>
      </div>
      {current && (
        <>
          <input
            className="field"
            value={current.title}
            maxLength={18}
            onChange={(event) => editPage({ title: event.target.value })}
          />
          <div className="flex flex-col">
            {current.widgets.map((widget, index) => (
              <div key={index} className="flex items-center gap-2 py-1">
                <span className="min-w-0 flex-1 truncate text-[13px]">{widgetMeta(widget.kind).label}</span>
                <button
                  type="button"
                  className="text-[11px] text-muted"
                  onClick={() => {
                    const widgets = current.widgets.map((item, itemIndex) =>
                      itemIndex === index ? { ...item, span: item.span === "half" ? "full" as const : "half" as const } : item,
                    );
                    editPage({ widgets });
                  }}
                >
                  {widget.span === "half" ? "половина" : "вся ширина"}
                </button>
                <button type="button" className="text-[11px] text-faint" disabled={index === 0} onClick={() => move(index, -1)}>
                  выше
                </button>
                <button
                  type="button"
                  className="text-[11px] text-faint"
                  disabled={index === current.widgets.length - 1}
                  onClick={() => move(index, 1)}
                >
                  ниже
                </button>
                <button
                  type="button"
                  className="text-[11px] text-faint"
                  disabled={current.widgets.length < 2}
                  onClick={() => editPage({ widgets: current.widgets.filter((_, itemIndex) => itemIndex !== index) })}
                >
                  убрать
                </button>
              </div>
            ))}
          </div>
          {current.widgets.some((item) => item.kind === "text") && (
            <label className="flex flex-col gap-1">
              <span className="px-1 text-[12px] text-faint">Текст надписи</span>
              <input
                className="field"
                value={current.widgets.find((item) => item.kind === "text")?.label ?? ""}
                maxLength={28}
                onChange={(event) => {
                  const widgets = current.widgets.map((item) => (item.kind === "text" ? { ...item, label: event.target.value } : item));
                  editPage({ widgets });
                }}
              />
            </label>
          )}
          <div className="flex gap-2">
            <select
              className="field"
              value={kind}
              onChange={(event) => {
                if (isWidgetKind(event.target.value)) setKind(event.target.value);
              }}
            >
              {WIDGETS.map((item) => (
                <option key={item.kind} value={item.kind}>
                  {item.label}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="row w-auto shrink-0 px-3"
              disabled={current.widgets.length >= 6}
              onClick={() => editPage({ widgets: [...current.widgets, { kind, span: defaultSpan(kind), label: "" }] })}
            >
              добавить
            </button>
          </div>
          <button
            type="button"
            className="row text-muted"
            disabled={layout.pages.length < 2}
            onClick={() => {
              setLayout((prev) => ({ ...prev, pages: prev.pages.filter((_, index) => index !== page) }));
              setPage((prev) => Math.max(0, prev - 1));
            }}
          >
            удалить страницу
          </button>
        </>
      )}
    </div>
  );

  function move(index: number, dir: -1 | 1) {
    const widgets = [...current.widgets];
    const next = index + dir;
    if (next < 0 || next >= widgets.length) return;
    const [row] = widgets.splice(index, 1);
    widgets.splice(next, 0, row);
    editPage({ widgets });
  }
}
