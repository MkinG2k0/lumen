import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import {
  defaultFeatures,
  defaultInstalled,
  effectiveFeatures,
  readHubHideToolbar,
  readHubHidden,
  readNavHidden,
  readNavOrder,
  resolveInstalledFeatures,
} from "@entities/feature";
import { clampStartMenu, defaultStartMenu, startMenuPrefsKey } from "@features/start-menu";
import { clampDock, defaultDock } from "@features/taskbar";
import { api, desktop } from "@shared/api";
import { devLog } from "@shared/lib/dev-log";
import { isBoolean } from "@shared/lib/guards";
import type { Hotkeys } from "@shared/lib/hotkeys";
import { applyTheme, readStoredTheme, writeStoredTheme } from "@shared/lib/theme";
import { setUpsPollMs } from "@shared/lib/ups-history";
import { notify } from "@shared/notifications";
import {
  clampNotificationPrefs,
  clampWindowMargin,
  clampZonesPrefs,
  defaultClipboardLayout,
  defaultWindowMonitor,
  defaultWindowPosition,
  DEFAULT_NOTIFICATION_PREFS,
  DEFAULT_UPS_LINK,
  DEFAULT_WINDOW_MARGIN,
  DEFAULT_ZONES_PREFS,
  isClipboardLayout,
  isUiTheme,
  isWindowMonitor,
  isWindowPosition,
  readUpsLink,
  type AudioVolumeOsdSide,
  type AudioVolumeOsdStyle,
  type ClipboardLayout,
  type DockPrefs,
  type ExtensionSettingsMap,
  type FeatureId,
  type Features,
  type Mode,
  type NotificationPrefs,
  type StartMenuPrefs,
  type UiTheme,
  type UpsLink,
  type WindowMonitor,
  type WindowPosition,
  type WindowPrefs,
  type ZonesPrefs,
} from "@shared/model/types";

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
  return false;
}

function writeHotkeyHints(value: boolean) {
  try {
    window.localStorage.setItem(HOTKEY_HINTS_KEY, value ? "1" : "0");
  } catch {
    /* ignore */
  }
}

export function useAppPrefs(
  clipboardWin: boolean,
  resolveWelcome: (welcomed: boolean | undefined) => void,
) {
  const [shortcutError, setShortcutError] = useState<string | null>(null);
  const [pinned, setPinned] = useState(false);
  const [closeOutside, setCloseOutside] = useState(true);
  const [rememberLastMode, setRememberLastMode] = useState(true);
  const [hotkeyHints, setHotkeyHints] = useState(() => readHotkeyHints());
  const [hotkeys, setHotkeys] = useState<Hotkeys>({});
  const [theme, setTheme] = useState<UiTheme>(() => readStoredTheme());
  const [navOrder, setNavOrder] = useState<Mode[]>(readNavOrder);
  const [navHidden, setNavHidden] = useState<Mode[]>(readNavHidden);
  const [hubHidden, setHubHidden] = useState<FeatureId[]>(readHubHidden);
  const [hubHideToolbar, setHubHideToolbar] = useState<boolean>(readHubHideToolbar);
  const [clipboardLayout, setClipboardLayout] = useState<ClipboardLayout>(defaultClipboardLayout);
  const [clipboardCloseOnPaste, setClipboardCloseOnPaste] = useState(true);
  const [clipboardShowSaveButton, setClipboardShowSaveButton] = useState(true);
  const [clipboardSaveDir, setClipboardSaveDir] = useState("");
  const [clipboardWidth, setClipboardWidth] = useState(360);
  const [clipboardHeight, setClipboardHeight] = useState(480);
  const [audioFollowPlug, setAudioFollowPlug] = useState(true);
  const [audioVolumeOsd, setAudioVolumeOsd] = useState(false);
  const [audioVolumeOsdStyle, setAudioVolumeOsdStyle] = useState<AudioVolumeOsdStyle>("bar");
  const [audioVolumeOsdSide, setAudioVolumeOsdSide] = useState<AudioVolumeOsdSide>("left");
  const [autostart, setAutostart] = useState(false);
  const [windowWidth, setWindowWidth] = useState(540);
  const [windowHeight, setWindowHeight] = useState(800);
  const [windowPosition, setWindowPosition] = useState<WindowPosition>(defaultWindowPosition);
  const [windowMonitor, setWindowMonitor] = useState<WindowMonitor>(defaultWindowMonitor);
  const [windowMargin, setWindowMargin] = useState(DEFAULT_WINDOW_MARGIN);
  const [obsidianPath, setObsidianPath] = useState("");
  const [obsidianAppendLast, setObsidianAppendLast] = useState(true);
  const [loadColorApps, setLoadColorApps] = useState(false);
  const [panelIgnoredPorts, setPanelIgnoredPorts] = useState<string[]>([]);
  const [ups, setUps] = useState<UpsLink>(DEFAULT_UPS_LINK);
  const [upsShowTemperature, setUpsShowTemperature] = useState(false);
  const [taskbarShown, setTaskbarShown] = useState(true);
  const [taskbarBusy, setTaskbarBusy] = useState(false);
  const [winMenu, setWinMenu] = useState(true);
  const [winMenuBusy, setWinMenuBusy] = useState(false);
  const [dock, setDock] = useState<DockPrefs>(defaultDock);
  const [startMenu, setStartMenu] = useState<StartMenuPrefs>(defaultStartMenu);
  const [zones, setZones] = useState<ZonesPrefs>(() => ({ ...DEFAULT_ZONES_PREFS }));
  const [screenshotDir, setScreenshotDir] = useState("");
  const [notifications, setNotifications] = useState<NotificationPrefs>(() => ({
    ...DEFAULT_NOTIFICATION_PREFS,
  }));
  const [installedFeatures, setInstalledFeatures] = useState<Features>(defaultInstalled);
  const [features, setFeatures] = useState<Features>(() =>
    effectiveFeatures(defaultFeatures(), defaultInstalled()),
  );
  const [extensionSettings, setExtensionSettings] = useState<ExtensionSettingsMap>({});

  useEffect(() => {
    void api
      .status()
      .then((status) => setShortcutError(status.shortcutError))
      .catch(() => undefined);
    void loadSavedPrefs().then((prefs) => {
      if (!prefs) {
        resolveWelcome(undefined);
        return;
      }
      devLog(`размер ${prefs.w}×${prefs.h} из файла`);
      setPinned(prefs.pinned);
      setCloseOutside(prefs.closeOutside);
      setRememberLastMode(Boolean(prefs.rememberLastMode));
      setAutostart(prefs.autostart);
      setWindowWidth(prefs.w ?? 540);
      setWindowHeight(prefs.h ?? 800);
      if (typeof prefs.windowPosition === "string" && isWindowPosition(prefs.windowPosition)) {
        setWindowPosition(prefs.windowPosition);
      }
      if (typeof prefs.windowMonitor === "string" && isWindowMonitor(prefs.windowMonitor)) {
        setWindowMonitor(prefs.windowMonitor);
      }
      if (typeof prefs.windowMargin === "number") {
        setWindowMargin(clampWindowMargin(prefs.windowMargin));
      }
      if (typeof prefs.obsidianPath === "string") setObsidianPath(prefs.obsidianPath);
      if (typeof prefs.obsidianAppendLast === "boolean") {
        setObsidianAppendLast(prefs.obsidianAppendLast);
      }
      setLoadColorApps(prefs.loadColorApps === true);
      if (Array.isArray(prefs.panelIgnoredPorts)) {
        setPanelIgnoredPorts(prefs.panelIgnoredPorts);
      }
      const upsLink = readUpsLink(prefs.ups);
      setUps(upsLink);
      setUpsPollMs(upsLink.pollMs);
      setUpsShowTemperature(prefs.upsShowTemperature === true);
      if (typeof prefs.taskbarShown === "boolean") setTaskbarShown(prefs.taskbarShown);
      setWinMenu(prefs.winMenu !== false);
      if (prefs.dock) setDock(clampDock(prefs.dock));
      if (prefs.startMenu) setStartMenu(clampStartMenu(prefs.startMenu));
      if (prefs.zones) setZones(clampZonesPrefs(prefs.zones));
      if (typeof prefs.screenshotDir === "string") setScreenshotDir(prefs.screenshotDir);
      const nextNotifications = clampNotificationPrefs(prefs.notifications);
      setNotifications(nextNotifications);
      notify.setBrowserPrefs(nextNotifications);
      const nextInstalled = resolveInstalledFeatures(prefs.installedFeatures, prefs.features);
      setInstalledFeatures(nextInstalled);
      setFeatures(effectiveFeatures({ ...defaultFeatures(), ...prefs.features }, nextInstalled));
      if (prefs.extensionSettings && typeof prefs.extensionSettings === "object") {
        setExtensionSettings(prefs.extensionSettings);
      }
      resolveWelcome(prefs.welcomed);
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
      setClipboardShowSaveButton(prefs.clipboardShowSaveButton !== false);
      if (typeof prefs.clipboardSaveDir === "string") setClipboardSaveDir(prefs.clipboardSaveDir);
      if (typeof prefs.clipboardW === "number" && Number.isFinite(prefs.clipboardW)) {
        setClipboardWidth(Math.round(Math.min(960, Math.max(320, prefs.clipboardW))));
      }
      if (typeof prefs.clipboardH === "number" && Number.isFinite(prefs.clipboardH)) {
        setClipboardHeight(Math.round(Math.min(900, Math.max(360, prefs.clipboardH))));
      }
      setAudioFollowPlug(prefs.audioFollowPlug !== false);
      setAudioVolumeOsd(prefs.audioVolumeOsd === true);
      setAudioVolumeOsdStyle(prefs.audioVolumeOsdStyle === "notch" ? "notch" : "bar");
      setAudioVolumeOsdSide(
        prefs.audioVolumeOsdSide === "right" ||
          prefs.audioVolumeOsdSide === "top" ||
          prefs.audioVolumeOsdSide === "bottom"
          ? prefs.audioVolumeOsdSide
          : "left",
      );
      if (prefs.hotkeys && typeof prefs.hotkeys === "object") {
        setHotkeys(prefs.hotkeys as Hotkeys);
      }
    });
  }, [resolveWelcome]);

  useEffect(() => {
    if (!clipboardWin) return;
    const applyPrefs = () => {
      void api
        .windowPrefs()
        .then((prefs) => {
          const nextInstalled = resolveInstalledFeatures(prefs.installedFeatures, prefs.features);
          setInstalledFeatures(nextInstalled);
          setFeatures(effectiveFeatures({ ...defaultFeatures(), ...prefs.features }, nextInstalled));
          if (prefs.extensionSettings && typeof prefs.extensionSettings === "object") {
            setExtensionSettings(prefs.extensionSettings);
          }
          if (typeof prefs.obsidianPath === "string") setObsidianPath(prefs.obsidianPath);
          if (typeof prefs.obsidianAppendLast === "boolean") {
            setObsidianAppendLast(prefs.obsidianAppendLast);
          }
          if (typeof prefs.clipboardLayout === "string" && isClipboardLayout(prefs.clipboardLayout)) {
            setClipboardLayout(prefs.clipboardLayout);
          }
          setClipboardShowSaveButton(prefs.clipboardShowSaveButton !== false);
          if (typeof prefs.clipboardSaveDir === "string") setClipboardSaveDir(prefs.clipboardSaveDir);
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
    const subFollow = listen<boolean>("audio-follow", (event) => {
      if (isBoolean(event.payload)) setAudioFollowPlug(event.payload);
    });
    const subOsd = listen<boolean>("audio-volume-osd", (event) => {
      if (isBoolean(event.payload)) setAudioVolumeOsd(event.payload);
    });
    const subTheme = listen<string>("theme-changed", (event) => {
      if (typeof event.payload === "string" && isUiTheme(event.payload)) {
        setTheme(event.payload);
      }
    });
    return () => {
      void subFollow.then((stop) => stop());
      void subOsd.then((stop) => stop());
      void subTheme.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    if (!desktop()) return;
    const sub = listen<StartMenuPrefs>("start-menu-prefs", (event) => {
      if (!event.payload) return;
      const next = clampStartMenu(event.payload);
      setStartMenu((cur) =>
        startMenuPrefsKey(cur) === startMenuPrefsKey(next) ? cur : next,
      );
    });
    return () => {
      void sub.then((stop) => stop());
    };
  }, []);

  return {
    shortcutError,
    setShortcutError,
    pinned,
    setPinned,
    closeOutside,
    setCloseOutside,
    rememberLastMode,
    setRememberLastMode,
    hotkeyHints,
    setHotkeyHints,
    hotkeys,
    setHotkeys,
    theme,
    setTheme,
    navOrder,
    setNavOrder,
    navHidden,
    setNavHidden,
    hubHidden,
    setHubHidden,
    hubHideToolbar,
    setHubHideToolbar,
    clipboardLayout,
    setClipboardLayout,
    clipboardCloseOnPaste,
    setClipboardCloseOnPaste,
    clipboardShowSaveButton,
    setClipboardShowSaveButton,
    clipboardSaveDir,
    setClipboardSaveDir,
    clipboardWidth,
    setClipboardWidth,
    clipboardHeight,
    setClipboardHeight,
    audioFollowPlug,
    setAudioFollowPlug,
    audioVolumeOsd,
    setAudioVolumeOsd,
    audioVolumeOsdStyle,
    setAudioVolumeOsdStyle,
    audioVolumeOsdSide,
    setAudioVolumeOsdSide,
    autostart,
    setAutostart,
    windowWidth,
    setWindowWidth,
    windowHeight,
    setWindowHeight,
    windowPosition,
    setWindowPosition,
    windowMonitor,
    setWindowMonitor,
    windowMargin,
    setWindowMargin,
    obsidianPath,
    setObsidianPath,
    obsidianAppendLast,
    setObsidianAppendLast,
    loadColorApps,
    setLoadColorApps,
    panelIgnoredPorts,
    setPanelIgnoredPorts,
    ups,
    setUps,
    upsShowTemperature,
    setUpsShowTemperature,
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
    startMenu,
    setStartMenu,
    zones,
    setZones,
    screenshotDir,
    setScreenshotDir,
    notifications,
    setNotifications,
    installedFeatures,
    setInstalledFeatures,
    features,
    setFeatures,
    extensionSettings,
    setExtensionSettings,
  };
}
