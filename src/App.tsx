import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import isString from "lodash/isString";

import { api, desktop } from "./api";
import { beep } from "./lib/beep";
import { Shell } from "./shell";
import { ChatScreen } from "./features/chat/screen";
import { ClipboardScreen } from "./features/clipboard/screen";
import { CursorScreen } from "./features/cursor/screen";
import { DebugView } from "./features/debug/view";
import { DevicesScreen } from "./features/devices/screen";
import { DispatcherScreen } from "./features/dispatcher/screen";
import { LoadScreen } from "./features/load/screen";
import { NotesScreen } from "./features/notes/screen";
import { ObsidianScreen } from "./features/obsidian/screen";
import { clampDock, defaultDock, type DockPrefs } from "./features/taskbar/model";
import { TaskbarView } from "./features/taskbar/view";
import { ToolsView } from "./features/tools/view";
import { TranslateView } from "./features/translate/view";
import { CaptureView } from "./features/capture/view";
import { translateHotkeyHint, type Hotkeys } from "./lib/hotkeys";
import { applyTheme, readStoredTheme, writeStoredTheme } from "./lib/theme";
import { BoardStream } from "./platform/panel/board-stream";
import { PanelView } from "./platform/panel/view";
import { PanelStudio } from "./platform/panel/studio";
import { RegionSelect } from "./shared/region";
import { Home } from "./shell/home";
import { readNavOrder, writeNavOrder } from "./shell/nav";
import { FeatureSettingsHost, SettingsView } from "./shell/settings";
import {
  DEFAULT_AI_ENDPOINT,
  defaultClipboardLayout,
  defaultFeatures,
  isClipboardLayout,
  isMode,
  isUiTheme,
  modeAllowed,
  type AiConfigStatus,
  type ClipboardLayout,
  type FeatureId,
  type Features,
  type KeyStatus,
  type Mode,
  type OcrResult,
  type TimerState,
  type UiTheme,
} from "./types";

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

export default function App() {
  const label = desktop() ? getCurrentWindow().label : "";
  const params = !desktop() ? new URLSearchParams(window.location.search) : null;
  const studio = label === "studio" || params?.get("studio") === "1";
  const clipboardWin = label === "clipboard" || params?.get("clipboard") === "1";
  const [mode, setMode] = useState<Mode>("home");
  const [featureSettings, setFeatureSettings] = useState<FeatureId | null>(null);
  const [keyStatus, setKeyStatus] = useState<KeyStatus | null>(null);
  const [keyBusy, setKeyBusy] = useState(false);
  const [aiStatus, setAiStatus] = useState<AiConfigStatus | null>(null);
  const [aiBusy, setAiBusy] = useState(false);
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
  const [navOrder, setNavOrder] = useState<Mode[]>(readNavOrder);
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
  const [dock, setDock] = useState<DockPrefs>(defaultDock);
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

  const refreshGrok = useCallback(
    (saved: boolean, force = false) => {
      if (!saved || !features.chat) return;
      void api.grokUsage(force).catch(() => undefined);
    },
    [features.chat],
  );

  useEffect(() => {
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
        if (prefs.dock) setDock(clampDock(prefs.dock));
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
  }, []);

  useEffect(() => {
    if (mode !== "settings") return;
    void api.keyStatus().then(setKeyStatus).catch(() => undefined);
    void api.aiConfig().then(setAiStatus).catch(() => undefined);
  }, [mode]);

  useEffect(() => {
    if (!desktop() || studio || clipboardWin) return;
    const subs = [
      listen<string>("visor-open", (event) => {
        if (isString(event.payload) && isMode(event.payload)) setMode(event.payload);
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
    const applyPrefs = () => {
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
    };
    applyPrefs();
    if (!desktop()) return;
    const sub = listen("clipboard-open", applyPrefs);
    return () => {
      void sub.then((stop) => stop());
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

  if (studio) {
    return <PanelStudio />;
  }

  if (clipboardWin) {
    return (
      <ClipboardScreen
        popup
        layout={clipboardLayout}
        showObsidian={features.obsidian}
        showAppendLast={features.obsidian && obsidianAppendLast}
        onHide={() => void api.hide()}
        onToast={say}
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
      navOrder={navOrder}
    >
      {mode === "home" && (
        <Home
          features={features}
          onMode={setMode}
          onCopy={(text) => void copyText(text)}
        />
      )}
      {mode === "clipboard" && (
        <ClipboardScreen
          layout={clipboardLayout}
          showObsidian={features.obsidian}
          showAppendLast={features.obsidian && obsidianAppendLast}
          onToast={say}
        />
      )}
      {mode === "load" && <LoadScreen colorApps={loadColorApps} onToast={say} />}
      {mode === "devices" && <DevicesScreen onToast={say} />}
      {mode === "dispatcher" && <DispatcherScreen onToast={say} />}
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
      {mode === "notes" && <NotesScreen onCopy={(text) => void copyText(text)} />}
      {mode === "obsidian" && (
        <ObsidianScreen vaultPath={obsidianPath} onOpenSettings={() => setMode("settings")} />
      )}
      {mode === "tools" && (
        <ToolsView
          timer={timer}
          showTimer={features.timer}
          showUnits={features.units}
          onTimer={setTimer}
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
          dock={dock}
          onDock={(value) => {
            const next = clampDock(value);
            setDock(next);
            if (!desktop()) return;
            void api.setDock(next).catch((reason: unknown) => {
              say(reason instanceof Error ? reason.message : "Тулбар не сохранился");
            });
          }}
        />
      )}
      {mode === "panel" && <PanelView />}
      {mode === "chat" && <ChatScreen onSettings={() => setMode("settings")} />}
      {mode === "cursor" && <CursorScreen onSettings={() => setMode("settings")} />}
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
            if (!value && mode === id) setMode("home");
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
          navOrder={navOrder}
          onNavOrder={(order) => {
            writeNavOrder(order);
            setNavOrder(order);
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
      {desktop() ? <BoardStream /> : null}
      {featureSettings ? (
        <FeatureSettingsHost
          featureId={featureSettings}
          hotkeys={hotkeys}
          obsidianPath={obsidianPath}
          obsidianAppendLast={obsidianAppendLast}
          loadColorApps={loadColorApps}
          clipboardLayout={clipboardLayout}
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
        />
      ) : null}
    </Shell>
  );
}
