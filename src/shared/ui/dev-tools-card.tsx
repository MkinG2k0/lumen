import { useState } from "react";

import { api } from "@shared/api";
import {
  decodeBase64Utf8,
  decodeJwtToken,
  encodeBase64Utf8,
  formatJsonText,
  generateHexSecret,
  generateUuidV4,
  looksLikeJwt,
  minifyJsonText,
  parseTimestampInput,
} from "@shared/lib/dev-tools";
import { notify } from "@shared/notifications";

type ToolTab = "json" | "codec" | "time" | "gen";

const TABS: Array<{ id: ToolTab; label: string }> = [
  { id: "json", label: "JSON" },
  { id: "codec", label: "JWT / Base64" },
  { id: "time", label: "Timestamp" },
  { id: "gen", label: "UUID / Токен" },
];

const pillClass =
  "rounded-[9px] border border-transparent px-2.5 py-1 text-[11px] text-muted transition-[background-color,color,border-color] duration-150 hover:text-ink aria-pressed:border-line aria-pressed:bg-raised aria-pressed:text-ink";

const btnClass =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1.5 text-[11.5px] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

const ghostBtnClass =
  "inline-flex items-center justify-center gap-1 rounded-[10px] border border-transparent bg-transparent px-2 py-1 text-[11.5px] text-muted transition-[background-color,color] duration-150 hover:bg-[var(--color-hover)] hover:text-ink";

const areaClass =
  "w-full rounded-xl border border-line bg-surface px-2.5 py-2 font-mono text-[11.5px] leading-relaxed text-ink outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

export function DevToolsCard() {
  const [tab, setTab] = useState<ToolTab>("json");
  const [jsonInput, setJsonInput] = useState("");
  const [jsonError, setJsonError] = useState("");

  const [codecInput, setCodecInput] = useState("");
  const [codecOutput, setCodecOutput] = useState("");
  const [codecMeta, setCodecMeta] = useState<{ status: string; expired: boolean | null } | null>(null);
  const [codecError, setCodecError] = useState("");

  const [timeInput, setTimeInput] = useState(() => String(Math.floor(Date.now() / 1000)));
  const [generated, setGenerated] = useState<Array<{ label: string; value: string }>>(() => [
    { label: "UUID v4", value: generateUuidV4() },
    { label: "Токен 192-bit", value: generateHexSecret(24) },
  ]);

  const copy = (value: string, label = "Скопировано") => {
    if (!value) return;
    void api.writeText(value).then(() => {
      notify.success(label, undefined, { source: "Инструменты" });
    });
  };

  const runJson = (mode: "pretty" | "mini") => {
    const res = mode === "pretty" ? formatJsonText(jsonInput) : minifyJsonText(jsonInput);
    if (!res.ok) {
      setJsonError(res.error);
      return;
    }
    setJsonError("");
    setJsonInput(res.text);
  };

  const runCodec = (mode: "auto" | "encode" | "decode") => {
    setCodecError("");
    setCodecMeta(null);
    if (mode === "encode") {
      setCodecOutput(encodeBase64Utf8(codecInput));
      return;
    }
    if (mode === "auto" && looksLikeJwt(codecInput)) {
      const res = decodeJwtToken(codecInput);
      if (!res.ok) {
        setCodecError(res.error);
        return;
      }
      setCodecOutput(
        JSON.stringify({ header: res.jwt.header, payload: res.jwt.payload }, null, 2),
      );
      if (res.jwt.expiresAt) {
        setCodecMeta({
          status: res.jwt.expired
            ? `Истёк (${res.jwt.expiresAt})`
            : `Активен до ${res.jwt.expiresAt}`,
          expired: res.jwt.expired,
        });
      }
      return;
    }
    const decoded = decodeBase64Utf8(codecInput);
    if (!decoded.ok) {
      setCodecError(decoded.error);
      return;
    }
    setCodecOutput(decoded.text);
  };

  const parsedTime = parseTimestampInput(timeInput);

  return (
    <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="text-[13px] tracking-tight text-ink">Мини-утилиты</span>
        <div className="flex flex-wrap gap-1">
          {TABS.map((item) => (
            <button
              key={item.id}
              type="button"
              aria-pressed={tab === item.id}
              className={pillClass}
              onClick={() => setTab(item.id)}
            >
              {item.label}
            </button>
          ))}
        </div>
      </div>

      {tab === "json" ? (
        <div className="mt-2.5 flex flex-col gap-2">
          <textarea
            rows={6}
            spellCheck={false}
            className={`${areaClass} resize-y`}
            placeholder='{"hello":"world"}'
            value={jsonInput}
            onChange={(event) => {
              setJsonInput(event.target.value);
              if (jsonError) setJsonError("");
            }}
          />
          {jsonError ? <p className="m-0 text-[11.5px] text-warn-soft">{jsonError}</p> : null}
          <div className="flex flex-wrap items-center gap-1.5">
            <button type="button" className={btnClass} onClick={() => runJson("pretty")}>
              Формат
            </button>
            <button type="button" className={btnClass} onClick={() => runJson("mini")}>
              Сжать
            </button>
            <button
              type="button"
              className={ghostBtnClass}
              disabled={!jsonInput.trim()}
              onClick={() => copy(jsonInput, "JSON скопирован")}
            >
              Копировать
            </button>
            <button
              type="button"
              className={`${ghostBtnClass} ml-auto`}
              disabled={!jsonInput}
              onClick={() => {
                setJsonInput("");
                setJsonError("");
              }}
            >
              Очистить
            </button>
          </div>
        </div>
      ) : null}

      {tab === "codec" ? (
        <div className="mt-2.5 flex flex-col gap-2">
          <textarea
            rows={3}
            spellCheck={false}
            className={`${areaClass} resize-y`}
            placeholder="Вставь JWT (eyJ...) или текст для Base64"
            value={codecInput}
            onChange={(event) => {
              setCodecInput(event.target.value);
              if (codecError) setCodecError("");
            }}
          />
          <div className="flex flex-wrap items-center gap-1.5">
            <button type="button" className={btnClass} onClick={() => runCodec("auto")}>
              Декод (JWT / B64)
            </button>
            <button type="button" className={btnClass} onClick={() => runCodec("encode")}>
              В Base64
            </button>
            {codecOutput ? (
              <button
                type="button"
                className={ghostBtnClass}
                onClick={() => copy(codecOutput, "Результат скопирован")}
              >
                Копировать
              </button>
            ) : null}
          </div>
          {codecError ? <p className="m-0 text-[11.5px] text-warn-soft">{codecError}</p> : null}
          {codecMeta ? (
            <p className={`m-0 text-[11px] ${codecMeta.expired ? "text-warn-soft" : "text-muted"}`}>
              {codecMeta.status}
            </p>
          ) : null}
          {codecOutput ? (
            <pre className="m-0 max-h-44 overflow-auto rounded-xl border border-line bg-raised p-2.5 font-mono text-[11px] leading-relaxed text-ink">
              {codecOutput}
            </pre>
          ) : null}
        </div>
      ) : null}

      {tab === "time" ? (
        <div className="mt-2.5 flex flex-col gap-2">
          <div className="flex items-center gap-2">
            <input
              type="text"
              spellCheck={false}
              className={areaClass}
              placeholder="Unix (сек/мс) или 2026-12-10T00:00:00Z"
              value={timeInput}
              onChange={(event) => setTimeInput(event.target.value)}
            />
            <button
              type="button"
              className={`${btnClass} shrink-0`}
              onClick={() => setTimeInput(String(Math.floor(Date.now() / 1000)))}
            >
              Сейчас
            </button>
          </div>
          {!parsedTime.ok ? (
            <p className="m-0 text-[11.5px] text-warn-soft">{parsedTime.error}</p>
          ) : (
            <div className="grid grid-cols-1 gap-1.5 rounded-xl border border-line bg-raised p-2.5 text-[11.5px]">
              <TimeRow label="Локально" value={parsedTime.value.localText} onCopy={copy} />
              <TimeRow label="UTC (ISO)" value={parsedTime.value.isoUtc} onCopy={copy} />
              <TimeRow label="Unix (сек)" value={String(parsedTime.value.unixSec)} onCopy={copy} />
              <TimeRow label="Unix (мс)" value={String(parsedTime.value.unixMs)} onCopy={copy} />
            </div>
          )}
        </div>
      ) : null}

      {tab === "gen" ? (
        <div className="mt-2.5 flex flex-col gap-2">
          <div className="flex flex-col gap-1.5">
            {generated.map((item) => (
              <button
                key={item.label}
                type="button"
                className="flex items-center justify-between gap-2 rounded-xl border border-line bg-raised px-2.5 py-2 text-left transition-colors hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
                onClick={() => copy(item.value, `${item.label} скопирован`)}
              >
                <span className="shrink-0 text-[11px] text-faint">{item.label}</span>
                <span className="min-w-0 truncate font-mono text-[11.5px] text-ink">{item.value}</span>
              </button>
            ))}
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              className={btnClass}
              onClick={() => {
                const uuid = generateUuidV4();
                setGenerated([
                  { label: "UUID v4", value: uuid },
                  { label: "Токен 192-bit", value: generateHexSecret(24) },
                ]);
                copy(uuid, "UUID скопирован");
              }}
            >
              Обновить и скопировать UUID
            </button>
          </div>
        </div>
      ) : null}
    </section>
  );
}

function TimeRow({
  label,
  value,
  onCopy,
}: {
  label: string;
  value: string;
  onCopy: (text: string, label?: string) => void;
}) {
  return (
    <button
      type="button"
      className="flex items-baseline justify-between gap-2 rounded-lg border-0 bg-transparent px-1 py-0.5 text-left hover:bg-[var(--color-hover)]"
      onClick={() => onCopy(value, "Время скопировано")}
    >
      <span className="shrink-0 text-faint">{label}</span>
      <span className="truncate font-mono text-ink tabular-nums">{value}</span>
    </button>
  );
}
