import { useEffect, useState } from "react";

import { api, desktop } from "../api";
import { defaultLayout, type PanelLayout, type PanelLive, type PanelPortInfo } from "../panel";

const emptyLive: PanelLive = {
  temp: null,
  condition: "",
  place: "",
  humidity: null,
  feels: null,
  wind: null,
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
  if (info.product) return `${info.name} · ${info.product}`;
  if (info.ch340) return `${info.name} · CH340`;
  return info.name;
}

export function PanelView() {
  const [layout, setLayout] = useState<PanelLayout>(defaultLayout);
  const [live, setLive] = useState<PanelLive>(emptyLive);
  const [ports, setPorts] = useState<PanelPortInfo[]>([]);
  const [error, setError] = useState("");
  const [resyncing, setResyncing] = useState(false);
  const [ssid, setSsid] = useState("");
  const [pass, setPass] = useState("");
  const [streamUrl, setStreamUrl] = useState("");
  const [wifiNote, setWifiNote] = useState("");

  useEffect(() => {
    if (!desktop()) return;
    const pullLive = () => {
      void api.panelLive().then(setLive).catch(() => undefined);
      void api.panelLayout().then(setLayout).catch(() => undefined);
      void api
        .panelStreamStatus()
        .then((s) => setStreamUrl(s.url))
        .catch(() => undefined);
    };
    const pullPorts = () => {
      void api.panelPorts().then(setPorts).catch(() => undefined);
    };
    void api.panelWifiGet().then((w) => {
      setSsid(w.ssid);
      setPass(w.pass);
    });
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

  const saveWifi = () => {
    if (!desktop()) return;
    setWifiNote("");
    void api
      .panelWifiSet(ssid, pass)
      .then(() => {
        setWifiNote(live.linked ? "сохранено · уйдёт на плату по USB" : "сохранено · подключи плату для провижна");
        if (live.linked) void api.panelResync();
      })
      .catch((reason: unknown) => {
        setWifiNote(reason instanceof Error ? reason.message : "не сохранилось");
      });
  };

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
          {resyncing ? "подключаем…" : live.linked ? "на связи" : "нет на USB"}
        </p>
        <p className="mt-1 text-[13px] leading-relaxed text-muted">
          {live.linked
            ? `Guition JC8048W550C · ${live.port || "CH340"} · JPEG по Wi‑Fi`
            : pref
              ? `Ждём ${pref}: после перетыкания USB выбери новый COM, если номер сменился.`
              : "USB нужен для провижна Wi‑Fi; картинка идёт по сети."}
        </p>
      </div>
      <div className="flex flex-col gap-2 px-1">
        <p className="text-[12px] text-faint">Wi‑Fi панели</p>
        <label className="flex flex-col gap-1">
          <span className="text-[13px] text-muted">SSID</span>
          <input className="field" value={ssid} onChange={(e) => setSsid(e.target.value)} placeholder="домашняя сеть" />
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-[13px] text-muted">Пароль</span>
          <input
            className="field"
            type="password"
            value={pass}
            onChange={(e) => setPass(e.target.value)}
            placeholder="••••••••"
          />
        </label>
        <button type="button" className="row" onClick={saveWifi}>
          <span className="text-[13px]">Сохранить Wi‑Fi</span>
          <span className="hint">NVS</span>
        </button>
        {wifiNote ? <p className="text-[12px] text-muted">{wifiNote}</p> : null}
        {streamUrl ? (
          <p className="text-[11px] leading-relaxed text-faint break-all">Стрим: {streamUrl}</p>
        ) : null}
      </div>
      <label className="flex flex-col gap-1 px-1">
        <span className="text-[13px] text-muted">COM-порт</span>
        <select
          className="field"
          value={pref}
          disabled={resyncing}
          onChange={(event) => setPort(event.target.value)}
        >
          <option value="">Авто · CH340 + LUMEN-PANEL</option>
          {options.map((item) => (
            <option key={item.name} value={item.name}>
              {portLabel(item)}
            </option>
          ))}
        </select>
        <span className="text-[11px] leading-relaxed text-faint">
          Если переткнул кабель и Windows дал другой COM — выбери его здесь. Сохраняется между запусками.
        </span>
      </label>
      <button type="button" className="row" disabled={resyncing} onClick={resync}>
        <span className="text-[13px]">{resyncing ? "Ищем плату…" : "Ресинк платы"}</span>
        <span className="hint">USB</span>
      </button>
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
