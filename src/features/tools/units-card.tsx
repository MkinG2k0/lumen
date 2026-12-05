import { useEffect, useRef, useState } from "react";

import {
  GROUPS,
  convert,
  defaults,
  ensureRates,
  getCachedRateError,
  getCachedRates,
  optionsFor,
  type RateBook,
  type Row,
} from "./units";

const ghostButton =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink";

const fieldClass =
  "rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

export function UnitsCard() {
  const [rows, setRows] = useState<Row[]>([
    { id: 1, amount: "1", group: "length", from: "m", to: "cm" },
  ]);
  const nextId = useRef(2);
  const [rates, setRates] = useState<RateBook | null>(getCachedRates);
  const [rateError, setRateError] = useState(getCachedRateError);
  const wantsRates = rows.some((row) => row.group === "currency");

  useEffect(() => {
    if (!wantsRates) return;
    let alive = true;
    void ensureRates().then(() => {
      if (!alive) return;
      setRates(getCachedRates());
      setRateError(getCachedRateError());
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
