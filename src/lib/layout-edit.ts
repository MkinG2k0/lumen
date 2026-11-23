import {
  columnsOf,
  defaultSpan,
  type PanelColumns,
  type PanelLayout,
  type PanelPage,
  type PanelWidget,
  type WidgetKind,
} from "../panel";
import type { DragPayload, DropHit } from "./drag";
import { place } from "./grid";

export type EditResult = {
  layout: PanelLayout;
  page: number;
  selected: number | null;
  note: string;
};

function replacePage(layout: PanelLayout, page: number, next: PanelPage): PanelLayout {
  return { ...layout, pages: layout.pages.map((item, index) => (index === page ? next : item)) };
}

function currentPage(layout: PanelLayout, page: number) {
  return layout.pages[page] ?? layout.pages[0];
}

export function setColumns(layout: PanelLayout, page: number, columns: PanelColumns): PanelLayout {
  const current = currentPage(layout, page);
  if (!current) return layout;
  const widgets = current.widgets.map((widget) => ({
    ...widget,
    span: columns === 1 ? ("full" as const) : ("half" as const),
  }));
  return replacePage(layout, page, { ...current, columns, widgets });
}

export function applyDrop(layout: PanelLayout, page: number, payload: DragPayload, hit: DropHit): EditResult | null {
  const current = currentPage(layout, page);
  if (!current) return null;
  if (hit.kind === "click") return click(layout, page, current, payload);
  if (payload.type === "page" && hit.kind === "page") return movePage(layout, payload.index, hit.index);
  if (hit.kind !== "slot") return null;
  if (payload.type === "page") return null;
  const source = payload.type === "widget" ? { from: payload.index } : { kind: payload.kind };
  const placed = place(current.widgets, source, hit.row, hit.lane, columnsOf(current));
  if (!placed) return { layout, page, selected: payload.type === "widget" ? payload.index : null, note: "На странице не больше шести виджетов" };
  return {
    layout: replacePage(layout, page, { ...current, widgets: placed.widgets }),
    page,
    selected: placed.focus,
    note: "",
  };
}

function click(layout: PanelLayout, page: number, current: PanelPage, payload: DragPayload): EditResult | null {
  if (payload.type === "page") return { layout, page: payload.index, selected: null, note: "" };
  if (payload.type === "widget") return { layout, page, selected: payload.index, note: "" };
  return addKind(layout, page, current, payload.kind);
}

function addKind(layout: PanelLayout, page: number, current: PanelPage, kind: WidgetKind): EditResult | null {
  if (current.widgets.length >= 6) {
    return { layout, page, selected: null, note: "На странице не больше шести виджетов" };
  }
  const widget: PanelWidget = {
    kind,
    span: columnsOf(current) === 1 ? "full" : defaultSpan(kind),
    label: "",
  };
  const widgets = [...current.widgets, widget];
  return {
    layout: replacePage(layout, page, { ...current, widgets }),
    page,
    selected: widgets.length - 1,
    note: "",
  };
}

function movePage(layout: PanelLayout, from: number, to: number): EditResult | null {
  if (from === to || to < 0 || to >= layout.pages.length) return null;
  const pages = [...layout.pages];
  const [item] = pages.splice(from, 1);
  pages.splice(to, 0, item);
  return { layout: { ...layout, pages }, page: to, selected: null, note: "" };
}

export function addPage(layout: PanelLayout): EditResult | null {
  if (layout.pages.length >= 6) return null;
  const pages = [
    ...layout.pages,
    { title: "Страница", columns: 2 as const, widgets: [{ kind: "clock" as const, span: "full" as const, label: "" }] },
  ];
  return { layout: { ...layout, pages }, page: pages.length - 1, selected: 0, note: "" };
}

export function removePage(layout: PanelLayout, page: number): EditResult | null {
  if (layout.pages.length < 2) return null;
  const pages = layout.pages.filter((_, index) => index !== page);
  return { layout: { ...layout, pages }, page: Math.max(0, page - 1), selected: null, note: "" };
}

export function patchWidget(layout: PanelLayout, page: number, index: number, patch: Partial<PanelWidget>): PanelLayout {
  const current = currentPage(layout, page);
  if (!current) return layout;
  const widgets = current.widgets.map((widget, widgetIndex) => (widgetIndex === index ? { ...widget, ...patch } : widget));
  return replacePage(layout, page, { ...current, widgets });
}

export function removeWidget(layout: PanelLayout, page: number, index: number): EditResult | null {
  const current = currentPage(layout, page);
  if (!current || current.widgets.length < 2) return null;
  const widgets = current.widgets.filter((_, widgetIndex) => widgetIndex !== index);
  return {
    layout: replacePage(layout, page, { ...current, widgets }),
    page,
    selected: Math.min(index, widgets.length - 1),
    note: "",
  };
}
