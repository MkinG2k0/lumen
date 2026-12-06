import type { UpsSample } from "@shared/lib/ups-history";
import type { UpsPoint } from "@shared/lib/ups-series";
import type { UpsStatus } from "@shared/model/types";

export type UpsMetric = {
  id: string;
  label: string;
  short: string;
  pick: (sample: UpsSample) => number | null;
  pickAux?: (sample: UpsSample) => number | null;
  live: (status: UpsStatus) => string;
  format: (value: number) => string;
  formatPoint?: (value: number, aux?: number) => string;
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
    id: "temperature",
    label: "Температура",
    short: "Температура",
    pick: (sample) => sample.temperature,
    live: (status) => degrees(status.temperature),
    format: (value) => degrees(value),
  },
  {
    id: "load",
    label: "Нагрузка",
    short: "Нагрузка",
    pick: (sample) => sample.load,
    pickAux: (sample) => sample.watts,
    live: (status) =>
      status.load == null ? "—" : `${status.load} %${status.watts == null ? "" : ` · ${status.watts} Вт`}`,
    format: (value) => `${Math.round(value)} %`,
    formatPoint: (value, aux) =>
      aux != null && Number.isFinite(aux)
        ? `${Math.round(value)} % · ${Math.round(aux)} Вт`
        : `${Math.round(value)} %`,
  },
];

export function visibleUpsMetrics(showTemperature: boolean): UpsMetric[] {
  return showTemperature
    ? UPS_METRICS
    : UPS_METRICS.filter((metric) => metric.id !== "temperature");
}

export function formatMetricPoint(metric: UpsMetric, point: UpsPoint): string {
  return metric.formatPoint ? metric.formatPoint(point.value, point.aux) : metric.format(point.value);
}

function degrees(value: number | null | undefined) {
  if (value == null || !Number.isFinite(value)) return "—";
  return `${round(value)} °C`;
}

function volts(value: number | null | undefined) {
  if (value == null || !Number.isFinite(value)) return "—";
  return `${Math.round(value)} В`;
}

function round(value: number) {
  const rounded = Math.round(value * 10) / 10;
  return Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
}
