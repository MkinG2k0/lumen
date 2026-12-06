import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { isArray, isFiniteNumber } from "@shared/lib/guards";
import type { UpsStatus } from "@shared/model/types";

/** Как pollinterval драйвера NUT. Протокол 3493 только отвечает на LIST VAR, подписки нет. */
export const UPS_POLL_MS = 5_000;
const KEEP_MS = 12 * 60 * 60 * 1000;
const FLUSH_MS = 30_000;
const GAP_MS = UPS_POLL_MS * 4;
const MAX_SAMPLES = 8_640;
const STORE_KEY = "lumen.ups.samples";

export type UpsSample = {
  at: number;
  charge: number;
  input: number | null;
  output: number | null;
  frequency: number | null;
  voltage: number | null;
  load: number | null;
  watts: number | null;
  temperature: number | null;
};

type Row = [
  number,
  number,
  number | null,
  number | null,
  number | null,
  number | null,
  number | null,
  number | null,
  number | null,
];

const listeners = new Set<() => void>();
let samples: UpsSample[] = [];
let live: UpsStatus | null = null;
let loaded = false;
let started = false;
let polling = false;
let lastFlush = 0;
let flushScheduled = false;
let pollMs = UPS_POLL_MS;
let timer = 0;

export function setUpsPollMs(ms: number) {
  if (!Number.isFinite(ms)) return;
  pollMs = Math.min(60_000, Math.max(1_000, Math.round(ms)));
  if (started && !desktop()) arm();
}

export function readUpsSamples(): UpsSample[] {
  ensureLoaded();
  return samples;
}

export function readUpsLive(): UpsStatus | null {
  return live;
}

export function subscribeUps(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function startUpsSampler() {
  if (started || typeof window === "undefined") return;
  started = true;
  ensureLoaded();
  window.addEventListener("pagehide", flush);
  if (desktop()) {
    void refreshUpsNow();
    void listen<UpsStatus | null>("ups-status", (event) => {
      applyIncoming(event.payload);
    });
    return;
  }
  void tick();
}

export async function refreshUpsNow(): Promise<void> {
  if (typeof window === "undefined") return;
  ensureLoaded();
  try {
    const status = await api.upsStatus();
    applyIncoming(status);
  } catch {
    if (live == null) applyIncoming(null);
  }
}

export function trimUpsSamples(list: UpsSample[], now: number): UpsSample[] {
  const cutoff = now - KEEP_MS;
  const fresh = list.filter((sample) => sample.at >= cutoff);
  const capped = fresh.length > MAX_SAMPLES ? fresh.slice(-MAX_SAMPLES) : fresh;
  return capped.length === list.length ? list : capped;
}

export { GAP_MS as UPS_GAP_MS };

function applyIncoming(status: UpsStatus | null) {
  live = status;
  if (status) remember(status, Date.now());
  notify();
}

function tick() {
  if (polling) return;
  polling = true;
  void api
    .upsStatus()
    .then((status) => {
      applyIncoming(status);
    })
    .catch(() => {
      applyIncoming(null);
    })
    .finally(() => {
      polling = false;
      if (started && !desktop()) arm();
    });
}

function arm() {
  window.clearTimeout(timer);
  timer = window.setTimeout(() => {
    void tick();
  }, pollMs);
}

function remember(status: UpsStatus, at: number) {
  const candidate = toSample(status, at);
  const previous = samples[samples.length - 1];
  if (previous) {
    const elapsed = at - previous.at;
    if (elapsed < 1_000) return;
    if (elapsed < UPS_POLL_MS && sameMetrics(previous, candidate)) return;
  }
  samples = trimUpsSamples([...samples, candidate], at);
  if (at - lastFlush >= FLUSH_MS) scheduleFlush();
}

function sameMetrics(a: UpsSample, b: UpsSample): boolean {
  return (
    a.charge === b.charge &&
    a.input === b.input &&
    a.output === b.output &&
    a.frequency === b.frequency &&
    a.voltage === b.voltage &&
    a.load === b.load &&
    a.watts === b.watts &&
    a.temperature === b.temperature
  );
}

function toSample(status: UpsStatus, at: number): UpsSample {
  return {
    at,
    charge: status.charge,
    input: round1(status.inputVoltage),
    output: round1(status.outputVoltage),
    frequency: round1(status.frequency),
    voltage: round1(status.voltage),
    load: status.load,
    watts: status.watts,
    temperature: round1(status.temperature),
  };
}

function scheduleFlush() {
  if (flushScheduled || typeof window === "undefined") return;
  flushScheduled = true;
  if (typeof window.requestIdleCallback === "function") {
    window.requestIdleCallback(() => flush(), { timeout: 2_000 });
  } else {
    window.setTimeout(flush, 0);
  }
}

function flush() {
  flushScheduled = false;
  const store = storage();
  if (!store) return;
  lastFlush = Date.now();
  try {
    store.setItem(STORE_KEY, JSON.stringify(samples.map(encode)));
  } catch {
    /* квота localStorage — график остаётся в памяти */
  }
}

function ensureLoaded() {
  if (loaded) return;
  loaded = true;
  const store = storage();
  if (!store) return;
  try {
    const raw = store.getItem(STORE_KEY);
    if (!raw) return;
    const parsed: unknown = JSON.parse(raw);
    if (!isArray(parsed)) return;
    const restored = parsed.map(decode).filter((sample) => sample != null);
    samples = trimUpsSamples(restored, Date.now());
  } catch {
    samples = [];
  }
}

function encode(sample: UpsSample): Row {
  return [
    sample.at,
    sample.charge,
    sample.input,
    sample.output,
    sample.frequency,
    sample.voltage,
    sample.load,
    sample.watts,
    sample.temperature,
  ];
}

function decode(value: unknown): UpsSample | null {
  if (!isArray(value) || value.length < 8) return null;
  const at = value[0];
  const charge = value[1];
  if (!isFiniteNumber(at) || !isFiniteNumber(charge)) return null;
  return {
    at,
    charge,
    input: optionalNumber(value[2]),
    output: optionalNumber(value[3]),
    frequency: optionalNumber(value[4]),
    voltage: optionalNumber(value[5]),
    load: optionalNumber(value[6]),
    watts: optionalNumber(value[7]),
    temperature: optionalNumber(value[8]),
  };
}

function optionalNumber(value: unknown): number | null {
  if (value == null) return null;
  return isFiniteNumber(value) ? value : null;
}

function round1(value: number | null): number | null {
  if (value == null || !Number.isFinite(value)) return null;
  return Math.round(value * 10) / 10;
}

function notify() {
  for (const listener of listeners) listener();
}

function storage(): Storage | null {
  if (typeof window === "undefined") return null;
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}
