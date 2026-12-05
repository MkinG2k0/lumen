import { useEffect, useState } from "react";

import {
  defaultLayout,
  type PanelLayout,
  type PanelLive,
  type PanelPortInfo,
} from "@entities/panel";
import { api, desktop } from "@shared/api";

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
  port: null,
  portPref: null,
};

function pagesLabel(count: number) {
  const mod = Math.abs(count) % 100;
  const tail = mod % 10;
  if (mod > 10 && mod < 20) return `${count} страниц`;
  if (tail === 1) return `${count} страница`;
  if (tail >= 2 && tail <= 4) return `${count} страницы`;
  return `${count} страниц`;
}

function portLabel(info: PanelPortInfo) {
  if (info.product === "сохранённый") return `${info.name} · сохранённый`;
  return info.name;
}

export function PanelView() {
  const [layout, setLayout] = useState<PanelLayout>(defaultLayout);
  const [live, setLive] = useState<PanelLive>(emptyLive);
  const [ports, setPorts] = useState<PanelPortInfo[]>([]);
  const [error, setError] = useState("");
  const [resyncing, setResyncing] = useState(false);

  useEffect(() => {
    if (!desktop()) return;
    const pullLive = () => {
      void api.panelLive().then(setLive).catch(() => undefined);
      void api.panelLayout().then(setLayout).catch(() => undefined);
    };
    const pullPorts = () => {
      void api.panelPorts().then(setPorts).catch(() => undefined);
    };
    pullLive();
    pullPorts();
    const liveTimer = window.setInterval(pullLive, resyncing ? 1000 : 4000);
    const portsTimer = window.setInterval(pullPorts, resyncing ? 2000 : 12_000);
    return () => {
      window.clearInterval(liveTimer);
      window.clearInterval(portsTimer);
    };
  }, [resyncing]);

  const city = layout.city.trim() || "город не задан";
  const pref = live.portPref?.trim() || "";
  const options = ports.slice();
  if (pref && !options.some((item) => item.name.toUpperCase() === pref.toUpperCase())) {
    options.unshift({ name: pref, ch340: false, product: "сохранённый" });
  }

  const resync = () => {
    if (!desktop() || resyncing) return;
    setError("");
    setResyncing(true);
    void api
      .panelResync()
      .then(() => {
        window.setTimeout(() => setResyncing(false), 4000);
      })
      .catch((reason: unknown) => {
        setResyncing(false);
        setError(reason instanceof Error ? reason.message : "Ресинк не вышел");
      });
  };

  const setPort = (value: string) => {
    if (!desktop() || resyncing) return;
    setError("");
    setResyncing(true);
    const next = value.trim() || null;
    setLive((prev) => ({ ...prev, portPref: next, linked: false, port: null }));
    void api
      .panelSetPort(next)
      .then(() => {
        window.setTimeout(() => setResyncing(false), 5000);
      })
      .catch((reason: unknown) => {
        setResyncing(false);
        setError(reason instanceof Error ? reason.message : "Порт не сохранился");
      });
  };

  return (
    <div className="flex flex-col gap-6 px-1 pt-2">
      <div className="px-1">
        <p className="text-[12px] text-faint">Плата</p>
        <p className="mt-1 flex items-center gap-2 text-[20px] tracking-tight">
          <span className={`size-1.5 rounded-full ${live.linked ? "bg-signal" : "bg-faint"}`} />
          {resyncing ? "подключаем…" : live.linked ? "на связи" : "не подключена"}
        </p>
        <p className="mt-1 text-[13px] leading-relaxed text-muted">
          {pagesLabel(layout.pages.length)} · {city}
        </p>
      </div>
      <label className="flex flex-col gap-1 px-1">
        <span className="text-[13px] text-muted">COM-порт</span>
        <select
          className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          value={pref}
          disabled={resyncing}
          onChange={(event) => setPort(event.target.value)}
        >
          <option value="">Авто</option>
          {options.map((item) => (
            <option key={item.name} value={item.name}>
              {portLabel(item)}
            </option>
          ))}
        </select>
      </label>
      <button
        type="button"
        className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
        disabled={resyncing}
        onClick={resync}
      >
        <span className="text-[13px]">{resyncing ? "Ищем плату…" : "Ресинк платы"}</span>
      </button>
      <button
        type="button"
        className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
        onClick={() => {
          setError("");
          void api.openPanelStudio().catch((reason: unknown) => {
            setError(reason instanceof Error ? reason.message : "Окно не открылось");
          });
        }}
      >
        <span className="text-[13px]">Кастомизация экрана</span>
      </button>
      {error && <p className="px-1 text-[12px] text-muted">{error}</p>}
    </div>
  );
}
