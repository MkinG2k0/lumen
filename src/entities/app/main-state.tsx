import {
  createContext,
  useContext,
  type Dispatch,
  type ReactNode,
  type SetStateAction,
} from "react";

import type { UpdaterState } from "@app/hooks/use-updater";
import type { Hotkeys } from "@shared/lib/hotkeys";
import type {
  AiConfigStatus,
  AudioVolumeOsdSide,
  AudioVolumeOsdStyle,
  ClipboardLayout,
  DockPrefs,
  ExtensionSettingsMap,
  FeatureId,
  Features,
  Mode,
  NotificationPrefs,
  OcrResult,
  StartMenuPrefs,
  TimerState,
  UiTheme,
  UpsLink,
  WindowMonitor,
  WindowPosition,
  ZonesPrefs,
} from "@shared/model/types";

export type MainState = {
  shortcutError: string | null;
  setShortcutError: Dispatch<SetStateAction<string | null>>;
  pinned: boolean;
  setPinned: Dispatch<SetStateAction<boolean>>;
  installedFeatures: Features;
  setInstalledFeatures: Dispatch<SetStateAction<Features>>;
  features: Features;
  setFeatures: Dispatch<SetStateAction<Features>>;
  extensionSettings: ExtensionSettingsMap;
  setExtensionSettings: Dispatch<SetStateAction<ExtensionSettingsMap>>;
  hotkeyHints: boolean;
  setHotkeyHints: Dispatch<SetStateAction<boolean>>;
  hotkeys: Hotkeys;
  setHotkeys: Dispatch<SetStateAction<Hotkeys>>;
  navOrder: Mode[];
  setNavOrder: Dispatch<SetStateAction<Mode[]>>;
  navHidden: Mode[];
  setNavHidden: Dispatch<SetStateAction<Mode[]>>;
  hubHidden: FeatureId[];
  setHubHidden: Dispatch<SetStateAction<FeatureId[]>>;
  hubHideToolbar: boolean;
  setHubHideToolbar: Dispatch<SetStateAction<boolean>>;
  featureSettings: FeatureId | null;
  setFeatureSettings: Dispatch<SetStateAction<FeatureId | null>>;
  say: (text: string, ms?: number) => void;
  copyText: (text: string) => Promise<void>;
  draft: string;
  setDraft: Dispatch<SetStateAction<string>>;
  captureError: string;
  setCaptureError: Dispatch<SetStateAction<string>>;
  captureBusy: boolean;
  setCaptureBusy: Dispatch<SetStateAction<boolean>>;
  setSelecting: Dispatch<SetStateAction<boolean>>;
  ocr: OcrResult | null;
  clipboardLayout: ClipboardLayout;
  setClipboardLayout: Dispatch<SetStateAction<ClipboardLayout>>;
  clipboardCloseOnPaste: boolean;
  setClipboardCloseOnPaste: Dispatch<SetStateAction<boolean>>;
  clipboardShowSaveButton: boolean;
  setClipboardShowSaveButton: Dispatch<SetStateAction<boolean>>;
  clipboardSaveDir: string;
  setClipboardSaveDir: Dispatch<SetStateAction<string>>;
  clipboardWidth: number;
  setClipboardWidth: Dispatch<SetStateAction<number>>;
  clipboardHeight: number;
  setClipboardHeight: Dispatch<SetStateAction<number>>;
  audioFollowPlug: boolean;
  setAudioFollowPlug: Dispatch<SetStateAction<boolean>>;
  audioVolumeOsd: boolean;
  setAudioVolumeOsd: Dispatch<SetStateAction<boolean>>;
  audioVolumeOsdStyle: AudioVolumeOsdStyle;
  setAudioVolumeOsdStyle: Dispatch<SetStateAction<AudioVolumeOsdStyle>>;
  audioVolumeOsdSide: AudioVolumeOsdSide;
  setAudioVolumeOsdSide: Dispatch<SetStateAction<AudioVolumeOsdSide>>;
  obsidianPath: string;
  setObsidianPath: Dispatch<SetStateAction<string>>;
  obsidianAppendLast: boolean;
  setObsidianAppendLast: Dispatch<SetStateAction<boolean>>;
  loadColorApps: boolean;
  setLoadColorApps: Dispatch<SetStateAction<boolean>>;
  panelIgnoredPorts: string[];
  setPanelIgnoredPorts: Dispatch<SetStateAction<string[]>>;
  ups: UpsLink;
  setUps: Dispatch<SetStateAction<UpsLink>>;
  upsShowTemperature: boolean;
  setUpsShowTemperature: Dispatch<SetStateAction<boolean>>;
  timer: TimerState;
  setTimer: Dispatch<SetStateAction<TimerState>>;
  taskbarShown: boolean;
  setTaskbarShown: Dispatch<SetStateAction<boolean>>;
  taskbarBusy: boolean;
  setTaskbarBusy: Dispatch<SetStateAction<boolean>>;
  winMenu: boolean;
  setWinMenu: Dispatch<SetStateAction<boolean>>;
  winMenuBusy: boolean;
  setWinMenuBusy: Dispatch<SetStateAction<boolean>>;
  dock: DockPrefs;
  setDock: Dispatch<SetStateAction<DockPrefs>>;
  startMenu: StartMenuPrefs;
  setStartMenu: Dispatch<SetStateAction<StartMenuPrefs>>;
  zones: ZonesPrefs;
  setZones: Dispatch<SetStateAction<ZonesPrefs>>;
  screenshotDir: string;
  setScreenshotDir: Dispatch<SetStateAction<string>>;
  notifications: NotificationPrefs;
  setNotifications: Dispatch<SetStateAction<NotificationPrefs>>;
  theme: UiTheme;
  setTheme: Dispatch<SetStateAction<UiTheme>>;
  closeOutside: boolean;
  setCloseOutside: Dispatch<SetStateAction<boolean>>;
  rememberLastMode: boolean;
  setRememberLastMode: Dispatch<SetStateAction<boolean>>;
  autostart: boolean;
  setAutostart: Dispatch<SetStateAction<boolean>>;
  windowWidth: number;
  setWindowWidth: Dispatch<SetStateAction<number>>;
  windowHeight: number;
  setWindowHeight: Dispatch<SetStateAction<number>>;
  windowPosition: WindowPosition;
  setWindowPosition: Dispatch<SetStateAction<WindowPosition>>;
  windowMonitor: WindowMonitor;
  setWindowMonitor: Dispatch<SetStateAction<WindowMonitor>>;
  windowMargin: number;
  setWindowMargin: Dispatch<SetStateAction<number>>;
  aiStatus: AiConfigStatus | null;
  setAiStatus: Dispatch<SetStateAction<AiConfigStatus | null>>;
  aiBusy: boolean;
  setAiBusy: Dispatch<SetStateAction<boolean>>;
  updater: UpdaterState;
  onHide: () => void;
  onPin: () => void;
  onDrag: () => void;
};

const MainStateContext = createContext<MainState | null>(null);

export function MainStateProvider({ value, children }: { value: MainState; children: ReactNode }) {
  return <MainStateContext.Provider value={value}>{children}</MainStateContext.Provider>;
}

export function useMainState() {
  const value = useContext(MainStateContext);
  if (!value) throw new Error("useMainState вне главного окна");
  return value;
}
