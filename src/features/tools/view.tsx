import { useEffect, useRef, useState } from "react";
import isNil from "lodash/isNil";
import isNumber from "lodash/isNumber";
import isPlainObject from "lodash/isPlainObject";

import { clock } from "../../lib/format";
import type { TimerState } from "../../types";

const LENGTH = [
  ["mm", "мм", 0.001],
  ["cm", "см", 0.01],
  ["m", "м", 1],
  ["km", "км", 1000],
  ["in", "дюйм", 0.0254],
  ["ft", "фут", 0.3048],
] as const;

const MASS = [
  ["g", "г", 1],
  ["kg", "кг", 1000],
  ["lb", "фунт", 453.592],
  ["oz", "унция", 28.3495],
] as const;

const DATA = [
  ["b", "Б", 1],
  ["kb", "КБ", 1024],
  ["mb", "МБ", 1024 ** 2],
  ["gb", "ГБ", 1024 ** 3],
] as const;

const TEMP = [
  ["C", "°C"],
  ["F", "°F"],
  ["K", "K"],
] as const;

const CURRENCIES = [
  ["USD", "USD"],
  ["EUR", "EUR"],
  ["RUB", "RUB"],
  ["GBP", "GBP"],
  ["CNY", "CNY"],
  ["TRY", "TRY"],
] as const;

const GROUPS = [
  ["length", "длина"],
  ["mass", "масса"],
  ["temp", "°C"],
  ["data", "данные"],
  ["currency", "валюта"],
] as const;

const PRESETS = [5, 15, 25, 45] as const;

// .app отвечает 301 на .dev без CORS, и браузер этот редирект не читает.
const RATE_URLS = [
  "https://open.er-api.com/v6/latest/USD",
  "https://api.frankfurter.dev/v1/latest?from=USD",
] as const;

type UnitGroup = (typeof GROUPS)[number][0];

type Row = {
  id: number;
  amount: string;
  group: UnitGroup;
  from: string;
  to: string;
};

type RateBook = Record<string, number>;

type Props = {
  timer: TimerState;
  showTimer: boolean;
  showUnits: boolean;
  onTimer: (next: TimerState) => void;
};

const ghostButton =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink";

const solidButton =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

const fieldClass =
  "rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

export function ToolsView({ timer, showTimer, showUnits, onTimer }: Props) {
  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {showTimer && <TimerCard timer={timer} onTimer={onTimer} />}
      {showUnits && <UnitsCard />}
    </div>
  );
}

function TimerCard({ timer, onTimer }: { timer: TimerState; onTimer: (next: TimerState) => void }) {
  const [customMinutes, setCustomMinutes] = useState("");
  const [customError, setCustomError] = useState("");
  const progress =
    timer.total > 0 ? Math.max(0, Math.min(100, ((timer.total - timer.remaining) / timer.total) * 100)) : 0;

  const applyMinutes = (minutes: number) => {
    if (timer.running) return;
    const seconds = minutes * 60;
    setCustomError("");
    onTimer({
      ...timer,
      running: false,
      endsAt: null,
      remaining: seconds,
      total: seconds,
      label: `${minutes} мин`,
    });
  };

  const applyCustom = () => {
    if (timer.running) return;
    const raw = customMinutes.trim();
    const minutes = Number(raw);
    if (!/^\d{1,3}$/.test(raw) || minutes < 1 || minutes > 180) {
      setCustomError("От 1 до 180 минут");
      return;
    }
    applyMinutes(minutes);
  };

  return (
    <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
      <div className="flex items-baseline justify-between gap-3 px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted !px-0">
        <span>таймер</span>
        <span className="text-faint">{timer.label}</span>
      </div>
      <p className="m-0 font-mono text-[48px] font-[420] leading-[0.92] tracking-[-0.05em] text-ink tabular-nums">
        {clock(timer.remaining)}
      </p>
      <div className="meter mt-3">
        <i style={{ width: `${progress}%` }} />
      </div>
      <div className="mt-3 flex flex-wrap gap-2">
        {PRESETS.map((minutes) => (
          <button
            key={minutes}
            className={`${ghostButton} aria-pressed:bg-raised aria-pressed:text-ink`}
            aria-pressed={timer.total === minutes * 60}
            disabled={timer.running}
            onClick={() => applyMinutes(minutes)}
          >
            {minutes} мин
          </button>
        ))}
      </div>
      <div className="mt-3 flex items-center gap-2">
        <input
          className={`${fieldClass} w-24 disabled:opacity-[0.45]`}
          inputMode="numeric"
          min={1}
          max={180}
          placeholder="1–180"
          value={customMinutes}
          disabled={timer.running}
          onChange={(event) => {
            setCustomMinutes(event.target.value);
            setCustomError("");
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") applyCustom();
          }}
        />
        <button className={ghostButton} disabled={timer.running} onClick={applyCustom}>
          Задать
        </button>
      </div>
      {customError && <p className="mt-2 text-[12px] text-muted">{customError}</p>}
      <div className="mt-3 flex gap-2">
        <button
          className={solidButton}
          onClick={() => {
            if (timer.running) {
              onTimer({ ...timer, running: false, endsAt: null });
              return;
            }
            onTimer({
              ...timer,
              running: true,
              endsAt: Date.now() + timer.remaining * 1000,
            });
          }}
        >
          {timer.running ? "Пауза" : "Старт"}
        </button>
        <button
          className={ghostButton}
          onClick={() => onTimer({ ...timer, running: false, endsAt: null, remaining: timer.total })}
        >
          Сброс
        </button>
      </div>
    </section>
  );
}

function UnitsCard() {
  const [rows, setRows] = useState<Row[]>([{ id: 1, amount: "1", group: "length", from: "m", to: "cm" }]);
  const nextId = useRef(2);
  const [rates, setRates] = useState<RateBook | null>(cachedRates);
  const [rateError, setRateError] = useState(cachedRateError);
  const wantsRates = rows.some((row) => row.group === "currency");

  useEffect(() => {
    if (!wantsRates) return;
    let alive = true;
    void ensureRates().then(() => {
      if (!alive) return;
      setRates(cachedRates);
      setRateError(cachedRateError);
    });
    return () => {
      alive = false;
    };
  }, [wantsRates]);

  const addRow = () => {
    const id = nextId.current;
    nextId.current += 1;
    setRows((current) => [...current, { id, amount: "1", group: "length", from: "m", to: "cm" }]);
  };

  const removeRow = (id: number) => {
    setRows((current) => (current.length < 2 ? current : current.filter((row) => row.id !== id)));
  };

  const patchRow = (id: number, patch: Partial<Row>) => {
    setRows((current) => current.map((row) => (row.id === id ? { ...row, ...patch } : row)));
  };

  return (
    <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
      <div className="mb-3 flex items-center justify-between gap-3">
        <h2 className="m-0 text-[13px] tracking-tight text-ink">Единицы</h2>
        <button className={ghostButton} onClick={addRow}>
          Ещё замер
        </button>
      </div>
      {wantsRates && rateError && <p className="mb-3 text-[12px] text-muted">{rateError}</p>}
      <div className="flex flex-col gap-3">
        {rows.map((row, index) => (
          <div key={row.id} className={index > 0 ? "border-t border-line pt-3" : undefined}>
            <div className="mb-3 flex w-full gap-0.5 rounded-[10px] bg-surface p-0.5">
              {GROUPS.map(([id, label]) => (
                <button
                  key={id}
                  className="flex-1 rounded-lg border-0 bg-transparent px-1.5 py-1.5 text-[12px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                  aria-pressed={row.group === id}
                  onClick={() => {
                    const next = defaults(id);
                    patchRow(row.id, { group: id, from: next.from, to: next.to });
                  }}
                >
                  {label}
                </button>
              ))}
            </div>
            <div className="flex items-center gap-2">
              <input
                className={`${fieldClass} w-full min-w-0`}
                inputMode="decimal"
                value={row.amount}
                onChange={(event) => patchRow(row.id, { amount: event.target.value })}
              />
              <UnitSelect
                value={row.from}
                options={optionsFor(row.group)}
                onChange={(from) => patchRow(row.id, { from })}
              />
              <UnitSelect
                value={row.to}
                options={optionsFor(row.group)}
                onChange={(to) => patchRow(row.id, { to })}
              />
            </div>
            <div className="mt-3 flex items-baseline justify-between gap-3">
              <p className="m-0 font-mono text-[22px] tracking-tight text-ink">
                {convert(row, rates, rateError)}
              </p>
              {rows.length > 1 && (
                <button className={`${ghostButton} shrink-0`} onClick={() => removeRow(row.id)}>
                  Убрать
                </button>
              )}
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}

function UnitSelect({
  value,
  options,
  onChange,
}: {
  value: string;
  options: readonly (readonly [string, string])[];
  onChange: (value: string) => void;
}) {
  return (
    <select
      className={`${fieldClass} w-full min-w-0`}
      value={value}
      onChange={(event) => onChange(event.target.value)}
    >
      {options.map(([id, label]) => (
        <option key={id} value={id}>
          {label}
        </option>
      ))}
    </select>
  );
}

function defaults(group: UnitGroup): { from: string; to: string } {
  if (group === "mass") return { from: "kg", to: "lb" };
  if (group === "data") return { from: "mb", to: "gb" };
  if (group === "temp") return { from: "C", to: "F" };
  if (group === "currency") return { from: "USD", to: "EUR" };
  return { from: "m", to: "cm" };
}

function optionsFor(group: UnitGroup): readonly (readonly [string, string])[] {
  if (group === "temp") return TEMP;
  if (group === "currency") return CURRENCIES;
  const table = group === "mass" ? MASS : group === "data" ? DATA : LENGTH;
  return table.map(([id, label]): readonly [string, string] => [id, label]);
}

function convert(row: Row, rates: RateBook | null, rateError: string): string {
  const value = Number(row.amount.replace(",", "."));
  if (!Number.isFinite(value)) return "—";
  if (row.group === "currency") return convertCurrency(value, row.from, row.to, rates, rateError);
  if (row.group === "temp") return trim(convertTemp(value, row.from, row.to));
  const table = row.group === "mass" ? MASS : row.group === "data" ? DATA : LENGTH;
  const fromFactor = table.find(([id]) => id === row.from)?.[2] ?? 1;
  const toFactor = table.find(([id]) => id === row.to)?.[2] ?? 1;
  return trim((value * fromFactor) / toFactor);
}

function convertCurrency(value: number, from: string, to: string, rates: RateBook | null, rateError: string): string {
  if (rateError) return "—";
  if (!rates) return "…";
  const fromRate = rates[from];
  const toRate = rates[to];
  if (isNil(fromRate) || isNil(toRate)) return `нет курса ${isNil(fromRate) ? from : to}`;
  return trim((value / fromRate) * toRate);
}

function convertTemp(value: number, from: string, to: string): number {
  const celsius = from === "C" ? value : from === "F" ? ((value - 32) * 5) / 9 : value - 273.15;
  if (to === "C") return celsius;
  if (to === "F") return (celsius * 9) / 5 + 32;
  return celsius + 273.15;
}

function trim(value: number) {
  return String(Math.round(value * 1e6) / 1e6);
}

let cachedRates: RateBook | null = null;
let cachedRateError = "";
let ratesRequest: Promise<void> | null = null;

function ensureRates(): Promise<void> {
  if (cachedRates || cachedRateError) return Promise.resolve();
  if (!ratesRequest) {
    ratesRequest = pullRates()
      .then((book) => {
        cachedRates = book;
      })
      .catch((reason: unknown) => {
        cachedRateError = rateFailure(reason);
      });
  }
  return ratesRequest;
}

async function pullRates(): Promise<RateBook> {
  let failure: unknown = new Error("Курсы не загрузились");
  for (const url of RATE_URLS) {
    try {
      const response = await fetch(url);
      if (!response.ok) throw new Error(`Курсы не загрузились (${response.status})`);
      return readRateBook(await response.json());
    } catch (reason) {
      failure = reason;
    }
  }
  throw failure;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return isPlainObject(value);
}

function readRateBook(body: unknown): RateBook {
  if (!isRecord(body)) throw new Error("Курсы не пришли");
  const rates = body.rates;
  if (!isRecord(rates)) throw new Error("Курсы не пришли");
  const book: RateBook = { USD: 1 };
  for (const code of ["EUR", "RUB", "GBP", "CNY", "TRY"]) {
    const value = rates[code];
    if (isNumber(value) && Number.isFinite(value) && value > 0) book[code] = value;
  }
  if (Object.keys(book).length < 2) throw new Error("Курсы не пришли");
  return book;
}

function rateFailure(reason: unknown): string {
  if (reason instanceof Error && reason.message.startsWith("Курсы")) return reason.message;
  return "Курсы не загрузились";
}
