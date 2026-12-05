import { isFiniteNumber, isNil, isPlainObject } from "@shared/lib/guards";

export const LENGTH = [
  ["mm", "мм", 0.001],
  ["cm", "см", 0.01],
  ["m", "м", 1],
  ["km", "км", 1000],
  ["in", "дюйм", 0.0254],
  ["ft", "фут", 0.3048],
] as const;

export const MASS = [
  ["g", "г", 1],
  ["kg", "кг", 1000],
  ["lb", "фунт", 453.592],
  ["oz", "унция", 28.3495],
] as const;

export const DATA = [
  ["b", "Б", 1],
  ["kb", "КБ", 1024],
  ["mb", "МБ", 1024 ** 2],
  ["gb", "ГБ", 1024 ** 3],
] as const;

export const TEMP = [
  ["C", "°C"],
  ["F", "°F"],
  ["K", "K"],
] as const;

export const CURRENCIES = [
  ["USD", "USD"],
  ["EUR", "EUR"],
  ["RUB", "RUB"],
  ["GBP", "GBP"],
  ["CNY", "CNY"],
  ["TRY", "TRY"],
] as const;

export const GROUPS = [
  ["length", "длина"],
  ["mass", "масса"],
  ["temp", "°C"],
  ["data", "данные"],
  ["currency", "валюта"],
] as const;

// .app отвечает 301 на .dev без CORS, и браузер этот редирект не читает.
const RATE_URLS = [
  "https://open.er-api.com/v6/latest/USD",
  "https://api.frankfurter.dev/v1/latest?from=USD",
] as const;

export type UnitGroup = (typeof GROUPS)[number][0];

export type Row = {
  id: number;
  amount: string;
  group: UnitGroup;
  from: string;
  to: string;
};

export type RateBook = Record<string, number>;

export function defaults(group: UnitGroup): { from: string; to: string } {
  if (group === "mass") return { from: "kg", to: "lb" };
  if (group === "data") return { from: "mb", to: "gb" };
  if (group === "temp") return { from: "C", to: "F" };
  if (group === "currency") return { from: "USD", to: "EUR" };
  return { from: "m", to: "cm" };
}

export function optionsFor(group: UnitGroup): readonly (readonly [string, string])[] {
  if (group === "temp") return TEMP;
  if (group === "currency") return CURRENCIES;
  const table = group === "mass" ? MASS : group === "data" ? DATA : LENGTH;
  return table.map(([id, label]): readonly [string, string] => [id, label]);
}

export function convert(row: Row, rates: RateBook | null, rateError: string): string {
  const value = Number(row.amount.replace(",", "."));
  if (!Number.isFinite(value)) return "—";
  if (row.group === "currency") return convertCurrency(value, row.from, row.to, rates, rateError);
  if (row.group === "temp") return trim(convertTemp(value, row.from, row.to));
  const table = row.group === "mass" ? MASS : row.group === "data" ? DATA : LENGTH;
  const fromFactor = table.find(([id]) => id === row.from)?.[2] ?? 1;
  const toFactor = table.find(([id]) => id === row.to)?.[2] ?? 1;
  return trim((value * fromFactor) / toFactor);
}

function convertCurrency(
  value: number,
  from: string,
  to: string,
  rates: RateBook | null,
  rateError: string,
): string {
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

export function getCachedRates(): RateBook | null {
  return cachedRates;
}

export function getCachedRateError(): string {
  return cachedRateError;
}

export function ensureRates(): Promise<void> {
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

function readRateBook(body: unknown): RateBook {
  if (!isPlainObject(body)) throw new Error("Курсы не пришли");
  const rates = body.rates;
  if (!isPlainObject(rates)) throw new Error("Курсы не пришли");
  const book: RateBook = { USD: 1 };
  for (const code of ["EUR", "RUB", "GBP", "CNY", "TRY"]) {
    const value = rates[code];
    if (isFiniteNumber(value) && value > 0) book[code] = value;
  }
  if (Object.keys(book).length < 2) throw new Error("Курсы не пришли");
  return book;
}

function rateFailure(reason: unknown): string {
  if (reason instanceof Error && reason.message.startsWith("Курсы")) return reason.message;
  return "Курсы не загрузились";
}
