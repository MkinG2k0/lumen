import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import isBoolean from "lodash/isBoolean";
import isString from "lodash/isString";
import { HashRouter } from "react-router";

import { api, desktop } from "./api";
import { devLog } from "./lib/dev-log";
import { beep } from "./lib/beep";
import { AudioScreen } from "./features/audio/screen";
import { ClipboardScreen } from "./features/clipboard/screen";
import { clampDock, defaultDock, type DockPrefs } from "./features/taskbar/model";
import { resolveHotkey, type Hotkeys } from "./lib/hotkeys";
import { applyTheme, readStoredTheme, writeStoredTheme } from "./lib/theme";
import { PanelStudio } from "./platform/panel/studio";
import { RegionSelect } from "./shared/region";
import { MainRoutes } from "./shell/main-routes";
import { MainStateProvider, type MainState } from "./shell/main-state";
import { readNavOrder } from "./shell/nav";
import { isWelcomeEnabled, useWelcome, WelcomeView } from "./shell/welcome";
import {
  defaultClipboardLayout,
  defaultFeatures,
  isClipboardLayout,
  isUiTheme,
  type AiConfigStatus,
  type ClipboardLayout,
  type FeatureId,
  type Features,
  type KeyStatus,
  type WindowPrefs,
  type Mode,
  type OcrResult,
  type TimerState,
  type UiTheme,
} from "./types";

const HOTKEY_HINTS_KEY = "lumen.hotkeyHints";

/** Пока Rust не положил файл в состояние, ответ без ширины. Ждём, не подставляя 460×640. */
async function loadSavedPrefs(): Promise<WindowPrefs | null> {
  for (let attempt = 0; attempt < 20; attempt += 1) {
    try {
      const prefs = await api.windowPrefs();
      if (typeof prefs.w === "number" && typeof prefs.h === "number") return prefs;
    } catch {
      /* состояние ещё не зарегистрировано */
    }
    await new Promise((resolve) => window.setTimeout(resolve, 50));
  }
  return null;
}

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
  const audioWin = label === "audio" || params?.get("audio") === "1";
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
  const [clipboardCloseOnPaste, setClipboardCloseOnPaste] = useState(true);
  const [audioFollowPlug, setAudioFollowPlug] = useState(true);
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
  const welcomeGate = !studio && !clipboardWin && !audioWin && isWelcomeEnabled();
  const welcome = useWelcome(welcomeGate);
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
    void loadSavedPrefs()
      .then((prefs) => {
        if (!prefs) {
          welcome.resolve(undefined);
          return;
        }
        devLog(`размер ${prefs.w}×${prefs.h} из файла`);
        setPinned(prefs.pinned);
        setCloseOutside(prefs.closeOutside);
        setRememberLastMode(Boolean(prefs.rememberLastMode));
        setAutostart(prefs.autostart);
        setWindowWidth(prefs.w ?? 460);
        setWindowHeight(prefs.h ?? 640);
        if (typeof prefs.obsidianPath === "string") setObsidianPath(prefs.obsidianPath);
        if (typeof prefs.obsidianAppendLast === "boolean") {
          setObsidianAppendLast(prefs.obsidianAppendLast);
        }
        setLoadColorApps(prefs.loadColorApps === true);
        if (typeof prefs.taskbarShown === "boolean") setTaskbarShown(prefs.taskbarShown);
        setWinMenu(prefs.winMenu !== false);
        if (prefs.dock) setDock(clampDock(prefs.dock));
        setFeatures({ ...defaultFeatures(), ...prefs.features });
        welcome.resolve(prefs.welcomed);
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
        setClipboardCloseOnPaste(prefs.clipboardCloseOnPaste !== false);
        setAudioFollowPlug(prefs.audioFollowPlug !== false);
        if (prefs.hotkeys && typeof prefs.hotkeys === "object") {
          setHotkeys(prefs.hotkeys as Hotkeys);
        }
      });
  }, [welcome.resolve]);

  useEffect(() => {
    if (!desktop() || studio || clipboardWin || audioWin) return;
    const subs = [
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
  }, [say, studio, clipboardWin, audioWin]);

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

  useEffect(() => {
    if (!desktop()) return;
    const sub = listen<boolean>("audio-follow", (event) => {
      if (isBoolean(event.payload)) setAudioFollowPlug(event.payload);
    });
    return () => {
      void sub.then((stop) => stop());
    };
  }, []);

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

  if (audioWin) {
    return (
      <AudioScreen popup hotkey={resolveHotkey(hotkeys, "audio.open")} onHide={() => void api.hide()} />
    );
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

  const mainState: MainState = {
    toast,
    shortcutError,
    setShortcutError,
    pinned,
    setPinned,
    features,
    setFeatures,
    hotkeyHints,
    setHotkeyHints,
    hotkeys,
    setHotkeys,
    navOrder,
    setNavOrder,
    featureSettings,
    setFeatureSettings,
    say,
    copyText,
    refreshGrok,
    draft,
    setDraft,
    captureError,
    setCaptureError,
    captureBusy,
    setCaptureBusy,
    setSelecting,
    ocr,
    clipboardLayout,
    setClipboardLayout,
    clipboardCloseOnPaste,
    setClipboardCloseOnPaste,
    audioFollowPlug,
    setAudioFollowPlug,
    obsidianPath,
    setObsidianPath,
    obsidianAppendLast,
    setObsidianAppendLast,
    loadColorApps,
    setLoadColorApps,
    timer,
    setTimer,
    taskbarShown,
    setTaskbarShown,
    taskbarBusy,
    setTaskbarBusy,
    winMenu,
    setWinMenu,
    winMenuBusy,
    setWinMenuBusy,
    dock,
    setDock,
    theme,
    setTheme,
    closeOutside,
    setCloseOutside,
    rememberLastMode,
    setRememberLastMode,
    autostart,
    setAutostart,
    windowWidth,
    setWindowWidth,
    windowHeight,
    setWindowHeight,
    keyStatus,
    setKeyStatus,
    keyBusy,
    setKeyBusy,
    aiStatus,
    setAiStatus,
    aiBusy,
    setAiBusy,
    onHide: () => {
      void api.hide();
    },
    onPin: () => {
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
    },
    onDrag: () => {
      if (!pinned) return;
      void api.dragWindow();
    },
  };

  return (
    <MainStateProvider value={mainState}>
      <HashRouter>
        <MainRoutes />
        {welcome.phase === "pending" ? (
          <section className="fixed inset-0 z-40 rounded-[18px] bg-panel" />
        ) : null}
        {welcome.phase === "open" ? (
          <WelcomeView
            busy={welcome.busy}
            features={welcome.pick}
            className="z-40"
            onNext={() => {
              void welcome
                .finish()
                .then((prefs) => {
                  setFeatures({ ...defaultFeatures(), ...prefs.features });
                  welcome.dismiss();
                })
                .catch((reason: unknown) => {
                  say(reason instanceof Error ? reason.message : "Не сохранилось");
                });
            }}
            onToggle={welcome.toggle}
          />
        ) : null}
        {selecting ? (
          <div className="fixed inset-0 z-50 [transform:translateZ(0)]">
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
          </div>
        ) : null}
      </HashRouter>
    </MainStateProvider>
  );
}
