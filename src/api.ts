import { invoke } from "@tauri-apps/api/core";
import isString from "lodash/isString";

import type { Clip, CursorStatus, GrokUsage, KeyStatus, MachineStats, Note, OcrResult, Snippet } from "./types";

export function desktop(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const sampleClips: Clip[] = [
  {
    id: "a",
    kind: "text",
    text: "Собрать панель так, чтобы она появлялась сверху и не спорила с тем, что уже на экране.",
    pinned: true,
    createdAt: Date.now() - 60_000,
  },
  {
    id: "b",
    kind: "text",
    text: "Alt+V открывает буфер. Alt+X прячет окно.",
    pinned: false,
    createdAt: Date.now() - 3_600_000,
  },
];

const sampleNotes: Note[] = [
  { id: "n", text: "Проверить перевод снимка на русском интерфейсе Windows.", createdAt: Date.now() },
];

const sampleSnippets: Snippet[] = [
  { id: "s", title: "адрес", body: "hello@example.com", createdAt: Date.now() },
];

const sampleStats: MachineStats = {
  cpu: 18,
  cpuTemp: 42,
  cpuWatts: 36,
  cpuMhz: 4800,
  cores: [22, 18, 40, 12, 9, 15, 11, 8],
  memUsed: 12_400_000_000,
  memTotal: 32_000_000_000,
  gpuName: "Видеокарта",
  gpuLoad: 26,
  gpuTemp: 36,
  gpuWatts: 34,
  gpuMemUsed: 1_500_000_000,
  gpuMemTotal: 16_000_000_000,
  gpuMhz: 1005,
  uptimeSecs: 36_000,
};

const sampleUsage: GrokUsage = {
  usedPercent: 36,
  periodEnd: "2026-11-26T00:00:00Z",
  products: [
    { name: "Cursor", percent: 36 },
    { name: "GrokBot", percent: 0 },
  ],
  extraUsd: 0,
  extraCapUsd: null,
  creditUsd: 0,
};

const sampleKey: KeyStatus = { saved: true, hint: "••••demo" };

const sampleCursor: CursorStatus = {
  running: true,
  processCount: 6,
  memoryMb: 980,
  plan: "premium",
  subscription: "active",
  autoPercent: 42,
  apiPercent: 18,
  totalPercent: 36,
  unlimited: false,
  cycleEnd: null,
  onDemand: "выключен",
  note: "Пример для предпросмотра в браузере. В окне Lumen здесь будут данные этой машины.",
};

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw new Error(isString(error) ? error : "Команда не выполнилась");
  }
}

export const api = {
  clips: () => (desktop() ? call<Clip[]>("clipboard_list") : Promise.resolve(sampleClips)),
  copyClip: (id: string) => call<void>("clipboard_copy", { id }),
  pasteClip: (id: string) => call<void>("clipboard_paste", { id }),
  pinClip: (id: string) => call<Clip[]>("clipboard_pin", { id }),
  removeClip: (id: string) => call<Clip[]>("clipboard_remove", { id }),
  clearClips: () => call<Clip[]>("clipboard_clear"),
  writeText: (text: string) =>
    desktop() ? call<void>("clipboard_write", { text }) : navigator.clipboard.writeText(text),
  notes: () => (desktop() ? call<Note[]>("notes_list") : Promise.resolve(sampleNotes)),
  addNote: (text: string) =>
    desktop() ? call<Note[]>("notes_add", { text }) : Promise.resolve([{ id: "new", text, createdAt: Date.now() }, ...sampleNotes]),
  deleteNote: (id: string) => call<Note[]>("notes_delete", { id }),
  snippets: () => (desktop() ? call<Snippet[]>("snippets_list") : Promise.resolve(sampleSnippets)),
  addSnippet: (title: string, body: string) =>
    desktop()
      ? call<Snippet[]>("snippets_add", { title, body })
      : Promise.resolve([{ id: "new", title, body, createdAt: Date.now() }, ...sampleSnippets]),
  deleteSnippet: (id: string) => call<Snippet[]>("snippets_delete", { id }),
  translate: (text: string, source: string, target: string) =>
    call<string>("translate_text", { text, source, target }),
  beginCapture: () => call<void>("capture_begin"),
  recognize: (region: { x: number; y: number; width: number; height: number }) =>
    call<OcrResult>("capture_recognize", { region }),
  cancelCapture: () => call<void>("capture_cancel"),
  cursor: (force = false) =>
    desktop() ? call<CursorStatus>("cursor_status", { force }) : Promise.resolve(sampleCursor),
  keyStatus: () => (desktop() ? call<KeyStatus>("grok_key_status") : Promise.resolve(sampleKey)),
  saveKey: (key: string) => call<KeyStatus>("grok_key_save", { key }),
  clearKey: () => call<KeyStatus>("grok_key_clear"),
  importKey: () => call<KeyStatus>("grok_key_import"),
  grokUsage: () => (desktop() ? call<GrokUsage>("grok_usage") : Promise.resolve(sampleUsage)),
  stats: () => (desktop() ? call<MachineStats>("stats_now") : Promise.resolve(sampleStats)),
  hide: () => (desktop() ? call<void>("hide_window") : Promise.resolve()),
  show: (mode: string) => (desktop() ? call<void>("show_window", { mode }) : Promise.resolve()),
  status: () =>
    desktop()
      ? call<{ shortcutError: string | null }>("app_status")
      : Promise.resolve({ shortcutError: null }),
};
