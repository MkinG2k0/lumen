import { useEffect, useState } from "react";

import type { PanelLayout } from "@entities/panel";
import { LocationFields } from "./location-fields";
import { ChromeFields, PageFields, ThemeFields } from "./theme-fields";
import { WidgetFields } from "./widget-fields";

type Tab = "board" | "page" | "card";

type Props = {
  layout: PanelLayout;
  page: number;
  selected: number | null;
  onLayout: (layout: PanelLayout) => void;
  onRemovePage: () => void;
  onRemoveWidget: () => void;
};

export function PanelInspector({
  layout,
  page,
  selected,
  onLayout,
  onRemovePage,
  onRemoveWidget,
}: Props) {
  const current = layout.pages[page] ?? layout.pages[0];
  const widget = selected == null ? undefined : current?.widgets[selected];
  const [tab, setTab] = useState<Tab>("board");

  useEffect(() => {
    if (selected != null) setTab("card");
  }, [selected]);

  if (!current) return null;

  return (
    <aside className="flex min-h-0 flex-col gap-[22px] overflow-auto border-l border-line px-3.5 pt-4 pr-3.5 pb-[18px]">
      <div className="flex gap-0.5 rounded-[10px] bg-surface p-0.5 w-full">
        <button
          type="button"
          className="rounded-lg border-0 bg-transparent px-3 py-[7px] text-[13px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
          aria-pressed={tab === "board"}
          onClick={() => setTab("board")}
        >
          Плата
        </button>
        <button
          type="button"
          className="rounded-lg border-0 bg-transparent px-3 py-[7px] text-[13px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
          aria-pressed={tab === "page"}
          onClick={() => setTab("page")}
        >
          Страница
        </button>
        <button
          type="button"
          className="rounded-lg border-0 bg-transparent px-3 py-[7px] text-[13px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
          aria-pressed={tab === "card"}
          onClick={() => setTab("card")}
        >
          Карточка
        </button>
      </div>

      {tab === "board" && (
        <div className="flex flex-col gap-[18px]">
          <ChromeFields layout={layout} onLayout={onLayout} />
          <ThemeFields layout={layout} onLayout={onLayout} />
          <LocationFields layout={layout} onLayout={onLayout} />
        </div>
      )}

      {tab === "page" && (
        <div className="flex flex-col gap-[18px]">
          <PageFields
            layout={layout}
            page={page}
            onLayout={onLayout}
            onRemovePage={onRemovePage}
          />
        </div>
      )}

      {tab === "card" && (
        <div className="flex flex-col gap-[18px]">
          <WidgetFields
            layout={layout}
            page={page}
            widget={widget}
            index={selected}
            onLayout={onLayout}
            onRemoveWidget={onRemoveWidget}
          />
        </div>
      )}
    </aside>
  );
}
