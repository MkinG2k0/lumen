import { useEffect, useState } from "react";

import { api } from "@shared/api";

const inputClass =
  "w-full rounded-xl border border-line bg-surface px-[13px] py-[11px] text-[14px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

export function PrintLink() {
  const [host, setHost] = useState("");
  const [serial, setSerial] = useState("");
  const [code, setCode] = useState("");
  const [showCode, setShowCode] = useState(false);
  const [note, setNote] = useState("");

  useEffect(() => {
    void api
      .bambuGet()
      .then((cfg) => {
        setHost(cfg.host);
        setSerial(cfg.serial);
        setCode(cfg.code);
      })
      .catch(() => undefined);
  }, []);

  return (
    <div className="flex flex-col gap-2">
      <p className="px-1 text-[11px] leading-relaxed text-faint">
        Принтер Bambu Lab в локальной сети. На экране принтера открой «Сеть / LAN»: IP, серийный
        номер и код доступа.
      </p>
      <input
        className={inputClass}
        placeholder="IP"
        value={host}
        onChange={(event) => setHost(event.target.value)}
      />
      <input
        className={inputClass}
        placeholder="Серийный номер"
        value={serial}
        onChange={(event) => setSerial(event.target.value)}
      />
      <div className="relative flex items-center">
        <input
          className={`${inputClass} pr-16`}
          type={showCode ? "text" : "password"}
          autoComplete="off"
          spellCheck={false}
          placeholder="Код доступа"
          value={code}
          onChange={(event) => setCode(event.target.value)}
        />
        <button
          type="button"
          className="absolute right-2 rounded-lg border-0 bg-transparent px-2 py-1 text-[11px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
          aria-pressed={showCode}
          onClick={() => setShowCode((open) => !open)}
        >
          {showCode ? "скрыть" : "показать"}
        </button>
      </div>
      <button
        type="button"
        className="group-data-[dragging]:cursor-grabbing max-w-[200px] cursor-pointer truncate rounded-full border-0 bg-transparent px-3 py-[7px] text-[13px] text-muted hover:bg-white/[0.06] hover:text-ink aria-selected:bg-white/[0.06] aria-selected:text-ink self-start"
        onClick={() => {
          void api
            .bambuSave(host, serial, code)
            .then(() => setNote("запомнил"))
            .catch(() => setNote("не сохранилось"));
        }}
      >
        Запомнить
      </button>
      {note ? <p className="px-1 text-[11px] text-faint">{note}</p> : null}
    </div>
  );
}
