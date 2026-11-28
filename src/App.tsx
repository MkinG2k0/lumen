import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import isString from "lodash/isString";

import { api, desktop } from "./api";
import { beep } from "./lib/beep";
import { Shell } from "./shell";
import {
  DEFAULT_AI_ENDPOINT,
  defaultClipboardLayout,
  defaultFeatures,
  isClipboardLayout,
  isMode,
  isUiTheme,
  modeAllowed,
  type AiConfigStatus,
  type Clip,
  type ClipboardLayout,
  type CursorStatus,
  type DeviceBattery,
  type FeatureId,
  type Features,
  type GrokUsage,
  type KeyStatus,
  type MachineStats,
  type Mode,
  type Note,
  type ObsidianNote,
  type OcrResult,
  type TimerState,
  type UiTheme,
} from "./types";
import { CaptureView } from "./views/capture";
import { ChatView } from "./views/chat";
import { ClipboardView } from "./views/clipboard";
import { CursorView } from "./views/cursor";
import { DebugView } from "./views/debug";
import { DevicesView } from "./views/devices";
import { DispatcherView } from "./views/dispatcher";
import { Home } from "./views/home";
import { LoadView } from "./views/load";
import { NotesView } from "./views/notes";
import { ObsidianView } from "./views/obsidian";
import { BoardStream } from "./views/board-stream";
import { PanelView } from "./views/panel";
import { TaskbarView } from "./views/taskbar";
import { PanelStudio } from "./views/panel-studio";
import { translateHotkeyHint, type Hotkeys } from "./lib/hotkeys";
import { applyTheme, readStoredTheme, writeStoredTheme } from "./lib/theme";
import { RegionSelect } from "./views/region";
import { FeatureSettingsHost, SettingsView } from "./views/settings";
import { ToolsView } from "./views/tools";
import { TranslateView } from "./views/translate";

const HOTKEY_HINTS_KEY = "lumen.hotkeyHints";

function readHotkeyHints(): boolean {
  try {
    const raw = window.localStorage.getItem(HOTKEY_HINTS_KEY);
    if (raw === "0") return false;
    if (raw === "1") return true;
  } catch {
    /* ignore */
  }
  return true;
}

function writeHotkeyHints(value: boolean) {
  try {
    window.localStorage.setItem(HOTKEY_HINTS_KEY, value ? "1" : "0");
  } catch {
    /* ignore */
  }
}

const emptyStats: MachineStats = {
  cpu: 0,
  cpuTemp: null,
  cpuWatts: null,
  cpuMhz: 0,
  cores: [],
  coreKinds: [],
  memUsed: 0,
  memTotal: 0,
  gpuName: "",
  gpuLoad: null,
  gpuTemp: null,
  gpuWatts: null,
  gpuMemUsed: 0,
  gpuMemTotal: 0,
  gpuMhz: 0,
  uptimeSecs: 0,
  nodeMem: 0,
  nodeTop: [],
  cpuTop: [],
  ramTop: [],
  gpuTop: [],
};

function statsNearlySame(a: MachineStats, b: MachineStats) {
  return (
    a.cpu === b.cpu &&
    a.cpuTemp === b.cpuTemp &&
    a.cpuWatts === b.cpuWatts &&
    a.cpuMhz === b.cpuMhz &&
    a.memUsed === b.memUsed &&
    a.memTotal === b.memTotal &&
    a.gpuLoad === b.gpuLoad &&
    a.gpuTemp === b.gpuTemp &&
    a.gpuWatts === b.gpuWatts &&
    a.gpuMemUsed === b.gpuMemUsed &&
    a.gpuMhz === b.gpuMhz &&
    a.uptimeSecs === b.uptimeSecs &&
    a.gpuName === b.gpuName &&
    a.cores.length === b.cores.length &&
    a.cores.every((value, index) => value === b.cores[index]) &&
    a.nodeMem === b.nodeMem &&
    hitsSame(a.nodeTop, b.nodeTop) &&
    hitsSame(a.cpuTop, b.cpuTop) &&
    hitsSame(a.ramTop, b.ramTop) &&
    hitsSame(a.gpuTop, b.gpuTop)
  );
}

function hitsSame(a: MachineStats["cpuTop"], b: MachineStats["cpuTop"]) {
  return (
    a.length === b.length &&
    a.every((hit, index) => {
      const other = b[index];
      return (
        hit.name === other.name &&
        hit.cpu === other.cpu &&
        hit.memory === other.memory &&
        hit.gpu === other.gpu &&
        hit.gpuMem === other.gpuMem
      );
    })
  );
}

export default function App() {
  const label = desktop() ? getCurrentWindow().label : "";
  const params = !desktop() ? new URLSearchParams(window.location.search) : null;
  const studio = label === "studio" || params?.get("studio") === "1";
  const clipboardWin = label === "clipboard" || params?.get("clipboard") === "1";
  const [mode, setMode] = useState<Mode>("home");
  const [featureSettings, setFeatureSettings] = useState<FeatureId | null>(null);
  const [clips, setClips] = useState<Clip[]>([]);
  const [notes, setNotes] = useState<Note[]>([]);
  const [stats, setStats] = useState<MachineStats>(emptyStats);
  const [devices, setDevices] = useState<DeviceBattery[]>([]);
  const [devicesBusy, setDevicesBusy] = useState(false);
  const [cursor, setCursor] = useState<CursorStatus | null>(null);
  const [cursorBusy, setCursorBusy] = useState(false);
  const [keyStatus, setKeyStatus] = useState<KeyStatus | null>(null);
  const [keyBusy, setKeyBusy] = useState(false);
  const [aiStatus, setAiStatus] = useState<AiConfigStatus | null>(null);
  const [aiBusy, setAiBusy] = useState(false);
  const [grok, setGrok] = useState<GrokUsage | null>(null);
  const [grokError, setGrokError] = useState("");
  const [draft, setDraft] = useState("");
  const [ocr, setOcr] = useState<OcrResult | null>(null);
  const [captureError, setCaptureError] = useState("");
  const [captureBusy, setCaptureBusy] = useState(false);
  const [selecting, setSelecting] = useState(false);
  const [screenPurpose, setScreenPurpose] = useState<"overlay" | "copy" | null>(null);
  const [toast, setToast] = useState("");
  const [shortcutError, setShortcutError] = useState<string | null>(null);
  const [pinned, setPinned] = useState(false);
  const [closeOutside, setCloseOutside] = useState(false);
  const [rememberLastMode, setRememberLastMode] = useState(false);
  const [hotkeyHints, setHotkeyHints] = useState(() => readHotkeyHints());
  const [hotkeys, setHotkeys] = useState<Hotkeys>({});
  const [theme, setTheme] = useState<UiTheme>(() => readStoredTheme());
  const [clipboardLayout, setClipboardLayout] = useState<ClipboardLayout>(defaultClipboardLayout);
  const [autostart, setAutostart] = useState(false);
  const [windowWidth, setWindowWidth] = useState(460);
  const [windowHeight, setWindowHeight] = useState(640);
  const [obsidianPath, setObsidianPath] = useState(String.raw`D:\Data\Obsidian Vault`);
  const [obsidianAppendLast, setObsidianAppendLast] = useState(true);
  const [loadColorApps, setLoadColorApps] = useState(false);
  const [taskbarShown, setTaskbarShown] = useState(true);
  const [taskbarBusy, setTaskbarBusy] = useState(false);
  const [winMenu, setWinMenu] = useState(true);
  const [winMenuBusy, setWinMenuBusy] = useState(false);
  const [obsidianNotes, setObsidianNotes] = useState<ObsidianNote[]>([]);
  const [obsidianBusy, setObsidianBusy] = useState(false);
  const [obsidianError, setObsidianError] = useState("");
  const [features, setFeatures] = useState<Features>(defaultFeatures);
  const [timer, setTimer] = useState<TimerState>({
    running: false,
    endsAt: null,
    remaining: 25 * 60,
    total: 25 * 60,
    label: "Фокус",
  });
  const alarmed = useRef(false);

  const say = useCallback((text: string, ms = 1400) => {
    setToast(text);
    window.setTimeout(() => setToast((current) => (current === text ? "" : current)), ms);
  }, []);

  const copyText = useCallback(
    async (text: string) => {
      await api.writeText(text);
      say("Скопировано");
    },
    [say],
  );

  const refreshCursor = useCallback((force: boolean) => {
    setCursorBusy(true);
    void api
      .cursor(force)
      .then(setCursor)
      .catch((reason: unknown) => {
        setCursor((current) =>
          current ?? {
            running: false,
            processCount: 0,
            memoryMb: 0,
            plan: null,
            subscription: null,
            autoPercent: null,
            apiPercent: null,
            totalPercent: null,
            unlimited: null,
            cycleEnd: null,
            onDemand: null,
            note: reason instanceof Error ? reason.message : "Сессия Cursor не прочиталась",
          },
        );
      })
      .finally(() => setCursorBusy(false));
  }, []);

  const refreshGrok = useCallback((saved: boolean, force = false) => {
    if (!saved) {
      setGrok(null);
      setGrokError("");
      return;
    }
    setCursorBusy(true);
    setGrokError("");
    void api
      .grokUsage(force)
      .then((usage) => {
        setGrok(usage);
        setGrokError("");
      })
      .catch((reason: unknown) => {
        const message = reason instanceof Error ? reason.message : "Лимит не прочитался";
        if (message === "limit-pending") return;
        setGrok(null);
        setGrokError(message);
      })
      .finally(() => setCursorBusy(false));
  }, []);

  useEffect(() => {
    void api.clips().then(setClips).catch(() => undefined);
    void api.notes().then(setNotes).catch(() => undefined);
    void api.stats().then(setStats).catch(() => undefined);
    void api.status().then((status) => setShortcutError(status.shortcutError)).catch(() => undefined);
    void api
      .windowPrefs()
      .then((prefs) => {
        setPinned(prefs.pinned);
        setCloseOutside(prefs.closeOutside);
        setRememberLastMode(Boolean(prefs.rememberLastMode));
        setAutostart(prefs.autostart);
        setWindowWidth(typeof prefs.w === "number" ? prefs.w : 460);
        setWindowHeight(typeof prefs.h === "number" ? prefs.h : 640);
        if (typeof prefs.obsidianPath === "string") setObsidianPath(prefs.obsidianPath);
        if (typeof prefs.obsidianAppendLast === "boolean") {
          setObsidianAppendLast(prefs.obsidianAppendLast);
        }
        setLoadColorApps(prefs.loadColorApps === true);
        if (typeof prefs.taskbarShown === "boolean") setTaskbarShown(prefs.taskbarShown);
        setWinMenu(prefs.winMenu !== false);
        setFeatures({ ...defaultFeatures(), ...prefs.features });
        let hints = readHotkeyHints();
        try {
          if (window.localStorage.getItem(HOTKEY_HINTS_KEY) == null && prefs.hotkeyHints != null) {
            hints = Boolean(prefs.hotkeyHints);
            writeHotkeyHints(hints);
          }
        } catch {
          if (prefs.hotkeyHints != null) hints = Boolean(prefs.hotkeyHints);
        }
        setHotkeyHints(hints);
        if (typeof prefs.theme === "string" && isUiTheme(prefs.theme)) {
          setTheme(prefs.theme);
          applyTheme(prefs.theme);
          writeStoredTheme(prefs.theme);
        }
        if (typeof prefs.clipboardLayout === "string" && isClipboardLayout(prefs.clipboardLayout)) {
          setClipboardLayout(prefs.clipboardLayout);
        }
        if (prefs.hotkeys && typeof prefs.hotkeys === "object") {
          setHotkeys(prefs.hotkeys as Hotkeys);
        }
      })
      .catch(() => undefined);
    refreshCursor(false);
    void api
      .keyStatus()
      .then((status) => {
        setKeyStatus(status);
        refreshGrok(status.saved);
      })
      .catch(() => undefined);
    void api.aiConfig().then(setAiStatus).catch(() => undefined);
  }, [refreshCursor, refreshGrok]);

  useEffect(() => {
    if (!desktop() || studio || clipboardWin) return;
    const subs = [
      listen<string>("visor-open", (event) => {
        if (isString(event.payload) && isMode(event.payload)) setMode(event.payload);
      }),
      listen("clipboard-updated", () => {
        void api.clips().then(setClips).catch(() => undefined);
      }),
      listen<MachineStats>("stats-tick", (event) => {
        setStats((prev) => (statsNearlySame(prev, event.payload) ? prev : event.payload));
      }),
      listen<string>("screen-select-start", (event) => {
        const purpose = event.payload === "copy" ? "copy" : "overlay";
        setScreenPurpose(purpose);
        setSelecting(true);
        setCaptureError("");
      }),
      listen<string>("screen-toast", (event) => {
        if (isString(event.payload) && event.payload) say(event.payload, 4200);
      }),
      listen<DeviceBattery[]>("devices-updated", (event) => {
        setDevices(event.payload);
        setDevicesBusy(false);
      }),
      listen<boolean>("devices-scanning", (event) => {
        setDevicesBusy(Boolean(event.payload));
      }),
      listen<CursorStatus>("cursor-updated", (event) => {
        setCursor(event.payload);
        setCursorBusy(false);
      }),
      listen<GrokUsage>("grok-updated", (event) => {
        setGrok(event.payload);
        setGrokError("");
        setCursorBusy(false);
      }),
      listen<string>("grok-error", (event) => {
        setGrokError(event.payload);
        setCursorBusy(false);
      }),
    ];
    return () => {
      void Promise.all(subs).then((stops) => stops.forEach((stop) => stop()));
    };
  }, [say, studio, clipboardWin]);

  useEffect(() => {
    if (!timer.running || timer.endsAt == null) {
      alarmed.current = false;
      return;
    }
    const endsAt = timer.endsAt;
    const label = timer.label;
    const id = window.setInterval(() => {
      const left = Math.max(0, Math.round((endsAt - Date.now()) / 1000));
      if (left <= 0) {
        setTimer((current) => ({ ...current, remaining: 0, running: false, endsAt: null }));
        if (!alarmed.current) {
          alarmed.current = true;
          beep();
          say(`${label} закончился`);
          if (features.timer) void api.show("tools");
        }
        return;
      }
      setTimer((current) =>
        current.remaining === left ? current : { ...current, remaining: left },
      );
    }, 1000);
    return () => window.clearInterval(id);
  }, [features.timer, say, timer.endsAt, timer.label, timer.running]);

  useEffect(() => {
    if (features.timer) return;
    setTimer((current) => (current.running ? { ...current, running: false, endsAt: null } : current));
  }, [features.timer]);

  useEffect(() => {
    if (modeAllowed(mode, features)) return;
    setMode("home");
  }, [features, mode]);

  useEffect(() => {
    setFeatureSettings(null);
  }, [mode]);

  const skipLastModeWrite = useRef(true);
  useEffect(() => {
    if (!desktop() || studio || clipboardWin) return;
    // Первый проход — стартовый home; не затирать сохранённый раздел.
    if (skipLastModeWrite.current) {
      skipLastModeWrite.current = false;
      return;
    }
    void api.setLastMode(mode).catch(() => undefined);
  }, [clipboardWin, mode, studio]);

  useEffect(() => {
    if (mode !== "devices" || !features.devices) return;
    let alive = true;
    const load = () => {
      void api
        .devices()
        .then((list) => {
          if (alive) setDevices(list);
        })
        .catch(() => undefined);
    };
    // Keep last devices visible; empty list shows loader until scan event/result.
    if (devices.length === 0) setDevicesBusy(true);
    load();
    // Rare fallback poll — live updates come from devices-updated.
    const id = window.setInterval(load, 60_000);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [features.devices, mode]);

  useEffect(() => {
    if (studio || selecting) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (featureSettings) {
        setFeatureSettings(null);
        return;
      }
      void api.hide();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [featureSettings, selecting, studio]);

  useEffect(() => {
    if (!clipboardWin) return;
    void api.clips().then(setClips).catch(() => undefined);
    void api
      .windowPrefs()
      .then((prefs) => {
        setFeatures({ ...defaultFeatures(), ...prefs.features });
        if (typeof prefs.obsidianPath === "string") setObsidianPath(prefs.obsidianPath);
        if (typeof prefs.obsidianAppendLast === "boolean") {
          setObsidianAppendLast(prefs.obsidianAppendLast);
        }
        if (typeof prefs.clipboardLayout === "string" && isClipboardLayout(prefs.clipboardLayout)) {
          setClipboardLayout(prefs.clipboardLayout);
        }
      })
      .catch(() => undefined);
    if (!desktop()) return;
    const subs = [
      listen("clipboard-open", () => {
        void api.clips().then(setClips).catch(() => undefined);
        void api
          .windowPrefs()
          .then((prefs) => {
            setFeatures({ ...defaultFeatures(), ...prefs.features });
            if (typeof prefs.obsidianPath === "string") setObsidianPath(prefs.obsidianPath);
            if (typeof prefs.obsidianAppendLast === "boolean") {
              setObsidianAppendLast(prefs.obsidianAppendLast);
            }
            if (typeof prefs.clipboardLayout === "string" && isClipboardLayout(prefs.clipboardLayout)) {
              setClipboardLayout(prefs.clipboardLayout);
            }
          })
          .catch(() => undefined);
      }),
      listen("clipboard-updated", () => {
        void api.clips().then(setClips).catch(() => undefined);
      }),
    ];
    return () => {
      void Promise.all(subs).then((stops) => stops.forEach((stop) => stop()));
    };
  }, [clipboardWin]);

  const cancelSelect = useCallback(() => {
    setSelecting(false);
    const purpose = screenPurpose;
    setScreenPurpose(null);
    if (purpose) {
      void api.screenTranslateCancel();
    } else {
      void api.cancelCapture();
    }
  }, [screenPurpose]);

  const refreshObsidian = useCallback(() => {
    if (!features.obsidian) return;
    setObsidianBusy(true);
    setObsidianError("");
    void api
      .obsidianList()
      .then((list) => {
        setObsidianNotes(list);
        setObsidianError("");
      })
      .catch((reason: unknown) => {
        setObsidianNotes([]);
        setObsidianError(reason instanceof Error ? reason.message : "Vault не прочитался");
      })
      .finally(() => setObsidianBusy(false));
  }, [features.obsidian]);

  const saveClipToObsidian = useCallback(
    async (id: string, toLast = false) => {
      await api.obsidianFromClip(id, toLast);
      if (mode === "obsidian") refreshObsidian();
    },
    [mode, refreshObsidian],
  );

  useEffect(() => {
    if (mode !== "obsidian" || !features.obsidian) return;
    refreshObsidian();
  }, [features.obsidian, mode, refreshObsidian, obsidianPath]);

  if (studio) {
    return <PanelStudio stats={stats} cursor={cursor} grok={grok} />;
  }

  if (clipboardWin) {
    return (
      <ClipboardView
        popup
        layout={clipboardLayout}
        clips={clips}
        showObsidian={features.obsidian}
        showAppendLast={features.obsidian && obsidianAppendLast}
        onHide={() => void api.hide()}
        onCopy={(id) => {
          void api.pasteClip(id).catch((reason: unknown) => {
            say(reason instanceof Error ? reason.message : "Не вставилось");
            void api.openClipboardPopup();
          });
        }}
        onPin={(id) => void api.pinClip(id).then(setClips)}
        onSaveToObsidian={
          features.obsidian ? (id) => saveClipToObsidian(id, false) : undefined
        }
        onAppendToLast={
          features.obsidian && obsidianAppendLast
            ? (id) => saveClipToObsidian(id, true)
            : undefined
        }
        onRemove={(id) => void api.removeClip(id).then(setClips)}
        onClear={() => void api.clearClips().then(setClips)}
      />
    );
  }

  if (selecting) {
    return (
      <RegionSelect
        onCancel={cancelSelect}
        onSelect={(rect) => {
          const purpose = screenPurpose;
          setSelecting(false);
          setScreenPurpose(null);
          setCaptureBusy(true);
          setCaptureError("");
          if (purpose) {
            void api
              .screenTranslateRegion(rect)
              .catch((reason: unknown) => {
                say(reason instanceof Error ? reason.message : "Перевод области не получился");
              })
              .finally(() => setCaptureBusy(false));
            return;
          }
          void api
            .recognize(rect)
            .then((result) => {
              setOcr(result);
              if (result.error && !result.text) setCaptureError(result.error);
            })
            .catch((reason: unknown) => {
              setCaptureError(reason instanceof Error ? reason.message : "Снимок не получился");
            })
            .finally(() => {
              setCaptureBusy(false);
              void api.show("capture");
            });
        }}
      />
    );
  }

  return (
    <Shell
      mode={mode}
      toast={toast}
      shortcutError={shortcutError}
      onMode={setMode}
      pinned={pinned}
      features={features}
      hotkeyHints={hotkeyHints}
      hotkeys={hotkeys}
      onHide={() => void api.hide()}
      onPin={() => {
        const next = !pinned;
        if (!desktop()) {
          setPinned(next);
          return;
        }
        void api
          .setPinned(next)
          .then((nextPrefs) => setPinned(nextPrefs.pinned))
          .catch((reason: unknown) => {
            say(reason instanceof Error ? reason.message : "Не закрепилось");
          });
      }}
      onDrag={() => {
        if (!pinned) return;
        void api.dragWindow();
      }}
      onFeatureSettings={setFeatureSettings}
    >
      {mode === "home" && (
        <Home
          features={features}
          onMode={setMode}
          onCopy={(text) => void copyText(text)}
        />
      )}
      {mode === "clipboard" && (
        <ClipboardView
          clips={clips}
          layout={clipboardLayout}
          showObsidian={features.obsidian}
          showAppendLast={features.obsidian && obsidianAppendLast}
          onCopy={(id) => {
            void api.copyClip(id).catch((reason: unknown) => {
              say(reason instanceof Error ? reason.message : "Не скопировалось");
            });
          }}
          onPin={(id) => void api.pinClip(id).then(setClips)}
          onSaveToObsidian={
            features.obsidian ? (id) => saveClipToObsidian(id, false) : undefined
          }
          onAppendToLast={
            features.obsidian && obsidianAppendLast
              ? (id) => saveClipToObsidian(id, true)
              : undefined
          }
          onRemove={(id) => void api.removeClip(id).then(setClips)}
          onClear={() => void api.clearClips().then(setClips)}
        />
      )}
      {mode === "load" && (
        <LoadView
          stats={stats}
          colorApps={loadColorApps}
          onKillProgram={(name) => api.killProgram(name)}
          onToast={say}
        />
      )}
      {mode === "devices" && (
        <DevicesView
          devices={devices}
          busy={devicesBusy}
          onRemove={(id) => {
            void api
              .removeDevice(id)
              .then(setDevices)
              .catch((reason: unknown) => {
                say(reason instanceof Error ? reason.message : "Не удалилось");
              });
          }}
        />
      )}
      {mode === "dispatcher" && (
        <DispatcherView
          stats={stats}
          onKillNode={() => api.killNode()}
          onKillPort={(port) => api.killPort(port)}
          onKillProgram={(name) => api.killProgram(name)}
          onToast={say}
        />
      )}
      {mode === "translate" && (
        <TranslateView
          draft={draft}
          onDraft={setDraft}
          onTranslate={(text, source, target) => api.translate(text, source, target)}
          onCopy={(text) => void copyText(text)}
          hotkeyHint={translateHotkeyHint(hotkeys)}
          onScreenCapture={() => {
            setCaptureError("");
            setCaptureBusy(true);
            void api
              .screenTranslateBegin("overlay")
              .catch((reason: unknown) => {
                say(reason instanceof Error ? reason.message : "Снимок не начался");
              })
              .finally(() => setCaptureBusy(false));
          }}
          onScreenRepeat={() => {
            void api.screenTranslateRepeat().catch((reason: unknown) => {
              say(reason instanceof Error ? reason.message : "Повтор не получился");
            });
          }}
          onScreenWatch={() => {
            void api.screenTranslateWatch().catch((reason: unknown) => {
              say(reason instanceof Error ? reason.message : "Наблюдение не переключилось");
            });
          }}
        />
      )}
      {mode === "capture" && (
        <CaptureView
          busy={captureBusy}
          result={ocr}
          error={captureError}
          canTranslate={features.translate}
          onStart={() => {
            setCaptureError("");
            setCaptureBusy(true);
            void api
              .beginCapture()
              .then(() => setSelecting(true))
              .catch((reason: unknown) => {
                setCaptureError(reason instanceof Error ? reason.message : "Снимок не начался");
              })
              .finally(() => setCaptureBusy(false));
          }}
          onTranslate={(text) => {
            setDraft(text);
            setMode("translate");
          }}
          onCopy={(text) => void copyText(text)}
        />
      )}
      {mode === "notes" && (
        <NotesView
          notes={notes}
          onAdd={async (text) => {
            if (!desktop()) {
              const next = text.trim();
              setNotes((current) => [
                { id: `n-${Date.now()}`, text: next, createdAt: Date.now() },
                ...current,
              ]);
              return;
            }
            setNotes(await api.addNote(text));
          }}
          onUpdate={async (id, text) => {
            if (!desktop()) {
              setNotes((current) =>
                current.map((note) => (note.id === id ? { ...note, text } : note)),
              );
              return;
            }
            setNotes(await api.updateNote(id, text));
          }}
          onDelete={(id) => void api.deleteNote(id).then(setNotes)}
          onCopy={(text) => void copyText(text)}
        />
      )}
      {mode === "obsidian" && (
        <ObsidianView
          notes={obsidianNotes}
          busy={obsidianBusy}
          error={obsidianError}
          vaultPath={obsidianPath}
          onRefresh={refreshObsidian}
          onOpenSettings={() => setMode("settings")}
          onRead={(path) => api.obsidianRead(path)}
          onAsset={(name, fromNote) => api.obsidianAsset(name, fromNote)}
        />
      )}
      {mode === "tools" && (
        <ToolsView
          timer={timer}
          showTimer={features.timer}
          showDropper={features.dropper}
          showUnits={features.units}
          onTimer={setTimer}
          onPick={async () => {
            if (!window.EyeDropper) throw new Error("Пипетка недоступна в этом WebView");
            await api.hide();
            try {
              const dropper = new window.EyeDropper();
              const result = await dropper.open();
              await api.writeText(result.sRGBHex);
              say("Цвет скопирован");
              return result.sRGBHex;
            } finally {
              await api.show("tools");
            }
          }}
        />
      )}
      {mode === "taskbar" && (
        <TaskbarView
          shown={taskbarShown}
          busy={taskbarBusy}
          menu={winMenu}
          menuBusy={winMenuBusy}
          onShown={(value) => {
            if (!desktop()) {
              setTaskbarShown(value);
              return;
            }
            setTaskbarBusy(true);
            void api
              .setTaskbarShown(value)
              .then((next) => {
                setTaskbarShown(next.taskbarShown !== false);
              })
              .catch((reason: unknown) => {
                say(reason instanceof Error ? reason.message : "Панель задач не переключилась");
              })
              .finally(() => setTaskbarBusy(false));
          }}
          onMenu={(value) => {
            if (!desktop()) {
              setWinMenu(value);
              return;
            }
            setWinMenuBusy(true);
            void api
              .setWinMenu(value)
              .then((next) => {
                setWinMenu(next.winMenu !== false);
              })
              .catch((reason: unknown) => {
                say(reason instanceof Error ? reason.message : "Меню Win не переключилось");
              })
              .finally(() => setWinMenuBusy(false));
          }}
        />
      )}
      {mode === "panel" && <PanelView />}
      {mode === "chat" && (
        <ChatView
          keySaved={keyStatus?.saved ?? false}
          keyKnown={keyStatus != null}
          onSettings={() => setMode("settings")}
        />
      )}
      {mode === "cursor" && (
        <CursorView
          usage={grok}
          cursor={cursor}
          busy={cursorBusy}
          keySaved={keyStatus?.saved ?? false}
          error={grokError}
          onRefresh={() => refreshGrok(true, true)}
          onSettings={() => setMode("settings")}
        />
      )}
      {mode === "debug" && <DebugView onToast={say} />}
      {mode === "settings" && (
        <SettingsView
          status={keyStatus}
          busy={keyBusy}
          aiStatus={aiStatus}
          aiBusy={aiBusy}
          closeOutside={closeOutside}
          rememberLastMode={rememberLastMode}
          hotkeyHints={hotkeyHints}
          hotkeys={hotkeys}
          theme={theme}
          clipboardLayout={clipboardLayout}
          autostart={autostart}
          windowWidth={windowWidth}
          windowHeight={windowHeight}
          features={features}
          obsidianPath={obsidianPath}
          obsidianAppendLast={obsidianAppendLast}
          loadColorApps={loadColorApps}
          onHotkey={async (action, value) => {
            if (!desktop()) {
              setHotkeys((current) => ({ ...current, [action]: value }));
              return;
            }
            const next = await api.setHotkey(action, value);
            if (next.hotkeys && typeof next.hotkeys === "object") {
              setHotkeys(next.hotkeys as Hotkeys);
            } else {
              setHotkeys((current) => ({ ...current, [action]: value }));
            }
            void api.status().then((status) => setShortcutError(status.shortcutError)).catch(() => undefined);
          }}
          onClipboardLayout={async (value) => {
            setClipboardLayout(value);
            if (!desktop()) return;
            try {
              const next = await api.setClipboardLayout(value);
              if (
                typeof next.clipboardLayout === "string" &&
                isClipboardLayout(next.clipboardLayout)
              ) {
                setClipboardLayout(next.clipboardLayout);
              }
            } catch {
              /* UI already updated */
            }
          }}
          onTheme={async (value) => {
            setTheme(value);
            applyTheme(value);
            writeStoredTheme(value);
            if (!desktop()) return;
            try {
              const next = await api.setTheme(value);
              if (typeof next.theme === "string" && isUiTheme(next.theme)) {
                setTheme(next.theme);
                applyTheme(next.theme);
                writeStoredTheme(next.theme);
              }
            } catch {
              /* UI already updated */
            }
          }}
          onObsidianPath={async (path) => {
            if (!desktop()) {
              setObsidianPath(path);
              return;
            }
            const next = await api.setObsidianPath(path);
            setObsidianPath(typeof next.obsidianPath === "string" ? next.obsidianPath : path);
          }}
          onObsidianAppendLast={async (value) => {
            if (!desktop()) {
              setObsidianAppendLast(value);
              return;
            }
            const next = await api.setObsidianAppendLast(value);
            setObsidianAppendLast(
              typeof next.obsidianAppendLast === "boolean" ? next.obsidianAppendLast : value,
            );
          }}
          onLoadColorApps={async (value) => {
            if (!desktop()) {
              setLoadColorApps(value);
              return;
            }
            const next = await api.setLoadColorApps(value);
            setLoadColorApps(next.loadColorApps === true);
          }}
          onFeature={async (id, value) => {
            if (!desktop()) {
              setFeatures((current) => ({ ...current, [id]: value }));
              return;
            }
            const next = await api.setFeature(id, value);
            setFeatures({ ...defaultFeatures(), ...next.features });
          }}
          onCloseOutside={async (value) => {
            if (!desktop()) {
              setCloseOutside(value);
              return;
            }
            const next = await api.setCloseOutside(value);
            setCloseOutside(next.closeOutside);
          }}
          onRememberLastMode={async (value) => {
            if (!desktop()) {
              setRememberLastMode(value);
              return;
            }
            const next = await api.setRememberLastMode(value);
            setRememberLastMode(Boolean(next.rememberLastMode));
          }}
          onHotkeyHints={async (value) => {
            setHotkeyHints(value);
            writeHotkeyHints(value);
            if (!desktop()) return;
            try {
              const next = await api.setHotkeyHints(value);
              if (typeof next.hotkeyHints === "boolean") {
                setHotkeyHints(next.hotkeyHints);
                writeHotkeyHints(next.hotkeyHints);
              }
            } catch {
              /* UI already updated; prefs sync may catch up on next restart */
            }
          }}
          onWindowSize={async (width, height) => {
            if (!desktop()) {
              setWindowWidth(width);
              setWindowHeight(height);
              return;
            }
            const next = await api.setWindowSize(width, height);
            setWindowWidth(typeof next.w === "number" ? next.w : width);
            setWindowHeight(typeof next.h === "number" ? next.h : height);
          }}
          onAutostart={async (value) => {
            if (!desktop()) {
              setAutostart(value);
              return;
            }
            const next = await api.setAutostart(value);
            setAutostart(next.autostart);
          }}
          onSave={async (key) => {
            setKeyBusy(true);
            try {
              const status = await api.saveKey(key);
              setKeyStatus(status);
              refreshGrok(status.saved);
              say("Ключ сохранён");
            } finally {
              setKeyBusy(false);
            }
          }}
          onImport={async () => {
            setKeyBusy(true);
            try {
              const status = await api.importKey();
              setKeyStatus(status);
              refreshGrok(status.saved);
              say("Ключ взят из grok login");
            } finally {
              setKeyBusy(false);
            }
          }}
          onClear={async () => {
            setKeyBusy(true);
            try {
              setKeyStatus(await api.clearKey());
              refreshGrok(false);
              say("Ключ удалён");
            } finally {
              setKeyBusy(false);
            }
          }}
          onSaveAi={async (apiKey, endpoint) => {
            setAiBusy(true);
            try {
              if (!desktop()) {
                setAiStatus({
                  saved: true,
                  hint: "••••demo",
                  endpoint,
                });
                say("ИИ API сохранён");
                return;
              }
              setAiStatus(await api.saveAiConfig(apiKey, endpoint));
              say("ИИ API сохранён");
            } finally {
              setAiBusy(false);
            }
          }}
          onClearAi={async () => {
            setAiBusy(true);
            try {
              if (!desktop()) {
                setAiStatus({
                  saved: false,
                  hint: "",
                  endpoint: aiStatus?.endpoint ?? DEFAULT_AI_ENDPOINT,
                });
                say("ИИ API удалён");
                return;
              }
              setAiStatus(await api.clearAiConfig());
              say("ИИ API удалён");
            } finally {
              setAiBusy(false);
            }
          }}
        />
      )}
      {desktop() ? <BoardStream stats={stats} cursor={cursor} grok={grok} /> : null}
      {featureSettings ? (
        <FeatureSettingsHost
          featureId={featureSettings}
          hotkeys={hotkeys}
          obsidianPath={obsidianPath}
          obsidianAppendLast={obsidianAppendLast}
          loadColorApps={loadColorApps}
          onClose={() => setFeatureSettings(null)}
          onHotkey={async (action, value) => {
            if (!desktop()) {
              setHotkeys((current) => ({ ...current, [action]: value }));
              return;
            }
            const next = await api.setHotkey(action, value);
            if (next.hotkeys && typeof next.hotkeys === "object") {
              setHotkeys(next.hotkeys as Hotkeys);
            } else {
              setHotkeys((current) => ({ ...current, [action]: value }));
            }
            void api.status().then((status) => setShortcutError(status.shortcutError)).catch(() => undefined);
          }}
          onObsidianPath={async (path) => {
            if (!desktop()) {
              setObsidianPath(path);
              return;
            }
            const next = await api.setObsidianPath(path);
            setObsidianPath(typeof next.obsidianPath === "string" ? next.obsidianPath : path);
          }}
          onObsidianAppendLast={async (value) => {
            if (!desktop()) {
              setObsidianAppendLast(value);
              return;
            }
            const next = await api.setObsidianAppendLast(value);
            setObsidianAppendLast(
              typeof next.obsidianAppendLast === "boolean" ? next.obsidianAppendLast : value,
            );
          }}
          onLoadColorApps={async (value) => {
            if (!desktop()) {
              setLoadColorApps(value);
              return;
            }
            const next = await api.setLoadColorApps(value);
            setLoadColorApps(next.loadColorApps === true);
          }}
        />
      ) : null}
    </Shell>
  );
}
