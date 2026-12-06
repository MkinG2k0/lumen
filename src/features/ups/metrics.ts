import type { UpsSample } from "@shared/lib/ups-history";
import type { UpsStatus } from "@shared/model/types";

export type UpsMetric = {
  id: string;
  label: string;
  short: string;
  pick: (sample: UpsSample) => number | null;
  live: (status: UpsStatus) => string;
  format: (value: number) => string;
  extra?: (status: UpsStatus) => string | null;
};

export const UPS_METRICS: UpsMetric[] = [
  {
    id: "input",
    label: "Входное напряжение",
    short: "Вход",
    pick: (sample) => sample.input,
    live: (status) => volts(status.inputVoltage),
    format: (value) => volts(value),
  },
  {
    id: "frequency",
    label: "Частота",
    short: "Частота",
    pick: (sample) => sample.frequency,
    live: (status) => status.frequency == null ? "—" : `${Math.round(status.frequency)} Гц`,
    format: (value) => `${round(value)} Гц`,
  },
  {
    id: "output",
    label: "Выходное напряжение",
    short: "Выход",
    pick: (sample) => sample.output,
    live: (status) => volts(status.outputVoltage),
    format: (value) => volts(value),
  },
  {
    id: "battery",
    label: "Напряжение батареи",
    short: "Батарея",
    pick: (sample) => sample.voltage,
    live: (status) => status.voltage == null ? "—" : `${Math.round(status.voltage)} В`,
    format: (value) => `${round(value)} В`,
  },
  {
    id: "charge",
    label: "Заряд батареи",
    short: "Заряд",
    pick: (sample) => sample.charge,
    live: (status) => `${status.charge} %`,
    format: (value) => `${Math.round(value)} %`,
  },
  {
    id: "load",
    label: "Нагрузка",
    short: "Нагрузка",
    pick: (sample) => sample.load,
    live: (status) =>
      status.load == null ? "—" : `${status.load} %${status.watts == null ? "" : ` · ${status.watts} Вт`}`,
    format: (value) => `${Math.round(value)} %`,
  },
];

function volts(value: number | null | undefined) {
  if (value == null || !Number.isFinite(value)) return "—";
  return `${Math.round(value)} В`;
}

function round(value: number) {
  const rounded = Math.round(value * 10) / 10;
  return Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
}
