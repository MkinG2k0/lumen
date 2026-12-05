import { makeWidget, type PanelLayout, type PanelPage, type PanelWidget, type WidgetKind } from "@entities/panel";
import type { DragPayload, DropHit } from "./drag";
import { placeAt, resizeWidget } from "./grid";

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

export function applyDrop(
  layout: PanelLayout,
  page: number,
  payload: DragPayload,
  hit: DropHit,
): EditResult | null {
  const current = currentPage(layout, page);
  if (!current) return null;
  if (hit.kind === "click") return click(layout, page, current, payload);
  if (payload.type === "page" && hit.kind === "page") return movePage(layout, payload.index, hit.index);
  if (payload.type === "resize" && hit.kind === "resize") {
    return applyResize(layout, page, current, payload.index, payload.edge, hit.col, hit.row);
  }
  if (hit.kind !== "cell") return null;
  if (payload.type === "page" || payload.type === "resize") return null;
  const source = payload.type === "widget" ? { from: payload.index } : { kind: payload.kind };
  const placed = placeAt(current.widgets, source, hit.col, hit.row);
  if (!placed) return null;
  if (placed.focus < 0) {
    return {
      layout,
      page,
      selected: payload.type === "widget" ? payload.index : null,
      note: placed.note,
    };
  }
  return {
    layout: replacePage(layout, page, { ...current, widgets: placed.widgets }),
    page,
    selected: placed.focus,
    note: placed.note,
  };
}

function applyResize(
  layout: PanelLayout,
  page: number,
  current: PanelPage,
  index: number,
  edge: "e" | "s" | "se",
  col: number,
  row: number,
): EditResult | null {
  const widget = current.widgets[index];
  if (!widget) return null;
  let w = widget.w;
  let h = widget.h;
  if (edge === "e" || edge === "se") w = Math.max(1, col - widget.col + 1);
  if (edge === "s" || edge === "se") h = Math.max(1, row - widget.row + 1);
  const resized = resizeWidget(current.widgets, index, w, h);
  if (!resized) return null;
  return {
    layout: replacePage(layout, page, { ...current, widgets: resized.widgets }),
    page,
    selected: index,
    note: resized.note,
  };
}

function click(
  layout: PanelLayout,
  page: number,
  current: PanelPage,
  payload: DragPayload,
): EditResult | null {
  if (payload.type === "page") return { layout, page: payload.index, selected: null, note: "" };
  if (payload.type === "widget") return { layout, page, selected: payload.index, note: "" };
  if (payload.type === "resize") return { layout, page, selected: payload.index, note: "" };
  return addKind(layout, page, current, payload.kind);
}

function addKind(
  layout: PanelLayout,
  page: number,
  current: PanelPage,
  kind: WidgetKind,
): EditResult | null {
  const placed = placeAt(current.widgets, { kind }, 0, 0);
  if (!placed || placed.focus < 0) {
    return { layout, page, selected: null, note: placed?.note || "Нет места" };
  }
  return {
    layout: replacePage(layout, page, { ...current, widgets: placed.widgets }),
    page,
    selected: placed.focus,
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
  const pages = [
    ...layout.pages,
    { title: "Страница", widgets: [makeWidget("clock")] },
  ];
  return { layout: { ...layout, pages }, page: pages.length - 1, selected: 0, note: "" };
}

export function removePage(layout: PanelLayout, page: number): EditResult | null {
  if (layout.pages.length < 2) return null;
  const pages = layout.pages.filter((_, index) => index !== page);
  return { layout: { ...layout, pages }, page: Math.max(0, page - 1), selected: null, note: "" };
}

export function patchWidget(
  layout: PanelLayout,
  page: number,
  index: number,
  patch: Partial<PanelWidget>,
): PanelLayout {
  const current = currentPage(layout, page);
  if (!current) return layout;
  const widgets = current.widgets.map((widget, widgetIndex) => {
    if (widgetIndex !== index) return widget;
    const next = { ...widget, ...patch };
    if (patch.w != null || patch.h != null || patch.col != null || patch.row != null) {
      const resized = resizeWidget(
        current.widgets.map((item, i) => (i === index ? next : item)),
        index,
        next.w,
        next.h,
      );
      if (resized && !resized.note) return resized.widgets[index];
      // try only size change keeping col/row
      const again = resizeWidget(current.widgets, index, next.w, next.h);
      if (again && !again.note) return again.widgets[index];
    }
    return next;
  });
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
