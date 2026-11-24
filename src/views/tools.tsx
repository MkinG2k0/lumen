import { useMemo, useState } from "react";

import { clock } from "../lib/format";
import type { TimerState } from "../types";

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

type Props = {
  timer: TimerState;
  showTimer: boolean;
  showDropper: boolean;
  showUnits: boolean;
  onTimer: (next: TimerState) => void;
  onPick: () => Promise<string | null>;
};

export function ToolsView({ timer, showTimer, showDropper, showUnits, onTimer, onPick }: Props) {
  const [color, setColor] = useState("#d5ddd0");
  const [colorError, setColorError] = useState("");
  const [amount, setAmount] = useState("1");
  const [group, setGroup] = useState<"length" | "mass" | "temp" | "data">("length");
  const [from, setFrom] = useState("m");
  const [to, setTo] = useState("cm");

  const units = group === "mass" ? MASS : group === "data" ? DATA : LENGTH;
  const converted = useMemo(() => convert(group, amount, from, to), [amount, from, group, to]);
  const progress =
    timer.total > 0 ? Math.max(0, Math.min(100, ((timer.total - timer.remaining) / timer.total) * 100)) : 0;

  return (
    <div className="view-stack">
      {showTimer && (
        <section className="surface">
          <div className="view-summary !px-0">
            <span>таймер</span>
            <span className="text-faint">{timer.label}</span>
          </div>
          <p className="stat text-[40px]">{clock(timer.remaining)}</p>
          <div className="meter mt-3">
            <i style={{ width: `${progress}%` }} />
          </div>
          <div className="mt-3 flex flex-wrap gap-2">
            {[
              [25, "Фокус"],
              [5, "Перерыв"],
              [15, "Длинный перерыв"],
            ].map(([minutes, label]) => (
              <button
                key={label}
                className="soft-btn is-ghost"
                onClick={() =>
                  onTimer({
                    running: false,
                    endsAt: null,
                    remaining: Number(minutes) * 60,
                    total: Number(minutes) * 60,
                    label: String(label),
                  })
                }
              >
                {minutes} мин
              </button>
            ))}
          </div>
          <div className="mt-3 flex gap-2">
            <button
              className="soft-btn"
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
              className="soft-btn is-ghost"
              onClick={() => onTimer({ ...timer, running: false, endsAt: null, remaining: timer.total })}
            >
              Сброс
            </button>
          </div>
        </section>
      )}

      {showDropper && (
        <section className="surface">
          <h2 className="m-0 text-[13px] tracking-tight text-ink">Пипетка</h2>
          <div className="mt-3 flex items-center gap-3">
            <span
              className="h-9 w-9 rounded-[10px] border border-line shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]"
              style={{ background: color }}
            />
            <span className="font-mono text-[13px] text-ink">{color}</span>
            <button
              className="soft-btn ml-auto"
              onClick={() => {
                setColorError("");
                void onPick()
                  .then((next) => {
                    if (next) setColor(next);
                  })
                  .catch((reason: unknown) =>
                    setColorError(reason instanceof Error ? reason.message : "Пипетка не открылась"),
                  );
              }}
            >
              Взять цвет
            </button>
          </div>
          {colorError && <p className="mt-2 text-[12px] text-muted">{colorError}</p>}
        </section>
      )}

      {showUnits && (
        <section className="surface">
          <h2 className="m-0 mb-3 text-[13px] tracking-tight text-ink">Единицы</h2>
          <div className="seg mb-3 w-full">
            {(
              [
                ["length", "длина"],
                ["mass", "масса"],
                ["temp", "°C"],
                ["data", "данные"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                className="flex-1"
                aria-pressed={group === id}
                onClick={() => {
                  setGroup(id);
                  if (id === "length") {
                    setFrom("m");
                    setTo("cm");
                  } else if (id === "mass") {
                    setFrom("kg");
                    setTo("lb");
                  } else if (id === "data") {
                    setFrom("mb");
                    setTo("gb");
                  } else {
                    setFrom("C");
                    setTo("F");
                  }
                }}
              >
                {label}
              </button>
            ))}
          </div>
          <div className="flex items-center gap-2">
            <input
              className="field"
              inputMode="decimal"
              value={amount}
              onChange={(event) => setAmount(event.target.value)}
            />
            {group === "temp" ? (
              <>
                <UnitSelect value={from} options={[["C", "°C"], ["F", "°F"], ["K", "K"]]} onChange={setFrom} />
                <UnitSelect value={to} options={[["C", "°C"], ["F", "°F"], ["K", "K"]]} onChange={setTo} />
              </>
            ) : (
              <>
                <UnitSelect value={from} options={units.map(([id, label]) => [id, label])} onChange={setFrom} />
                <UnitSelect value={to} options={units.map(([id, label]) => [id, label])} onChange={setTo} />
              </>
            )}
          </div>
          <p className="mt-3 font-mono text-[22px] tracking-tight text-ink">{converted}</p>
        </section>
      )}
    </div>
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
    <select className="field" value={value} onChange={(event) => onChange(event.target.value)}>
      {options.map(([id, label]) => (
        <option key={id} value={id}>
          {label}
        </option>
      ))}
    </select>
  );
}

function convert(group: string, amount: string, from: string, to: string) {
  const value = Number(amount.replace(",", "."));
  if (!Number.isFinite(value)) return "—";
  if (group === "temp") {
    const celsius = from === "C" ? value : from === "F" ? ((value - 32) * 5) / 9 : value - 273.15;
    const out = to === "C" ? celsius : to === "F" ? (celsius * 9) / 5 + 32 : celsius + 273.15;
    return trim(out);
  }
  const table = group === "mass" ? MASS : group === "data" ? DATA : LENGTH;
  const fromFactor = table.find(([id]) => id === from)?.[2] ?? 1;
  const toFactor = table.find(([id]) => id === to)?.[2] ?? 1;
  return trim((value * fromFactor) / toFactor);
}

function trim(value: number) {
  return String(Math.round(value * 1e6) / 1e6);
}
