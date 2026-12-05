import { useEffect, useRef, useState } from "react";

import {
  defaultLayout,
  digitFaceCss,
  packGlass,
  pageMaxRow,
  resolvedFont,
  themeVars,
  withTheme,
  type PanelLayout,
  type PanelLive,
} from "@entities/panel";
import { api, desktop } from "@shared/api";
import { devLog } from "@shared/lib/dev-log";
import { captureJpeg } from "@shared/lib/glass-capture";
import { usePanelMetrics } from "./metrics";
import { Face, shownOf } from "./widget-face";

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

/** Скрытое 800×480 стекло → JPEG → Wi‑Fi стрим на плату (~2 FPS). */
export function BoardStream() {
  const { stats, cursor, grok } = usePanelMetrics();
  const glass = useRef<HTMLDivElement>(null);
  const busy = useRef(false);
  const stuckAt = useRef(0);
  const [layout, setLayout] = useState<PanelLayout>(defaultLayout);
  const [live, setLive] = useState<PanelLive>(emptyLive);
  const [page, setPage] = useState(0);
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    if (!desktop()) return;
    const pull = () => {
      void api.panelLayout().then((next) => setLayout(withTheme(next))).catch(() => undefined);
      void api
        .panelLive()
        .then((next) => {
          setLive(next);
          if (typeof next.page === "number") setPage(next.page);
        })
        .catch(() => undefined);
    };
    pull();
    const timer = window.setInterval(pull, 1500);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);

  const streamWanted = Boolean(live.streamWanted);

  useEffect(() => {
    if (!desktop() || !streamWanted) return;
    const tick = () => {
      if (busy.current || !glass.current) {
        const nowMs = Date.now();
        if (busy.current && nowMs - stuckAt.current > 2000) {
          stuckAt.current = nowMs;
          devLog("кадр панели всё ещё снимается");
        }
        return;
      }
      busy.current = true;
      const started = performance.now();
      void captureJpeg(glass.current, 0.7)
        .then((b64) => {
          const ms = Math.round(performance.now() - started);
          if (ms > 400) devLog(`кадр панели ${ms} мс`);
          return api.panelPushFrame(b64);
        })
        .catch(() => undefined)
        .finally(() => {
          busy.current = false;
        });
    };
    const timer = window.setInterval(tick, 500);
    return () => window.clearInterval(timer);
  }, [streamWanted]);

  const current =
    layout.pages[Math.min(page, Math.max(0, layout.pages.length - 1))] ?? layout.pages[0];
  if (!current) return null;
  const headerOn = layout.chrome.header;
  const cells = packGlass(current.widgets, headerOn);
  const maxRow = Math.max(pageMaxRow(current.widgets), 1);

  return (
    <div className="board-stream" aria-hidden>
      <div
        ref={glass}
        className="glass is-stream"
        data-header={headerOn ? "1" : "0"}
        data-rows={String(maxRow)}
        style={themeVars(layout.theme)}
      >
        {headerOn && (
          <div className="flex items-center px-4 pt-3">
            {layout.chrome.title ? (
              <span className="truncate text-[18px]">{current.title || "страница"}</span>
            ) : (
              <span />
            )}
            {layout.chrome.dots ? (
              <span className="ml-4 flex gap-1.5">
                {layout.pages.map((_, index) => (
                  <i
                    key={index}
                    className={`block h-1.5 rounded-full ${index === page ? "w-4 bg-signal" : "w-2 bg-line"}`}
                  />
                ))}
              </span>
            ) : null}
            {layout.chrome.clock ? (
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
          const widget = current.widgets[cell.index];
          if (!widget) return null;
          const shown = shownOf(widget, stats, cursor, grok, live, now);
          const showLabel = widget.opts?.showLabel !== false && widget.kind !== "text";
          return (
            <div
              key={cell.index}
              className={`absolute flex min-w-0 flex-col overflow-hidden rounded-2xl border border-line bg-panel text-left ${showLabel ? "px-3.5 py-2.5" : "p-3.5"}`}
              style={{ left: cell.x, top: cell.y, width: cell.w, height: cell.h }}
            >
              <Face
                widget={widget}
                cell={cell}
                shown={shown}
                stats={stats}
                digitFont={digitFaceCss(resolvedFont(layout.theme.font, widget.opts.font))}
                showLabel={showLabel}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
}
