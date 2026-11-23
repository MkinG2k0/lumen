import { useEffect, useState } from "react";

import { api, desktop } from "../api";
import { defaultLayout, type PanelLayout, type PanelLive } from "../panel";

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

function pagesLabel(count: number) {
  const mod = Math.abs(count) % 100;
  const tail = mod % 10;
  if (mod > 10 && mod < 20) return `${count} страниц`;
  if (tail === 1) return `${count} страница`;
  if (tail >= 2 && tail <= 4) return `${count} страницы`;
  return `${count} страниц`;
}

export function PanelView() {
  const [layout, setLayout] = useState<PanelLayout>(defaultLayout);
  const [live, setLive] = useState<PanelLive>(emptyLive);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!desktop()) return;
    const pull = () => {
      void api.panelLive().then(setLive).catch(() => undefined);
      void api.panelLayout().then(setLayout).catch(() => undefined);
    };
    pull();
    const timer = window.setInterval(pull, 3000);
    return () => window.clearInterval(timer);
  }, []);

  const city = layout.city.trim() || "город не задан";

  return (
    <div className="flex flex-col gap-6 px-1 pt-2">
      <div className="px-1">
        <p className="text-[12px] text-faint">Экран</p>
        <p className="mt-1 text-[20px] tracking-tight">800×480</p>
        <p className="mt-1 text-[13px] leading-relaxed text-muted">
          {pagesLabel(layout.pages.length)} · {city}
        </p>
      </div>
      <div className="px-1">
        <p className="text-[12px] text-faint">Плата</p>
        <p className="mt-1 flex items-center gap-2 text-[20px] tracking-tight">
          <span className={`size-1.5 rounded-full ${live.linked ? "bg-signal" : "bg-faint"}`} />
          {live.linked ? "на связи" : "нет на USB"}
        </p>
        <p className="mt-1 text-[13px] leading-relaxed text-muted">
          {live.linked
            ? "Guition JC8048W550C · CH340"
            : "Раскладка уйдёт на стекло, когда плата появится на USB."}
        </p>
      </div>
      <button
        type="button"
        className="row"
        onClick={() => {
          setError("");
          void api.openPanelStudio().catch((reason: unknown) => {
            setError(reason instanceof Error ? reason.message : "Окно не открылось");
          });
        }}
      >
        <span className="text-[13px]">Кастомизация экрана</span>
        <span className="hint">окно</span>
      </button>
      {error && <p className="px-1 text-[12px] text-muted">{error}</p>}
    </div>
  );
}
