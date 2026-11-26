import { useEffect, useState, type PointerEvent as ReactPointerEvent } from "react";

import type { DragPayload } from "../lib/drag";
import { CATEGORIES, isWidgetKind, makeWidget, themeVars, widgetMeta, type PanelLive, type PanelTheme, type WidgetKind } from "../panel";
import type { CursorStatus, GrokUsage, MachineStats } from "../types";
import { shownOf } from "./widget-face";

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
  if (kind === "cpu" || kind === "gpu" || kind === "ram" || kind === "vram" || kind === "disk" || kind === "cursor" || kind === "grok") return "%";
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
    <div className="thumb" style={themeVars(theme)}>
      <span className="text-[11px] text-faint">{widgetMeta(kind).label.toLowerCase()}</span>
      {kind === "cores" ? (
        <span className="thumb-cores">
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
          <span className={kind === "clock" ? "thumb-clock" : "thumb-value"}>
            {shown.main}
            {unit && numeric && <small>{unit}</small>}
          </span>
          {shown.bar != null && (
            <span className="thumb-bar">
              <b style={{ width: `${Math.max(0, Math.min(100, shown.bar))}%` }} />
            </span>
          )}
          {shown.sub && <span className="thumb-sub">{shown.sub}</span>}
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
    <aside className="studio-rail left">
      <p className="px-1 text-[13px] text-muted">Компоненты</p>
      {CATEGORIES.map((category) => (
        <section key={category.id} className="flex flex-col gap-1.5">
          <h2 className="px-1 text-[13px] text-muted">{category.label}</h2>
          {category.kinds.map((kind) =>
            isWidgetKind(kind) ? (
              <button key={kind} type="button" className="palette-card" onPointerDown={(event) => onStart(event, { type: "kind", kind })}>
                <Thumb kind={kind} theme={theme} stats={stats} cursor={cursor} grok={grok} live={live} now={now} />
                <span className="flex items-baseline justify-between gap-3 px-1">
                  <span className="text-[14px]">{widgetMeta(kind).label}</span>
                  <span className="hint truncate">{widgetMeta(kind).hint}</span>
                </span>
              </button>
            ) : null,
          )}
        </section>
      ))}
    </aside>
  );
}
