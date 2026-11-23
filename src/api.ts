import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import isString from "lodash/isString";

import { defaultLayout, type PanelLayout, type PanelLive } from "./panel";
import { defaultFeatures, type ChatThread, type ChatTurn, type Clip, type CursorStatus, type DeviceBattery, type FeatureId, type GrokUsage, type KeyStatus, type KillResult, type MachineStats, type Note, type OcrResult, type WindowPrefs } from "./types";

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

const sampleDevices: DeviceBattery[] = [
  {
    id: "logi:b042:0:00",
    name: "MX Master 4",
    kind: "mouse",
    percent: 68,
    charging: false,
    source: "logitech",
    connected: true,
  },
  {
    id: "centurion:0af7",
    name: "PRO X 2 LIGHTSPEED",
    kind: "headset",
    percent: 79,
    charging: false,
    source: "logitech",
    connected: false,
  },
];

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

const CHAT_STORE = "lumen.chats";

function emptyChat(): ChatThread {
  return { id: `c${Date.now().toString(36)}`, title: "Новый", updatedAt: Date.now(), messages: [] };
}

function readChats(): ChatThread[] {
  try {
    const raw = localStorage.getItem(CHAT_STORE);
    if (raw) {
      const parsed = JSON.parse(raw) as ChatThread[];
      if (parsed.length > 0) return parsed;
    }
  } catch {
    /* ниже создаём пустой чат */
  }
  const created = [emptyChat()];
  localStorage.setItem(CHAT_STORE, JSON.stringify(created));
  return created;
}

function writeChats(chats: ChatThread[], activeId: string): ChatTurn {
  const next = chats.length > 0 ? chats : [emptyChat()];
  localStorage.setItem(CHAT_STORE, JSON.stringify(next));
  return { chats: next, activeId: activeId || next[0].id };
}

function browserNew(): ChatTurn {
  const chats = readChats();
  const blank = chats.find((chat) => chat.messages.length === 0);
  if (blank) return { chats, activeId: blank.id };
  const created = emptyChat();
  return writeChats([created, ...chats], created.id);
}

function browserDelete(id: string): ChatTurn {
  const next = readChats().filter((chat) => chat.id !== id);
  const saved = next.length > 0 ? next : [emptyChat()];
  return writeChats(saved, saved[0].id);
}

function browserSend(id: string, text: string, images: string[]): ChatTurn {
  const chats = readChats();
  const chat = chats.find((item) => item.id === id) ?? chats[0];
  const now = Date.now();
  chat.messages.push({ id: `m${now}`, role: "user", text, images, createdAt: now });
  chat.messages.push({
    id: `a${now}`,
    role: "assistant",
    text: "В браузере Grok не отвечает. В окне Lumen чат идёт с ключом из настроек.",
    images: [],
    createdAt: now,
  });
  if (chat.title === "Новый") {
    const line = text.trim().split(/\s+/).join(" ");
    chat.title = (line || (images.length > 0 ? "Фото" : "Новый")).slice(0, 42);
  }
  chat.updatedAt = now;
  return writeChats(chats, chat.id);
}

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
  translate: (text: string, source: string, target: string) =>
    call<string>("translate_text", { text, source, target }),
  beginCapture: () => call<void>("capture_begin"),
  recognize: (region: { x: number; y: number; width: number; height: number }) =>
    call<OcrResult>("capture_recognize", { region }),
  cancelCapture: () => call<void>("capture_cancel"),
  screenTranslateBegin: (purpose: "overlay" | "copy" = "overlay") =>
    call<void>("screen_translate_begin", { purpose }),
  screenTranslateRegion: (region: { x: number; y: number; width: number; height: number }) =>
    call<void>("screen_translate_region", { region }),
  screenTranslateCancel: () => call<void>("screen_translate_cancel"),
  screenTranslateRepeat: () => call<void>("screen_translate_repeat"),
  screenTranslateWatch: () => call<void>("screen_translate_watch"),
  screenHotkeyHint: () =>
    desktop()
      ? call<string>("screen_translate_hotkey_hint")
      : Promise.resolve(
          "Ctrl+Shift+T область · Ctrl+Shift+E копия OCR · Ctrl+Shift+Y повтор · Ctrl+Shift+W наблюдение",
        ),
  cursor: (force = false) =>
    desktop() ? call<CursorStatus>("cursor_status", { force }) : Promise.resolve(sampleCursor),
  keyStatus: () => (desktop() ? call<KeyStatus>("grok_key_status") : Promise.resolve(sampleKey)),
  saveKey: (key: string) => call<KeyStatus>("grok_key_save", { key }),
  clearKey: () => call<KeyStatus>("grok_key_clear"),
  importKey: () => call<KeyStatus>("grok_key_import"),
  grokUsage: () => (desktop() ? call<GrokUsage>("grok_usage") : Promise.resolve(sampleUsage)),
  chats: () => (desktop() ? call<ChatThread[]>("chats_list") : Promise.resolve(readChats())),
  chatNew: () => (desktop() ? call<ChatTurn>("chats_new") : Promise.resolve(browserNew())),
  chatDelete: (id: string) =>
    desktop() ? call<ChatTurn>("chats_delete", { id }) : Promise.resolve(browserDelete(id)),
  chatSend: (id: string, text: string, images: string[]) =>
    desktop() ? call<ChatTurn>("chats_send", { id, text, images }) : Promise.resolve(browserSend(id, text, images)),
  stats: () => (desktop() ? call<MachineStats>("stats_now") : Promise.resolve(sampleStats)),
  killNode: () =>
    desktop()
      ? call<KillResult>("kill_node_processes")
      : Promise.resolve({ killed: 0, message: "В браузере процессы не закрываются" }),
  killPort: (port: number) =>
    desktop()
      ? call<KillResult>("kill_port", { port })
      : Promise.resolve({ killed: 0, message: "В браузере порты не закрываются" }),
  devices: () => (desktop() ? call<DeviceBattery[]>("devices_battery") : Promise.resolve(sampleDevices)),
  removeDevice: (id: string) =>
    desktop()
      ? call<DeviceBattery[]>("devices_remove", { id })
      : Promise.resolve(sampleDevices.filter((device) => device.id !== id)),
  panelLayout: () => (desktop() ? call<PanelLayout>("panel_layout") : Promise.resolve(defaultLayout())),
  panelSave: (layout: PanelLayout) =>
    desktop() ? call<PanelLayout>("panel_save", { layout }) : Promise.resolve(layout),
  openPanelStudio: () => call<void>("open_panel_studio"),
  closePanelStudio: () =>
    desktop() ? call<void>("close_panel_studio") : Promise.resolve(),
  panelLive: () =>
    desktop()
      ? call<PanelLive>("panel_live")
      : Promise.resolve({
          temp: 2,
          condition: "облачно",
          place: "Москва",
          humidity: 70,
          diskUsed: 400_000_000_000,
          diskTotal: 1_000_000_000_000,
          host: "ПК",
          linked: false,
          frameJpeg: null,
          frameErr: "в браузере снимка с платы нет",
        }),
  hide: () => (desktop() ? call<void>("hide_window") : Promise.resolve()),
  show: (mode: string) => (desktop() ? call<void>("show_window", { mode }) : Promise.resolve()),
  holdDismiss: (hold: boolean) =>
    desktop() ? call<void>("hold_dismiss", { hold }) : Promise.resolve(),
  dragWindow: () => (desktop() ? getCurrentWindow().startDragging() : Promise.resolve()),
  focusWindow: () => (desktop() ? getCurrentWindow().setFocus() : Promise.resolve()),
  windowPrefs: () =>
    desktop()
      ? call<WindowPrefs>("window_prefs")
      : Promise.resolve({
          closeOutside: false,
          pinned: false,
          autostart: false,
          hotkeyHints: true,
          features: defaultFeatures(),
        }),
  setCloseOutside: (value: boolean) => call<WindowPrefs>("set_close_outside", { value }),
  setHotkeyHints: (value: boolean) => call<WindowPrefs>("set_hotkey_hints", { value }),
  setAutostart: (value: boolean) => call<WindowPrefs>("set_autostart", { value }),
  setPinned: (value: boolean) => call<WindowPrefs>("set_pinned", { value }),
  setFeature: (id: FeatureId, value: boolean) => call<WindowPrefs>("set_feature", { id, value }),
  status: () =>
    desktop()
      ? call<{ shortcutError: string | null }>("app_status")
      : Promise.resolve({ shortcutError: null }),
};
