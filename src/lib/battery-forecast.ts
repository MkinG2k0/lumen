import isArray from "lodash/isArray";
import isFinite from "lodash/isFinite";
import isNumber from "lodash/isNumber";
import isPlainObject from "lodash/isPlainObject";
import isString from "lodash/isString";

import { api } from "../api";

/** localStorage: массив { id, at, percent }, не больше 48 проб на устройство. */
export const BATTERY_SAMPLES_KEY = "lumen.battery.samples";

const MAX_PER_DEVICE = 48;
const MIN_SPAN_MS = 10 * 60 * 1000;
const HOUR_MS = 60 * 60 * 1000;
const SAMPLE_INTERVAL_MS = 60_000;

export type BatterySample = {
  id: string;
  at: number;
  percent: number;
};

type SampledDevice = {
  id: string;
  percent: number | null;
  charging: boolean;
  leftPercent?: number | null;
  rightPercent?: number | null;
  casePercent?: number | null;
};

const listeners = new Set<() => void>();
let samplerStarted = false;
let sampling = false;

export function readBatterySamples(): BatterySample[] {
  try {
    const raw = window.localStorage.getItem(BATTERY_SAMPLES_KEY);
    if (!isString(raw) || raw.length === 0) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!isArray(parsed)) return [];
    return parsed.filter(isBatterySample);
  } catch {
    return [];
  }
}

export function subscribeBatterySamples(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** «заряжается», «≈ 6 ч» / «≈ 6.5 ч», либо null — истории мало или заряд не падает. */
export function batteryCaption(device: SampledDevice, samples: BatterySample[]): string | null {
  if (skipSplitEarbuds(device)) return null;
  if (device.charging) return "заряжается";
  const percent = device.percent;
  if (!isNumber(percent) || !isFinite(percent)) return null;
  const hours = estimateHoursLeft(device.id, percent, samples);
  if (hours == null) return null;
  return formatHoursLeft(hours);
}

/** Один проход сразу и дальше раз в 60 с. Экран устройств свой список обновляет отдельно. */
export function startBatterySampler() {
  if (samplerStarted) return;
  samplerStarted = true;
  sampleOnce();
  window.setInterval(sampleOnce, SAMPLE_INTERVAL_MS);
}

function sampleOnce() {
  if (sampling) return;
  sampling = true;
  void api
    .devices()
    .then((devices) => {
      recordPercents(devices, Date.now());
    })
    .catch(() => undefined)
    .finally(() => {
      sampling = false;
    });
}

/**
 * hoursLeft = currentPercent / dropPerHour.
 * dropPerHour = (oldestPercent − newestPercent) / hours между этими пробами.
 * Нужны ≥2 пробы с промежутком ≥10 мин и падением процента.
 */
function estimateHoursLeft(id: string, currentPercent: number, samples: BatterySample[]): number | null {
  if (!isFinite(currentPercent) || currentPercent < 0) return null;
  let oldest: BatterySample | null = null;
  let newest: BatterySample | null = null;
  for (const sample of samples) {
    if (sample.id !== id) continue;
    if (!oldest || sample.at < oldest.at) oldest = sample;
    if (!newest || sample.at > newest.at) newest = sample;
  }
  if (!oldest || !newest || oldest === newest) return null;
  const spanMs = newest.at - oldest.at;
  if (spanMs < MIN_SPAN_MS) return null;
  const drop = oldest.percent - newest.percent;
  if (drop <= 0) return null;
  const dropPerHour = drop / (spanMs / HOUR_MS);
  if (!isFinite(dropPerHour) || dropPerHour <= 0) return null;
  const hours = currentPercent / dropPerHour;
  if (!isFinite(hours) || hours < 0) return null;
  return hours;
}

function formatHoursLeft(hours: number): string {
  const rounded = Math.round(hours * 10) / 10;
  const text = Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
  return `≈ ${text} ч`;
}

function recordPercents(devices: Array<{ id: string; percent: number | null }>, at: number) {
  const fresh: BatterySample[] = [];
  for (const device of devices) {
    const percent = device.percent;
    if (!isString(device.id) || device.id.length === 0) continue;
    if (!isNumber(percent) || !isFinite(percent)) continue;
    fresh.push({ id: device.id, at, percent });
  }
  if (fresh.length === 0) return;
  const next = trimSamples([...readBatterySamples(), ...fresh]);
  try {
    window.localStorage.setItem(BATTERY_SAMPLES_KEY, JSON.stringify(next));
  } catch {
    return;
  }
  for (const listener of listeners) listener();
}

function trimSamples(samples: BatterySample[]): BatterySample[] {
  const sorted = [...samples].sort((left, right) => left.at - right.at);
  const buckets = new Map<string, BatterySample[]>();
  for (const sample of sorted) {
    const bucket = buckets.get(sample.id);
    if (bucket) bucket.push(sample);
    else buckets.set(sample.id, [sample]);
  }
  const kept: BatterySample[] = [];
  for (const bucket of buckets.values()) {
    const start = Math.max(0, bucket.length - MAX_PER_DEVICE);
    for (let index = start; index < bucket.length; index += 1) {
      const sample = bucket[index];
      if (sample) kept.push(sample);
    }
  }
  return kept;
}

function skipSplitEarbuds(device: SampledDevice): boolean {
  if (isNumber(device.percent) && isFinite(device.percent)) return false;
  return finitePart(device.leftPercent) || finitePart(device.rightPercent) || finitePart(device.casePercent);
}

function finitePart(value: number | null | undefined): boolean {
  return isNumber(value) && isFinite(value);
}

function isBatterySample(value: unknown): value is BatterySample {
  if (!isRecord(value)) return false;
  const id = value.id;
  const at = value.at;
  const percent = value.percent;
  return isString(id) && id.length > 0 && isNumber(at) && isFinite(at) && isNumber(percent) && isFinite(percent);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return isPlainObject(value);
}
