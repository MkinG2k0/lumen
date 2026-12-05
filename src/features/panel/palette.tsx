import { useEffect, useState, type PointerEvent as ReactPointerEvent } from "react";

import {
  CATEGORIES,
  isWidgetKind,
  makeWidget,
  themeVars,
  widgetMeta,
  type PanelLive,
  type PanelTheme,
  type WidgetKind,
} from "@entities/panel";
import type { DragPayload } from "@shared/lib/drag";
import type { CursorStatus, GrokUsage, MachineStats } from "@shared/model/types";
import { shownOf } from "./widget-format";

type Props = {
  theme: PanelTheme;
  stats: MachineStats;
  cursor: CursorStatus | null;
  grok: GrokUsage | null;
  live: PanelLive;
  onStart: (event: ReactPointerEvent, payload: DragPayload) => void;
};

function unitOf(kind: WidgetKind) {
  if (kind === "weather") return "C";
  if (
    kind === "cpu" ||
    kind === "gpu" ||
    kind === "ram" ||
    kind === "vram" ||
    kind === "disk" ||
    kind === "cursor" ||
    kind === "grok" ||
    kind === "top"
  ) {
    return "%";
  }
  return "";
}

function Thumb({
  kind,
  theme,
  stats,
  cursor,
  grok,
  live,
  now,
}: {
  kind: WidgetKind;
  theme: PanelTheme;
  stats: MachineStats;
  cursor: CursorStatus | null;
  grok: GrokUsage | null;
  live: PanelLive;
  now: Date;
}) {
  const widget = makeWidget(kind, kind === "text" ? "свой текст" : "");
  const shown = shownOf(widget, stats, cursor, grok, live, now);
  const cores = stats.cores.length ? stats.cores.slice(0, 8) : [28, 46, 18, 62, 14, 33, 22, 9];
  const unit = unitOf(kind);
  const numeric = /^-?\d+$/.test(shown.main);
  return (
    <div
      className="pointer-events-none flex h-[120px] flex-col justify-between overflow-hidden rounded-xl border border-line bg-void px-3 py-2.5 text-ink"
      style={themeVars(theme)}
    >
      <span className="text-[11px] text-faint">{widgetMeta(kind).label.toLowerCase()}</span>
      {kind === "cores" ? (
        <span className="grid grid-cols-[repeat(4,14px)] gap-1 [&_i]:block [&_i]:size-3.5 [&_i]:rounded-[3px]">
          {cores.map((load, index) => (
            <i
              key={index}
              style={{
                background: `color-mix(in srgb, var(--color-signal) ${Math.max(8, Math.min(100, Math.round(load)))}%, var(--color-raised))`,
              }}
            />
          ))}
        </span>
      ) : (
        <>
          <span
            className={
              kind === "clock"
                ? "font-mono text-[30px] leading-none tracking-[-0.04em] [&_small]:ml-[0.5em] [&_small]:text-[14px] [&_small]:text-faint"
                : "font-mono text-[32px] leading-none tracking-[-0.04em] [&_small]:ml-[0.5em] [&_small]:text-[14px] [&_small]:text-faint"
            }
          >
            {shown.main}
            {unit && numeric && <small>{unit}</small>}
          </span>
          {shown.bar != null && (
            <span className="block h-1 overflow-hidden rounded-full bg-raised [&_b]:block [&_b]:h-full [&_b]:bg-signal">
              <b style={{ width: `${Math.max(0, Math.min(100, shown.bar))}%` }} />
            </span>
          )}
          {shown.sub && <span className="truncate text-[12px] text-muted">{shown.sub}</span>}
        </>
      )}
    </div>
  );
}

export function PanelPalette({ theme, stats, cursor, grok, live, onStart }: Props) {
  const [now, setNow] = useState(() => new Date());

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
    <aside className="flex min-h-0 flex-col gap-4 overflow-auto border-r border-line px-3.5 pt-4 pr-3.5 pb-[18px]">
      <p className="px-1 text-[13px] text-muted">Компоненты</p>
      {CATEGORIES.map((category) => (
        <section key={category.id} className="flex flex-col gap-1.5">
          <h2 className="px-1 text-[13px] text-muted">{category.label}</h2>
          {category.kinds.map((kind) =>
            isWidgetKind(kind) ? (
              <button
                key={kind}
                type="button"
                className="group-data-[dragging]:cursor-grabbing flex w-full cursor-grab flex-col gap-1.5 rounded-[14px] border-0 bg-transparent p-1.5 text-left hover:bg-white/[0.04]"
                onPointerDown={(event) => onStart(event, { type: "kind", kind })}
              >
                <Thumb
                  kind={kind}
                  theme={theme}
                  stats={stats}
                  cursor={cursor}
                  grok={grok}
                  live={live}
                  now={now}
                />
                <span className="flex items-baseline justify-between gap-3 px-1">
                  <span className="text-[14px]">{widgetMeta(kind).label}</span>
                  <span className="font-mono text-[12px] text-faint truncate">
                    {widgetMeta(kind).hint}
                  </span>
                </span>
              </button>
            ) : null,
          )}
        </section>
      ))}
    </aside>
  );
}
