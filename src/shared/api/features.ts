import type {
  AiConfigStatus,
  AudioSnapshot,
  ChatThread,
  ChatTurn,
  Clip,
  CursorStatus,
  DebugSnapshot,
  DeviceBattery,
  UpsStatus,
  GrokUsage,
  KeyStatus,
  KillResult,
  MachineStats,
  Note,
  ObsidianNote,
  OcrResult,
} from "@shared/model/types";
import { call, desktop } from "./client";
import {
  browserDelete,
  browserNew,
  browserSend,
  readChats,
  sampleAi,
  sampleAudioSnapshot,
  sampleClips,
  sampleCursor,
  sampleDebug,
  sampleDevices,
  sampleUps,
  sampleKey,
  sampleNotes,
  sampleStats,
  sampleUsage,
} from "./mocks";

export const featuresApi = {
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
    desktop()
      ? call<ChatTurn>("chats_send", { id, text, images })
      : Promise.resolve(browserSend(id, text, images)),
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
  devices: () =>
    desktop() ? call<DeviceBattery[]>("devices_battery") : Promise.resolve(sampleDevices),
  upsStatus: () =>
    desktop() ? call<UpsStatus | null>("ups_status") : Promise.resolve(sampleUps),
  upsCommand: (command: string, arg?: string) =>
    desktop()
      ? call<string>("ups_command", { command, arg: arg ?? null })
      : Promise.resolve("Команда выполнена (превью)"),
  upsSetVar: (name: string, value: string) =>
    desktop()
      ? call<string>("ups_set_var", { name, value })
      : Promise.resolve("Значение сохранено (превью)"),
  removeDevice: (id: string) =>
    desktop()
      ? call<DeviceBattery[]>("devices_remove", { id })
      : Promise.resolve(sampleDevices.filter((device) => device.id !== id)),
  audioSnapshot: () =>
    desktop()
      ? call<AudioSnapshot>("audio_snapshot")
      : Promise.resolve(sampleAudioSnapshot),
  audioSetDevice: (id: string) =>
    desktop() ? call<void>("audio_set_device", { id }) : Promise.resolve(),
  audioSetLevel: (id: string, level: number) =>
    desktop() ? call<void>("audio_set_level", { id, level }) : Promise.resolve(),
  audioSetMuted: (id: string, muted: boolean) =>
    desktop() ? call<void>("audio_set_muted", { id, muted }) : Promise.resolve(),
};
