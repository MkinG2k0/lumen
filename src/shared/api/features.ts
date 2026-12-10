import { Channel } from "@tauri-apps/api/core";

import type {
  AiConfigStatus,
  AudioSnapshot,
  ChatThread,
  ChatTurn,
  Clip,
  CursorStatus,
  DebugSnapshot,
  DeviceBattery,
  DispatcherSnapshot,
  FanControlFile,
  FansLiveSnapshot,
  RgbConfig,
  RgbLiveSnapshot,
  DetectedGeo,
  PrayerPrefs,
  PrayerStatus,
  UpsStatus,
  GrokUsage,
  HudConfig,
  HudMonitorInfo,
  HudProcessInfo,
  HudTelemetrySnapshot,
  HwMonSnapshot,
  KeyStatus,
  KillResult,
  MachineStats,
  MediaAction,
  MediaSnapshot,
  CompanionInfo,
  CompanionLiveStatus,
  CompanionMediaItem,
  PcReceivedFile,
  Note,
  ObsidianNote,
  OcrResult,
  PhoneMirrorOptions,
  PhoneStatus,
  PhoneStreamMeta,
  PhoneStreamOptions,
  ScreenshotHistory,
  ScreenshotItem,
  ScreenshotSessionMeta,
  WindowPrefs,
} from "@shared/model/types";
import { call, desktop } from "./client";
import type {
  ConflictingApp,
  DeviceConfig,
  HeadsetState,
  MouseProfile,
  OnboardSummary,
  PeripheralInfo,
  PeripheralsConfig,
} from "@shared/model/peripherals";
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
  sampleFansLive,
  sampleHeadsetState,
  sampleHudMonitors,
  sampleHudProcesses,
  sampleHudTelemetry,
  sampleHwMon,
  sampleMediaSnapshot,
  samplePeripherals,
  samplePrayerPrefs,
  samplePrayerStatus,
  sampleRgbLive,
  sampleUps,
  sampleKey,
  sampleNotes,
  sampleStats,
  sampleUsage,
} from "./mocks";

export const featuresApi = {
  peripherals: () =>
    desktop() ? call<PeripheralInfo[]>("peripherals_list") : Promise.resolve(samplePeripherals),
  peripheralConflicts: () =>
    desktop() ? call<ConflictingApp[]>("peripherals_conflicts") : Promise.resolve([] as ConflictingApp[]),
  peripheralsConfig: () =>
    desktop()
      ? call<PeripheralsConfig>("peripherals_config_get")
      : Promise.resolve({ version: 1, devices: {} } as PeripheralsConfig),
  peripheralsSaveDevice: (device: DeviceConfig) =>
    desktop()
      ? call<PeripheralsConfig>("peripherals_config_save_device", { device })
      : Promise.resolve({ version: 1, devices: { [device.deviceId]: device } }),
  mouseSetDpi: (deviceId: string, dpi: number) =>
    desktop() ? call<void>("peripherals_mouse_set_dpi", { deviceId, dpi }) : Promise.resolve(),
  mouseSetReportRate: (deviceId: string, rateHz: number) =>
    desktop() ? call<void>("peripherals_mouse_set_report_rate", { deviceId, rateHz }) : Promise.resolve(),
  mouseTestHaptic: (deviceId: string, waveform: number) =>
    desktop() ? call<void>("peripherals_mouse_test_haptic", { deviceId, waveform }) : Promise.resolve(),
  mouseReadOnboard: (deviceId: string) =>
    desktop()
      ? call<OnboardSummary>("peripherals_mouse_read_onboard", { deviceId })
      : Promise.resolve({
          onboardMode: true,
          currentProfile: 1,
          profileCount: 1,
          buttonCount: 6,
          reportRateHz: 1000,
          defaultDpiIndex: 1,
          shiftDpiIndex: 0,
          dpiStages: [400, 900, 1600, 3200],
          profileFormat: 3,
          writable: true,
        }),
  mouseWriteOnboard: (deviceId: string, profile: MouseProfile) =>
    desktop()
      ? call<OnboardSummary>("peripherals_mouse_write_onboard", { deviceId, profile })
      : Promise.resolve({
          onboardMode: true,
          currentProfile: 1,
          profileCount: 1,
          buttonCount: 6,
          reportRateHz: profile.reportRate ?? 1000,
          defaultDpiIndex: 1,
          shiftDpiIndex: 0,
          dpiStages: profile.dpi?.stages ?? [400, 800, 1600, 3200],
          profileFormat: 3,
          writable: true,
        }),
  headsetState: (deviceId: string) =>
    desktop() ? call<HeadsetState>("peripherals_headset_state", { deviceId }) : Promise.resolve(sampleHeadsetState),
  headsetSetEq: (deviceId: string, bands: number[], presetId?: string) =>
    desktop()
      ? call<HeadsetState>("peripherals_headset_set_eq", { deviceId, bands, presetId: presetId ?? null })
      : Promise.resolve({ ...sampleHeadsetState, eqBands: bands, eqPresetId: presetId ?? "custom" }),
  headsetSetSidetone: (deviceId: string, level: number) =>
    desktop()
      ? call<HeadsetState>("peripherals_headset_set_sidetone", { deviceId, level })
      : Promise.resolve({ ...sampleHeadsetState, sidetone: level }),
  headsetSetAutoSleep: (deviceId: string, minutes: number) =>
    desktop()
      ? call<HeadsetState>("peripherals_headset_set_auto_sleep", { deviceId, minutes })
      : Promise.resolve({ ...sampleHeadsetState, autoSleepMinutes: minutes }),
  headsetSetMic: (deviceId: string, volume: number | null, muted: boolean | null) =>
    desktop()
      ? call<HeadsetState>("peripherals_headset_set_mic", { deviceId, volume, muted })
      : Promise.resolve({
          ...sampleHeadsetState,
          ...(volume != null ? { micVolume: volume } : {}),
          ...(muted != null ? { micMuted: muted } : {}),
        }),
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
  screenshotBegin: () =>
    desktop() ? call<void>("screenshot_begin") : Promise.resolve(),
  screenshotPending: () =>
    desktop() ? call<ScreenshotSessionMeta | null>("screenshot_pending") : Promise.resolve(null),
  screenshotFrame: (seq: number) =>
    desktop() ? call<ArrayBuffer>("screenshot_frame", { seq }) : Promise.resolve(new ArrayBuffer(0)),
  screenshotReveal: (seq: number) =>
    desktop() ? call<void>("screenshot_reveal", { seq }) : Promise.resolve(),
  screenshotCancel: () =>
    desktop() ? call<void>("screenshot_cancel") : Promise.resolve(),
  screenshotSave: (pngBase64: string, copyToClipboard = true) =>
    desktop()
      ? call<ScreenshotItem>("screenshot_save", { pngBase64, copyToClipboard })
      : Promise.resolve({
          id: `mock-${Date.now()}`,
          name: `lumen_demo_${Date.now()}.png`,
          path: `C:\\Users\\mk\\Pictures\\lumen\\screenshot\\lumen_demo_${Date.now()}.png`,
          width: 800,
          height: 600,
          sizeBytes: 12480,
          createdAt: Date.now(),
          thumb: "",
        } satisfies ScreenshotItem),
  screenshotSaveRegion: (
    seq: number,
    region: { x: number; y: number; width: number; height: number },
    copyToClipboard = true,
  ) =>
    desktop()
      ? call<void>("screenshot_save_region", { seq, region, copyToClipboard })
      : Promise.resolve(),
  screenshotCopyOnly: (pngBase64: string) =>
    desktop() ? call<void>("screenshot_copy_only", { pngBase64 }) : Promise.resolve(),
  screenshotCopyRegion: (
    seq: number,
    region: { x: number; y: number; width: number; height: number },
  ) =>
    desktop()
      ? call<void>("screenshot_copy_region", { seq, region })
      : Promise.resolve(),
  screenshotOcrPng: (pngBase64: string) =>
    desktop()
      ? call<OcrResult>("screenshot_ocr_png", { pngBase64 })
      : Promise.resolve({ text: "Пример распознанного текста", preview: "", error: null }),
  screenshotList: (limit?: number) =>
    desktop()
      ? call<ScreenshotHistory>("screenshot_list", { limit: limit ?? null })
      : Promise.resolve({
          dir: "C:\\Users\\mk\\Pictures\\lumen\\screenshot",
          defaultDir: "C:\\Users\\mk\\Pictures\\lumen\\screenshot",
          customDir: false,
          total: 0,
          items: [],
        } satisfies ScreenshotHistory),
  screenshotRead: (path: string) =>
    desktop() ? call<string>("screenshot_read", { path }) : Promise.resolve(""),
  screenshotCopyFile: (path: string) =>
    desktop() ? call<void>("screenshot_copy_file", { path }) : Promise.resolve(),
  screenshotOcrFile: (path: string) =>
    desktop()
      ? call<OcrResult>("screenshot_ocr_file", { path })
      : Promise.resolve({ text: "Пример текста со скриншота", preview: "", error: null }),
  screenshotOpenFile: (path: string, reveal = true) =>
    desktop() ? call<void>("screenshot_open_file", { path, reveal }) : Promise.resolve(),
  screenshotDeleteFile: (path: string) =>
    desktop() ? call<void>("screenshot_delete_file", { path }) : Promise.resolve(),
  screenshotOpenDir: () =>
    desktop() ? call<void>("screenshot_open_dir") : Promise.resolve(),
  screenshotPickDir: () =>
    desktop() ? call<string | null>("screenshot_pick_dir") : Promise.resolve(null),
  screenshotSetDir: (path: string | null) =>
    desktop()
      ? call<WindowPrefs>("screenshot_set_dir", { path })
      : Promise.resolve({ screenshotDir: path ?? "" } as WindowPrefs),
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
  dispatcherSnapshot: () =>
    desktop()
      ? call<DispatcherSnapshot>("dispatcher_snapshot")
      : Promise.resolve<DispatcherSnapshot>({
          ports: [
            { port: 3000, pid: 14200, name: "Vite", address: "127.0.0.1", memory: 310_000_000, selfProcess: false },
            { port: 5173, pid: 18440, name: "Node.js", address: "0.0.0.0", memory: 240_000_000, selfProcess: false },
            { port: 8080, pid: 9912, name: "python.exe", address: "127.0.0.1", memory: 120_000_000, selfProcess: false },
          ],
          stacks: [
            { id: "node", label: "Node.js", count: 4, memory: 1_840_000_000, killable: true },
            { id: "python", label: "Python", count: 2, memory: 340_000_000, killable: true },
            { id: "rust", label: "Rust / Cargo", count: 2, memory: 960_000_000, killable: true },
            { id: "wsl", label: "WSL / Docker", count: 1, memory: 2_400_000_000, killable: false },
          ],
        }),
  killPid: (pid: number) =>
    desktop()
      ? call<KillResult>("kill_pid", { pid })
      : Promise.resolve({ killed: 1, message: `Закрыт PID ${pid}` }),
  killDevGroup: (group: string) =>
    desktop()
      ? call<KillResult>("kill_dev_group", { group })
      : Promise.resolve({ killed: 2, message: `Закрыто процессов (${group}): 2` }),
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
  prayerStatus: () =>
    desktop() ? call<PrayerStatus>("prayer_status") : Promise.resolve(samplePrayerStatus),
  prayerRefresh: () =>
    desktop() ? call<PrayerStatus>("prayer_refresh") : Promise.resolve(samplePrayerStatus),
  prayerPrefs: () =>
    desktop() ? call<PrayerPrefs>("prayer_prefs") : Promise.resolve(samplePrayerPrefs),
  setPrayerPrefs: (prefs: PrayerPrefs) =>
    desktop()
      ? call<PrayerStatus>("set_prayer_prefs", { prefs })
      : Promise.resolve({
          ...samplePrayerStatus,
          place: prefs.city || samplePrayerStatus.place,
          showInToolbar: prefs.showInToolbar,
          toolbarShowCountdown: prefs.toolbarShowCountdown,
        }),
  prayerDetectGeo: () =>
    desktop()
      ? call<DetectedGeo>("prayer_detect_geo")
      : Promise.resolve({
          city: "Москва",
          lat: 55.7558,
          lon: 37.6173,
          timezone: "Europe/Moscow",
        }),
  prayerTestNotify: () =>
    desktop() ? call<void>("prayer_test_notify") : Promise.resolve(),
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
  audioSetInputDevice: (id: string) =>
    desktop() ? call<void>("audio_set_input_device", { id }) : Promise.resolve(),
  audioSetMicLevel: (level: number) =>
    desktop() ? call<void>("audio_set_mic_level", { level }) : Promise.resolve(),
  audioSetMicMuted: (muted: boolean) =>
    desktop() ? call<void>("audio_set_mic_muted", { muted }) : Promise.resolve(),
  audioToggleMicMute: () =>
    desktop() ? call<[number, boolean]>("audio_toggle_mic_mute") : Promise.resolve([85, true] as [number, boolean]),
  mediaSnapshot: () =>
    desktop()
      ? call<MediaSnapshot>("media_snapshot")
      : Promise.resolve(sampleMediaSnapshot),
  mediaAction: (sessionId: string, action: MediaAction) =>
    desktop()
      ? call<MediaSnapshot>("media_action", { sessionId, action })
      : Promise.resolve(sampleMediaSnapshot),
  mediaSeek: (sessionId: string, positionMs: number) =>
    desktop()
      ? call<MediaSnapshot>("media_seek", { sessionId, positionMs })
      : Promise.resolve(sampleMediaSnapshot),
  mediaSetVolume: (target: string, level: number) =>
    desktop() ? call<void>("media_set_volume", { target, level }) : Promise.resolve(),
  mediaSetMuted: (target: string, muted: boolean) =>
    desktop() ? call<void>("media_set_muted", { target, muted }) : Promise.resolve(),
  phoneStatus: () =>
    desktop()
      ? call<PhoneStatus>("phone_status")
      : Promise.resolve({
          scrcpyFound: true,
          scrcpyPath: "C:\\tools\\scrcpy\\scrcpy.exe",
          adbFound: true,
          adbPath: "C:\\tools\\scrcpy\\adb.exe",
          installing: false,
          running: false,
          runningSerial: null,
          lastError: null,
          devices: [
            {
              serial: "3A121FDH3001XY",
              state: "device",
              model: "Pixel 9 Pro",
              transport: "usb",
            },
          ],
          qr: null,
        }),
  phoneInstallScrcpy: () => call<PhoneStatus>("phone_install_scrcpy"),
  phoneMirrorStart: (options: PhoneMirrorOptions) =>
    call<PhoneStatus>("phone_mirror_start", { options }),
  phoneMirrorStop: () => call<PhoneStatus>("phone_mirror_stop"),
  phoneWifiConnect: (address: string) =>
    call<PhoneStatus>("phone_wifi_connect", { address }),
  phoneWifiPair: (address: string, code: string) =>
    call<string>("phone_wifi_pair", { address, code }),
  phoneSwitchTcpip: (serial: string) =>
    call<PhoneStatus>("phone_switch_tcpip", { serial }),
  phoneQrStart: () =>
    desktop()
      ? call<PhoneStatus>("phone_qr_start")
      : Promise.resolve({
          scrcpyFound: true,
          scrcpyPath: "C:\\tools\\scrcpy\\scrcpy.exe",
          adbFound: true,
          adbPath: "C:\\tools\\scrcpy\\adb.exe",
          installing: false,
          running: false,
          runningSerial: null,
          lastError: null,
          devices: [],
          qr: {
            payload: "WIFI:T:ADB;S:lumen-demo123456;P:AbCdEf123456;;",
            serviceName: "lumen-demo123456",
            state: "waiting",
            message: "Жду сканирования QR-кода на телефоне…",
          },
        }),
  phoneQrCancel: () =>
    desktop()
      ? call<PhoneStatus>("phone_qr_cancel")
      : Promise.resolve({
          scrcpyFound: true,
          scrcpyPath: "C:\\tools\\scrcpy\\scrcpy.exe",
          adbFound: true,
          adbPath: "C:\\tools\\scrcpy\\adb.exe",
          installing: false,
          running: false,
          runningSerial: null,
          lastError: null,
          devices: [],
          qr: null,
        }),
  phoneStreamStart: (options: PhoneStreamOptions, onPacket: (raw: ArrayBuffer) => void) => {
    if (!desktop()) {
      return Promise.resolve({
        serial: options.serial ?? "demo",
        deviceName: "Pixel 9 Pro",
        width: 1080,
        height: 2400,
        scrcpyVersion: "3.1",
      } satisfies PhoneStreamMeta);
    }
    const channel = new Channel<ArrayBuffer>(onPacket);
    return call<PhoneStreamMeta>("phone_stream_start", { options, onPacket: channel });
  },
  phoneStreamStop: () =>
    desktop() ? call<void>("phone_stream_stop") : Promise.resolve(),
  phoneInputTouch: (params: {
    action: number;
    pointerId: number;
    x: number;
    y: number;
    width: number;
    height: number;
    buttons: number;
  }) => (desktop() ? call<void>("phone_input_touch", params) : Promise.resolve()),
  phoneInputScroll: (params: {
    x: number;
    y: number;
    width: number;
    height: number;
    hscroll: number;
    vscroll: number;
    buttons: number;
  }) => (desktop() ? call<void>("phone_input_scroll", params) : Promise.resolve()),
  phoneInputKey: (params: {
    action: number;
    keycode: number;
    repeat: number;
    metastate: number;
  }) => (desktop() ? call<void>("phone_input_key", params) : Promise.resolve()),
  phoneInputText: (text: string) =>
    desktop() ? call<void>("phone_input_text", { text }) : Promise.resolve(),
  phoneInputAction: (action: string) =>
    desktop() ? call<void>("phone_input_action", { action }) : Promise.resolve(),
  phoneCompanionInfo: () =>
    desktop()
      ? call<CompanionInfo>("phone_companion_info")
      : Promise.resolve({
          paired: false,
          host: null,
          port: null,
          deviceName: null,
          discovered: [
            {
              host: "192.168.1.50",
              port: 18765,
              deviceName: "Pixel 9 Pro",
              androidVersion: "15",
              paired: false,
            },
          ],
          apkPath: null,
          downloadDir: "C:\\Users\\User\\Downloads\\Lumen",
          customDownloadDir: false,
        } satisfies CompanionInfo),
  phoneCompanionPair: (host: string, code: string, port?: number) =>
    call<CompanionInfo>("phone_companion_pair", { host, port: port ?? null, code }),
  phoneCompanionUnpair: () => call<CompanionInfo>("phone_companion_unpair"),
  phoneCompanionStatus: () => call<CompanionLiveStatus>("phone_companion_status"),
  phoneCompanionMedia: (limit?: number) =>
    call<CompanionMediaItem[]>("phone_companion_media", { limit: limit ?? null }),
  phoneCompanionThumb: (id: string, size?: number) =>
    call<string>("phone_companion_thumb", { id, size: size ?? null }),
  phoneCompanionMediaUrl: (id: string) =>
    call<string>("phone_companion_media_url", { id }),
  phoneCompanionDownload: (id: string, filename: string, openAfter = false) =>
    call<string>("phone_companion_download", { id, filename, openAfter }),
  phoneCompanionCopyPhoto: (id: string) =>
    call<void>("phone_companion_copy_photo", { id }),
  phoneCompanionSetDownloadDir: (path: string | null) =>
    call<CompanionInfo>("phone_companion_set_download_dir", { path }),
  phoneCompanionPickDownloadDir: () =>
    desktop() ? call<string | null>("phone_companion_pick_download_dir") : Promise.resolve(null),
  phoneCompanionOpenDownloadDir: () =>
    desktop() ? call<void>("phone_companion_open_download_dir") : Promise.resolve(),
  phoneCompanionPcFiles: () =>
    desktop() ? call<PcReceivedFile[]>("phone_companion_pc_files") : Promise.resolve([]),
  phoneCompanionOpenPcFile: (path: string, reveal = false) =>
    call<void>("phone_companion_open_pc_file", { path, reveal }),
  phoneCompanionDeletePcFile: (path: string) =>
    call<PcReceivedFile[]>("phone_companion_delete_pc_file", { path }),
  phoneCompanionAction: (action: string, value?: string) =>
    call<CompanionLiveStatus>("phone_companion_action", { action, value: value ?? null }),
  phoneCompanionUpload: (filename: string, mimeType: string, dataBase64: string) =>
    call<string>("phone_companion_upload", { filename, mimeType, dataBase64 }),
  phoneCompanionUsbTunnel: (serial?: string) =>
    call<CompanionInfo>("phone_companion_usb_tunnel", { serial: serial ?? null }),
  phoneCompanionInstallApk: (serial?: string) =>
    call<string>("phone_companion_install_apk", { serial: serial ?? null }),
  hwmonSnapshot: () =>
    desktop() ? call<HwMonSnapshot>("hwmon_snapshot") : Promise.resolve(sampleHwMon),
  hwmonResetStats: () =>
    desktop() ? call<HwMonSnapshot>("hwmon_reset_stats") : Promise.resolve(sampleHwMon),
  hwmonPollNow: () => (desktop() ? call<void>("hwmon_poll_now") : Promise.resolve()),
  hwmonElevate: () => (desktop() ? call<void>("hwmon_elevate") : Promise.resolve()),
  hwmonReopen: () => (desktop() ? call<void>("hwmon_reopen") : Promise.resolve()),
  fansSnapshot: () =>
    desktop() ? call<FansLiveSnapshot>("fans_snapshot") : Promise.resolve(sampleFansLive),
  fansSaveConfig: (config: FanControlFile) =>
    desktop()
      ? call<FansLiveSnapshot>("fans_save_config", { config })
      : Promise.resolve({ ...sampleFansLive, config, masterEnabled: config.MasterEnabled }),
  fansSetMaster: (enabled: boolean) =>
    desktop()
      ? call<FansLiveSnapshot>("fans_set_master", { enabled })
      : Promise.resolve({ ...sampleFansLive, masterEnabled: enabled }),
  fansSyncHardware: () =>
    desktop() ? call<FansLiveSnapshot>("fans_sync_hardware") : Promise.resolve(sampleFansLive),
  fansCalibrateStart: (identifier: string) =>
    desktop() ? call<void>("fans_calibrate_start", { identifier }) : Promise.resolve(),
  fansCalibrateCancel: () =>
    desktop() ? call<void>("fans_calibrate_cancel") : Promise.resolve(),
  fansImportJson: (rawJson: string) =>
    desktop()
      ? call<FansLiveSnapshot>("fans_import_json", { rawJson })
      : Promise.resolve(sampleFansLive),
  fansImportDialog: () =>
    desktop() ? call<FansLiveSnapshot | null>("fans_import_dialog") : Promise.resolve(null),
  fansExportDialog: () =>
    desktop() ? call<boolean>("fans_export_dialog") : Promise.resolve(false),
  hudConfig: () =>
    desktop()
      ? call<HudConfig>("hud_config")
      : import("@features/hud/model").then((m) => m.createDefaultHudConfig()),
  hudSaveConfig: (config: HudConfig) =>
    desktop() ? call<HudConfig>("hud_save_config", { config }) : Promise.resolve(config),
  hudTelemetry: () =>
    desktop()
      ? call<HudTelemetrySnapshot>("hud_telemetry")
      : Promise.resolve(sampleHudTelemetry),
  hudSetVisible: (visible: boolean) =>
    desktop()
      ? call<HudConfig>("hud_set_visible", { visible })
      : import("@features/hud/model").then((m) => ({ ...m.createDefaultHudConfig(), visible })),
  hudSetEditMode: (editMode: boolean) =>
    desktop()
      ? call<HudConfig>("hud_set_edit_mode", { editMode })
      : import("@features/hud/model").then((m) => ({
          ...m.createDefaultHudConfig(),
          editMode,
          visible: editMode,
        })),
  hudCycleScene: () =>
    desktop()
      ? call<HudConfig>("hud_cycle_scene")
      : import("@features/hud/model").then((m) => m.createDefaultHudConfig()),
  hudResetStats: () =>
    desktop()
      ? call<HudTelemetrySnapshot>("hud_reset_stats")
      : Promise.resolve({ ...sampleHudTelemetry, frameCount: 0, frametimeHistory: [] }),
  hudListProcesses: () =>
    desktop()
      ? call<HudProcessInfo[]>("hud_list_processes")
      : Promise.resolve(sampleHudProcesses),
  hudListMonitors: () =>
    desktop()
      ? call<HudMonitorInfo[]>("hud_list_monitors")
      : Promise.resolve(sampleHudMonitors),
  hudElevate: () => (desktop() ? call<void>("hud_elevate") : Promise.resolve()),
  rgbSnapshot: () =>
    desktop() ? call<RgbLiveSnapshot>("rgb_snapshot") : Promise.resolve(browserRgbState),
  rgbSaveConfig: (config: RgbConfig) => {
    if (desktop()) {
      return call<RgbLiveSnapshot>("rgb_save_config", { config });
    }
    const wledDevs = config.wled
      .filter((w) => w.enabled && w.host.trim().length > 0)
      .map((w) => {
        const count = Math.max(1, Math.min(300, w.ledCount));
        return {
          id: `wled:${w.id}`,
          name: w.name,
          vendor: "WLED",
          deviceType: "ledstrip",
          transport: "wled" as const,
          topology: "linear" as const,
          hasDirectMode: true,
          leds: Array.from({ length: count }, (_, i) => ({
            index: i,
            name: `LED ${i + 1}`,
            lx: count <= 1 ? 0.5 : i / (count - 1),
            ly: 0.5,
          })),
        };
      });
    const devices = [
      ...wledDevs,
      ...(config.virtualRig ? sampleRgbLive.devices : []),
    ];
    const placements = { ...config.placements };
    for (const d of wledDevs) {
      if (!placements[d.id]) {
        placements[d.id] = {
          deviceId: d.id,
          x: 160,
          y: 26,
          width: 140,
          height: 18,
          scale: 1,
          rotationDeg: 0,
          flipX: false,
          flipY: false,
          enabled: true,
          brightness: 100,
          topologyOverride: null,
        };
      }
    }
    browserRgbState = {
      ...browserRgbState,
      ts: Date.now(),
      config: { ...config, placements },
      devices,
    };
    return Promise.resolve(browserRgbState);
  },
  rgbSetMaster: (enabled: boolean) => {
    if (desktop()) {
      return call<RgbLiveSnapshot>("rgb_set_master", { enabled });
    }
    browserRgbState = {
      ...browserRgbState,
      ts: Date.now(),
      config: { ...browserRgbState.config, masterEnabled: enabled },
    };
    return Promise.resolve(browserRgbState);
  },
  rgbRescan: () =>
    desktop() ? call<RgbLiveSnapshot>("rgb_rescan") : Promise.resolve({ ...browserRgbState, ts: Date.now() }),
  rgbLaunchOpenRgb: () =>
    desktop()
      ? call<RgbLiveSnapshot>("rgb_launch_openrgb")
      : Promise.resolve({ ...browserRgbState, ts: Date.now() }),
  rgbInstallOpenRgb: () =>
    desktop()
      ? call<RgbLiveSnapshot>("rgb_install_openrgb")
      : Promise.resolve({
          ...browserRgbState,
          ts: Date.now(),
          openrgbExeFound: true,
        }),
  rgbPreviewHeartbeat: () =>
    desktop() ? call<void>("rgb_preview_heartbeat") : Promise.resolve(),
};

let browserRgbState: RgbLiveSnapshot = sampleRgbLive;
