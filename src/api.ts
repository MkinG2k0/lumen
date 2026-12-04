import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import isString from "lodash/isString";

import {
  defaultLayout,
  type PanelLayout,
  type PanelLive,
  type ProfileBundle,
  type ProfileIndex,
  type PanelPortInfo,
  type PanelStreamStatus,
  type PanelWifiConfig,
} from "./panel";
import { defaultDock, type DockLive, type DockPrefs, type DockSnapshot } from "./features/taskbar/model";
import { DEFAULT_AI_ENDPOINT, defaultFeatures, defaultUiTheme, type AiConfigStatus, type AudioSnapshot, type ChatThread, type ChatTurn, type Clip, type ClipboardLayout, type CursorStatus, type DebugSnapshot, type DeviceBattery, type FeatureId, type Features, type GrokUsage, type KeyStatus, type KillResult, type MachineStats, type Note, type ObsidianNote, type OcrResult, type UiTheme, type WindowPrefs } from "./types";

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
  cpuName: "Intel Core i7-14700KF",
  cpuTemp: 42,
  cpuWatts: 36,
  cpuMhz: 4800,
  cores: [
    22, 18, 40, 12, 9, 15, 11, 8, 30, 6, 14, 20, 4, 28, 10, 16, 12, 8, 6, 18, 5, 9, 11, 7,     14, 3, 8, 22,
  ],
  coreKinds: [],
  memUsed: 12_400_000_000,
  memTotal: 32_000_000_000,
  gpuName: "NVIDIA GeForce RTX 4080 SUPER",
  gpuLoad: 26,
  gpuTemp: 36,
  gpuWatts: 34,
  gpuMemUsed: 1_500_000_000,
  gpuMemTotal: 16_000_000_000,
  gpuMhz: 1005,
  uptimeSecs: 36_000,
  nodeMem: 1_840_000_000,
  nodeTop: [
    { name: "Vite", cpu: 0, memory: 920_000_000, gpu: 0, gpuMem: 0 },
    { name: "TypeScript", cpu: 0, memory: 640_000_000, gpu: 0, gpuMem: 0 },
    { name: "ESLint", cpu: 0, memory: 180_000_000, gpu: 0, gpuMem: 0 },
    { name: "Playwright", cpu: 0, memory: 96_000_000, gpu: 0, gpuMem: 0 },
  ],
  cpuTop: [
    { name: "Cursor", cpu: 11, memory: 0, gpu: 0, gpuMem: 0 },
    { name: "Chrome", cpu: 6, memory: 0, gpu: 0, gpuMem: 0 },
    { name: "Signalrgb", cpu: 3, memory: 0, gpu: 0, gpuMem: 0 },
    { name: "Discord", cpu: 2, memory: 0, gpu: 0, gpuMem: 0 },
  ],
  ramTop: [
    { name: "Chrome", cpu: 0, memory: 4_200_000_000, gpu: 0, gpuMem: 0 },
    { name: "Cursor", cpu: 0, memory: 2_100_000_000, gpu: 0, gpuMem: 0 },
    { name: "Browser", cpu: 0, memory: 1_400_000_000, gpu: 0, gpuMem: 0 },
    { name: "Telegram", cpu: 0, memory: 680_000_000, gpu: 0, gpuMem: 0 },
  ],
  gpuTop: [
    { name: "Chrome", cpu: 0, memory: 0, gpu: 14, gpuMem: 980_000_000 },
    { name: "Cursor", cpu: 0, memory: 0, gpu: 8, gpuMem: 420_000_000 },
    { name: "Nvidia overlay", cpu: 0, memory: 0, gpu: 0, gpuMem: 260_000_000 },
    { name: "Рабочий стол", cpu: 0, memory: 0, gpu: 16, gpuMem: 120_000_000 },
  ],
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

const sampleDebug: DebugSnapshot = {
  version: "0.1.1",
  os: "windows",
  arch: "x86_64",
  pid: 4242,
  root: String.raw`C:\Users\demo\AppData\Roaming\app.lumen.desktop`,
  exePath: String.raw`C:\Users\demo\lumen.exe`,
  openMode: "debug",
  pinned: false,
  closeOutside: false,
  autostart: false,
  hotkeyHints: true,
  theme: "graphite",
  windowW: 460,
  windowH: 640,
  obsidianPath: String.raw`D:\Data\Obsidian Vault`,
  features: Object.entries(defaultFeatures()).map(([id, on]) => ({ id, on })),
  clips: 2,
  notes: 1,
  chats: 0,
  panelLinked: false,
  panelPort: null,
  panelPortPref: null,
  panelHost: "",
  panelFrameErr: null,
  shortcutError: null,
  windows: ["main:visible", "clipboard:hidden", "studio:hidden"],
  lumenProcessCount: 1,
  lumenMemory: 180_000_000,
  lumenCpu: 2.4,
  processes: [
    {
      pid: 4242,
      name: "lumen.exe",
      cpu: 2.4,
      memory: 180_000_000,
      path: String.raw`C:\Users\demo\lumen.exe`,
      selfProcess: true,
    },
  ],
  system: sampleStats,
  logs: [
    { at: Date.now() - 12_000, level: "info", message: "старт Lumen 0.1.1" },
    { at: Date.now() - 2_000, level: "info", message: "snapshot: lumen=1 mem=180000000 cpu=2.4%" },
  ],
  collectedAt: Date.now(),
};

const sampleKey: KeyStatus = { saved: true, hint: "••••demo" };
const sampleAi: AiConfigStatus = {
  saved: false,
  hint: "",
  endpoint: DEFAULT_AI_ENDPOINT,
};

const sampleDevices: DeviceBattery[] = [
  {
    id: "bt:981ca2d97be9",
    name: "AirPods Pro",
    kind: "earbuds",
    percent: 95,
    charging: false,
    source: "airpods",
    connected: true,
    leftPercent: 95,
    rightPercent: 95,
    casePercent: null,
  },
  {
    id: "logi:b042:0:00",
    name: "MX Master 4",
    kind: "mouse",
    percent: 15,
    charging: false,
    source: "logitech",
    connected: true,
  },
  {
    id: "centurion:0af7",
    name: "PRO X 2 LIGHTSPEED",
    kind: "headset",
    percent: 76,
    charging: false,
    source: "logitech",
    connected: true,
  },
  {
    id: "logi:b042:1:00",
    name: "G304 Lightspeed Wireless Gaming Mouse",
    kind: "mouse",
    percent: 90,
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
  addNote: (text: string, image?: string) =>
    desktop()
      ? call<Note[]>("notes_add", { text, image: image ?? null })
      : Promise.resolve([
          {
            id: `n-${Date.now()}`,
            text: text.trim(),
            createdAt: Date.now(),
            ...(image ? { image: `data:image/jpeg;base64,${image}` } : {}),
          },
          ...sampleNotes,
        ]),
  updateNote: (id: string, text: string, opts?: { image?: string; removeImage?: boolean }) =>
    call<Note[]>("notes_update", {
      id,
      text,
      image: opts?.image ?? null,
      removeImage: opts?.removeImage ?? false,
    }),
  deleteNote: (id: string) => call<Note[]>("notes_delete", { id }),
  obsidianList: () =>
    desktop()
      ? call<ObsidianNote[]>("obsidian_list")
      : Promise.resolve([
          {
            path: "Inbox/demo.md",
            name: "demo",
            modifiedAt: Date.now() - 3_600_000,
          },
        ]),
  obsidianRead: (path: string) =>
    desktop()
      ? call<string>("obsidian_read", { path })
      : Promise.resolve("# Demo\n\nПример заметки из браузерного превью.\n\n- пункт\n- ещё"),
  obsidianWrite: (path: string, text: string) =>
    desktop()
      ? call<void>("obsidian_write", { path, text })
      : text.trim()
        ? Promise.resolve()
        : Promise.reject(new Error("Заметка пустая")),
  obsidianAsset: (name: string, fromNote?: string) =>
    desktop()
      ? call<string>("obsidian_asset", { name, fromNote: fromNote ?? null })
      : Promise.resolve(
          "data:image/svg+xml;utf8," +
            encodeURIComponent(
              `<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><rect width="120" height="80" fill="#222"/><text x="12" y="46" fill="#888" font-size="12">${name}</text></svg>`,
            ),
        ),
  obsidianCreateFromText: (text: string, title?: string) =>
    desktop()
      ? call<ObsidianNote>("obsidian_create_from_text", { text, title: title ?? null })
      : Promise.resolve({
          path: `${(title || text.trim().split(/\s+/).slice(0, 4).join(" ") || "clip").slice(0, 40)}.md`,
          name: title || "clip",
          modifiedAt: Date.now(),
        }),
  obsidianFromClip: (id: string, toLast = false) =>
    desktop()
      ? call<ObsidianNote>("obsidian_from_clip", { id, toLast })
      : Promise.resolve({
          path: toLast ? "last.md" : "clip.md",
          name: toLast ? "last" : "clip",
          modifiedAt: Date.now(),
        }),
  translate: (text: string, source: string, target: string) =>
    call<string>("translate_text", { text, source, target }),
  beginCapture: () => call<void>("capture_begin"),
  captureReveal: () => call<void>("capture_reveal"),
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
    desktop() ? call<string>("screen_translate_hotkey_hint") : Promise.resolve(""),
  cursor: (force = false) =>
    desktop() ? call<CursorStatus>("cursor_status", { force }) : Promise.resolve(sampleCursor),
  keyStatus: () => (desktop() ? call<KeyStatus>("grok_key_status") : Promise.resolve(sampleKey)),
  saveKey: (key: string) => call<KeyStatus>("grok_key_save", { key }),
  clearKey: () => call<KeyStatus>("grok_key_clear"),
  importKey: () => call<KeyStatus>("grok_key_import"),
  grokUsage: (force = false) =>
    desktop() ? call<GrokUsage>("grok_usage", { force }) : Promise.resolve(sampleUsage),
  aiConfig: () => (desktop() ? call<AiConfigStatus>("ai_config_status") : Promise.resolve(sampleAi)),
  saveAiConfig: (apiKey: string, endpoint: string) =>
    call<AiConfigStatus>("ai_config_save", { apiKey, endpoint }),
  clearAiConfig: () => call<AiConfigStatus>("ai_config_clear"),
  chats: () => (desktop() ? call<ChatThread[]>("chats_list") : Promise.resolve(readChats())),
  chatNew: () => (desktop() ? call<ChatTurn>("chats_new") : Promise.resolve(browserNew())),
  chatDelete: (id: string) =>
    desktop() ? call<ChatTurn>("chats_delete", { id }) : Promise.resolve(browserDelete(id)),
  chatSend: (id: string, text: string, images: string[]) =>
    desktop() ? call<ChatTurn>("chats_send", { id, text, images }) : Promise.resolve(browserSend(id, text, images)),
  stats: () => (desktop() ? call<MachineStats>("stats_now") : Promise.resolve(sampleStats)),
  statsSnapshot: () =>
    desktop() ? call<MachineStats | null>("stats_snapshot") : Promise.resolve(sampleStats),
  cursorSnapshot: () =>
    desktop() ? call<CursorStatus | null>("cursor_snapshot") : Promise.resolve(sampleCursor),
  grokSnapshot: () =>
    desktop() ? call<GrokUsage | null>("grok_snapshot") : Promise.resolve(sampleUsage),
  debugSnapshot: () =>
    desktop() ? call<DebugSnapshot>("debug_snapshot") : Promise.resolve(sampleDebug),
  debugReport: () =>
    desktop()
      ? call<string>("debug_report")
      : Promise.resolve("Lumen debug (browser mock)\n"),
  debugClearLogs: () => (desktop() ? call<void>("debug_clear_logs") : Promise.resolve()),
  debugLog: (level: string, message: string) =>
    desktop() ? call<void>("debug_log", { level, message }) : Promise.resolve(),
  killNode: () =>
    desktop()
      ? call<KillResult>("kill_node_processes")
      : Promise.resolve({ killed: 0, message: "В браузере процессы не закрываются" }),
  killPort: (port: number) =>
    desktop()
      ? call<KillResult>("kill_port", { port })
      : Promise.resolve({ killed: 0, message: "В браузере порты не закрываются" }),
  killProgram: (name: string) =>
    desktop()
      ? call<KillResult>("kill_program", { name })
      : Promise.resolve({ killed: 1, message: `Закрыт ${name}` }),
  devices: () => (desktop() ? call<DeviceBattery[]>("devices_battery") : Promise.resolve(sampleDevices)),
  removeDevice: (id: string) =>
    desktop()
      ? call<DeviceBattery[]>("devices_remove", { id })
      : Promise.resolve(sampleDevices.filter((device) => device.id !== id)),
  bambuGet: () =>
    desktop()
      ? call<{ host: string; serial: string; code: string }>("bambu_get")
      : Promise.resolve({ host: "", serial: "", code: "" }),
  bambuSave: (host: string, serial: string, code: string) =>
    desktop() ? call<void>("bambu_save", { host, serial, code }) : Promise.resolve(),
  panelLayout: () => (desktop() ? call<PanelLayout>("panel_layout") : Promise.resolve(defaultLayout())),
  panelSave: (layout: PanelLayout) =>
    desktop() ? call<PanelLayout>("panel_save", { layout }) : Promise.resolve(layout),
  panelProfiles: () =>
    desktop()
      ? call<ProfileIndex>("panel_profiles")
      : Promise.resolve({ active: "desk", items: [{ id: "desk", name: "Стол" }] }),
  panelProfileUse: (id: string) =>
    desktop() ? call<PanelLayout>("panel_profile_use", { id }) : Promise.resolve(defaultLayout()),
  panelProfileCreate: (name: string, layout: PanelLayout) =>
    desktop()
      ? call<ProfileBundle>("panel_profile_create", { name, layout })
      : Promise.resolve({ active: "local", items: [{ id: "local", name }], layout }),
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
          feels: -1,
          wind: 4,
          uv: 2,
          devices: [],
          prayer: "05:26,11:37,14:37,16:19,17:42",
          printPct: 42,
          printLeft: 95,
          printName: "крышка",
          printState: "run",
          printNozzle: 215,
          printBed: 58,
          printError: false,
          diskUsed: 400_000_000_000,
          diskTotal: 1_000_000_000_000,
          host: "ПК",
          linked: false,
          frameJpeg: null,
          frameErr: "в браузере снимка с платы нет",
          page: 0,
          streamUrl: null,
          streamSeq: null,
          wifiSsid: null,
        }),
  panelResync: () => (desktop() ? call<void>("panel_resync") : Promise.resolve()),
  panelPorts: () => (desktop() ? call<PanelPortInfo[]>("panel_ports") : Promise.resolve([])),
  panelSetPort: (port: string | null) =>
    desktop() ? call<void>("panel_set_port", { port }) : Promise.resolve(),
  panelGotoPage: (page: number) =>
    desktop() ? call<void>("panel_goto_page", { page }) : Promise.resolve(),
  panelPushFrame: (jpegBase64: string) =>
    desktop() ? call<void>("panel_push_frame", { jpegBase64 }) : Promise.resolve(),
  panelStreamStatus: () =>
    desktop()
      ? call<PanelStreamStatus>("panel_stream_status")
      : Promise.resolve({
          url: "http://127.0.0.1:17865/frame.jpg",
          lanIp: "127.0.0.1",
          port: 17865,
          seq: 0,
          ageMs: null,
          bytes: 0,
          wifi: { ssid: "", pass: "" },
          page: 0,
        }),
  panelWifiGet: () =>
    desktop() ? call<PanelWifiConfig>("panel_wifi_get") : Promise.resolve({ ssid: "", pass: "" }),
  panelWifiSet: (ssid: string, pass: string) =>
    desktop()
      ? call<PanelWifiConfig>("panel_wifi_set", { ssid, pass })
      : Promise.resolve({ ssid, pass }),
  hide: () =>
    desktop()
      ? call<void>("hide_window", { label: getCurrentWindow().label })
      : Promise.resolve(),
  reloadWindow: () => (desktop() ? call<void>("reload_window") : Promise.resolve()),
  show: (mode: string) => (desktop() ? call<void>("show_window", { mode }) : Promise.resolve()),
  /** Компактный попап буфера (как Alt+V). Для режима внутри main — `show("clipboard")`. */
  openClipboardPopup: () =>
    desktop() ? call<void>("open_clipboard_popup") : Promise.resolve(),
  openAudioPopup: () => (desktop() ? call<void>("open_audio_popup") : Promise.resolve()),
  audioSnapshot: () =>
    desktop()
      ? call<AudioSnapshot>("audio_snapshot")
      : Promise.resolve({
          devices: [],
          sessions: [],
          master: 0,
          masterMuted: false,
          followPlug: true,
        }),
  audioSetDevice: (id: string) => (desktop() ? call<void>("audio_set_device", { id }) : Promise.resolve()),
  audioSetLevel: (id: string, level: number) =>
    desktop() ? call<void>("audio_set_level", { id, level }) : Promise.resolve(),
  audioSetMuted: (id: string, muted: boolean) =>
    desktop() ? call<void>("audio_set_muted", { id, muted }) : Promise.resolve(),
  setAudioFollowPlug: (value: boolean) => call<WindowPrefs>("set_audio_follow_plug", { value }),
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
          rememberLastMode: false,
          lastMode: "home",
          w: 460,
          h: 640,
          features: defaultFeatures(),
          obsidianPath: String.raw`D:\Data\Obsidian Vault`,
          obsidianAppendLast: true,
          loadColorApps: false,
          taskbarShown: true,
          winMenu: true,
          dock: defaultDock(),
          theme: defaultUiTheme(),
          clipboardLayout: "grid",
          clipboardCloseOnPaste: true,
          audioFollowPlug: true,
          hotkeys: {},
          welcomed: true,
        }),
  setCloseOutside: (value: boolean) => call<WindowPrefs>("set_close_outside", { value }),
  setRememberLastMode: (value: boolean) => call<WindowPrefs>("set_remember_last_mode", { value }),
  setLastMode: (mode: string) => call<WindowPrefs>("set_last_mode", { mode }),
  setHotkeyHints: (value: boolean) => call<WindowPrefs>("set_hotkey_hints", { value }),
  setHotkey: (action: string, value: string) => call<WindowPrefs>("set_hotkey", { action, value }),
  setTheme: (value: UiTheme) => call<WindowPrefs>("set_theme", { value }),
  setClipboardLayout: (value: ClipboardLayout) =>
    call<WindowPrefs>("set_clipboard_layout", { value }),
  setClipboardCloseOnPaste: (value: boolean) =>
    call<WindowPrefs>("set_clipboard_close_on_paste", { value }),
  setWindowSize: (width: number, height: number) =>
    call<WindowPrefs>("set_window_size", { width, height }),
  setAutostart: (value: boolean) => call<WindowPrefs>("set_autostart", { value }),
  setPinned: (value: boolean) => call<WindowPrefs>("set_pinned", { value }),
  setFeature: (id: FeatureId, value: boolean) => call<WindowPrefs>("set_feature", { id, value }),
  finishWelcome: (features: Features) =>
    desktop()
      ? call<WindowPrefs>("finish_welcome", {
          features: Object.entries(features).map(([id, on]) => ({ id, on })),
        })
      : Promise.resolve({
          closeOutside: false,
          pinned: false,
          autostart: false,
          hotkeyHints: true,
          features,
          welcomed: true,
        }),
  setTaskbarShown: (value: boolean) => call<WindowPrefs>("set_taskbar_shown", { value }),
  setWinMenu: (value: boolean) => call<WindowPrefs>("set_win_menu", { value }),
  setDock: (value: DockPrefs) => call<WindowPrefs>("set_dock", { value }),
  dockBoot: () => call<DockLive>("dock_boot"),
  dockSnapshot: () =>
    desktop()
      ? call<DockSnapshot>("dock_snapshot")
      : Promise.resolve({
          apps: [],
          tray: [],
          lang: "РУС",
          online: true,
          volume: 40,
          muted: false,
          accent: "#EABB39",
          fullscreen: false,
        }),
  dockActivate: (hwnd: string, minimize: boolean) => call<void>("dock_activate", { hwnd, minimize }),
  dockLaunch: (path: string) => call<void>("dock_launch", { path }),
  dockClose: (hwnd: string) => call<void>("dock_close", { hwnd }),
  dockStart: () => call<void>("dock_start"),
  dockSearch: () => call<void>("dock_search"),
  dockTrayClick: (id: string) => call<void>("dock_tray_click", { id }),
  dockPlace: (width: number, height: number, seq: number) =>
    call<number>("dock_place", { width, height, seq }),
  dockReveal: (open: boolean, ms: number) => call<void>("dock_reveal", { open, ms }),
  setObsidianPath: (path: string) => call<WindowPrefs>("set_obsidian_path", { path }),
  setObsidianAppendLast: (value: boolean) =>
    call<WindowPrefs>("set_obsidian_append_last", { value }),
  setLoadColorApps: (value: boolean) =>
    call<WindowPrefs>("set_load_color_apps", { value }),
  status: () =>
    desktop()
      ? call<{ shortcutError: string | null }>("app_status")
      : Promise.resolve({ shortcutError: null }),
};
