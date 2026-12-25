import { getCurrentWindow } from "@tauri-apps/api/window";

import type {
  AudioDevice,
  ClipboardLayout,
  DockAppMenuAction,
  DockAppMenuInfo,
  DockAppWindow,
  DockBtDevice,
  DockFlyoutKind,
  DockLangItem,
  DockLive,
  DockNotificationsSnapshot,
  DockPrefs,
  DockQuickState,
  DockSnapshot,
  DockWifiNetwork,
  FancyZonesLayout,
  FeatureId,
  Features,
  ImportConfigResult,
  NotificationPrefs,
  ShellEditorBoot,
  ShellLayout,
  StartMenuBoot,
  StartMenuCatalogSnapshot,
  StartMenuPin,
  StartMenuPrefs,
  StartMenuQuickAction,
  UiTheme,
  UpsLink,
  WindowMonitor,
  WindowPosition,
  WindowPrefs,
  ZonesPrefs,
} from "@shared/model/types";
import { call, desktop } from "./client";
import {
  getSampleWindowPrefs,
  mockInstallExtension,
  mockSetExtensionSetting,
  mockUninstallExtension,
  patchSampleWindowPrefs,
  sampleDockSnapshot,
} from "./mocks";

export const shellApi = {
  hide: () =>
    desktop()
      ? call<void>("hide_window", { label: getCurrentWindow().label })
      : Promise.resolve(),
  popupReady: (label: string) =>
    desktop() ? call<void>("popup_ready", { label }) : Promise.resolve(),
  reloadWindow: () => (desktop() ? call<void>("reload_window") : Promise.resolve()),
  show: (mode: string) => (desktop() ? call<void>("show_window", { mode }) : Promise.resolve()),
  /** Компактный попап буфера (как Alt+V). Для режима внутри main — `show("clipboard")`. */
  openClipboardPopup: () =>
    desktop() ? call<void>("open_clipboard_popup") : Promise.resolve(),
  openAudioPopup: () => (desktop() ? call<void>("open_audio_popup") : Promise.resolve()),
  setAudioFollowPlug: (value: boolean) => call<WindowPrefs>("set_audio_follow_plug", { value }),
  setAudioVolumeOsd: (value: boolean) => call<WindowPrefs>("set_audio_volume_osd", { value }),
  setAudioVolumeOsdStyle: (value: "bar" | "notch") =>
    call<WindowPrefs>("set_audio_volume_osd_style", { value }),
  setAudioVolumeOsdSide: (value: "left" | "right" | "top" | "bottom") =>
    call<WindowPrefs>("set_audio_volume_osd_side", { value }),
  volumeOsdHover: (hovered: boolean) =>
    desktop() ? call<void>("volume_osd_hover", { hovered }) : Promise.resolve(),
  volumeOsdSnapshot: () =>
    desktop() ? call<Record<string, unknown> | null>("volume_osd_snapshot") : Promise.resolve(null),
  volumeOsdSetLevel: (level: number, kind?: "volume" | "mic") =>
    desktop() ? call<void>("volume_osd_set_level", { level, kind: kind ?? null }) : Promise.resolve(),
  volumeOsdToggleMute: (kind?: "volume" | "mic") =>
    desktop() ? call<void>("volume_osd_toggle_mute", { kind: kind ?? null }) : Promise.resolve(),
  holdDismiss: (hold: boolean) =>
    desktop() ? call<void>("hold_dismiss", { hold }) : Promise.resolve(),
  dragWindow: () => (desktop() ? getCurrentWindow().startDragging() : Promise.resolve()),
  focusWindow: () => (desktop() ? getCurrentWindow().setFocus() : Promise.resolve()),
  windowPrefs: () =>
    desktop()
      ? call<WindowPrefs>("window_prefs")
      : Promise.resolve(getSampleWindowPrefs()),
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
  setClipboardShowSaveButton: (value: boolean) =>
    call<WindowPrefs>("set_clipboard_show_save_button", { value }),
  setClipboardSaveDir: (value: string | null) =>
    call<WindowPrefs>("set_clipboard_save_dir", { value }),
  setClipboardSize: (width: number, height: number) =>
    desktop()
      ? call<WindowPrefs>("set_clipboard_size", { width, height })
      : Promise.resolve(patchSampleWindowPrefs({ clipboardW: width, clipboardH: height })),
  setWindowSize: (width: number, height: number) =>
    call<WindowPrefs>("set_window_size", { width, height }),
  setWindowPlacement: (position: WindowPosition, monitor: WindowMonitor, margin: number) =>
    desktop()
      ? call<WindowPrefs>("set_window_placement", { position, monitor, margin })
      : Promise.resolve(
          patchSampleWindowPrefs({
            windowPosition: position,
            windowMonitor: monitor,
            windowMargin: margin,
          }),
        ),
  notifyShow: (request: {
    title: string;
    body?: string;
    tone?: "info" | "success" | "warning" | "error";
    source?: string;
    durationMs?: number;
    priority?: boolean;
  }) => (desktop() ? call<void>("notify_show", { request }) : Promise.resolve()),
  notifyDismiss: (id?: number) =>
    desktop() ? call<void>("notify_dismiss", { id: id ?? null }) : Promise.resolve(),
  notifyHover: (hovered: boolean) =>
    desktop() ? call<void>("notify_hover", { hovered }) : Promise.resolve(),
  notifySnapshot: () =>
    desktop() ? call<Record<string, unknown> | null>("notify_snapshot") : Promise.resolve(null),
  setNotificationsPrefs: (value: NotificationPrefs) =>
    desktop()
      ? call<WindowPrefs>("set_notifications_prefs", { value })
      : Promise.resolve(patchSampleWindowPrefs({ notifications: value })),
  setAutostart: (value: boolean) => call<WindowPrefs>("set_autostart", { value }),
  setPinned: (value: boolean) => call<WindowPrefs>("set_pinned", { value }),
  setFeature: (id: FeatureId, value: boolean) => call<WindowPrefs>("set_feature", { id, value }),
  installExtension: (id: FeatureId) =>
    desktop()
      ? call<WindowPrefs>("install_extension", { id })
      : Promise.resolve(mockInstallExtension(id)),
  uninstallExtension: (id: FeatureId) =>
    desktop()
      ? call<WindowPrefs>("uninstall_extension", { id })
      : Promise.resolve(mockUninstallExtension(id)),
  getExtensionSetting: (extId: FeatureId, key: string, publicOnly = true) =>
    desktop()
      ? call<unknown>("get_extension_setting", { extId, key, publicOnly })
      : Promise.resolve(undefined),
  setExtensionSetting: (extId: FeatureId, key: string, value: unknown) =>
    desktop()
      ? call<WindowPrefs>("set_extension_setting", { extId, key, value })
      : Promise.resolve(mockSetExtensionSetting(extId, key, value)),
  finishWelcome: (features: Features) =>
    desktop()
      ? call<WindowPrefs>("finish_welcome", {
          features: Object.entries(features).map(([id, on]) => ({ id, on })),
        })
      : Promise.resolve(patchSampleWindowPrefs({ features, welcomed: true })),
  setTaskbarShown: (value: boolean) => call<WindowPrefs>("set_taskbar_shown", { value }),
  setWinMenu: (value: boolean) => call<WindowPrefs>("set_win_menu", { value }),
  setDock: (value: DockPrefs) => call<WindowPrefs>("set_dock", { value }),
  setStartMenu: (value: StartMenuPrefs) =>
    desktop()
      ? call<WindowPrefs>("set_start_menu", { value })
      : Promise.resolve(patchSampleWindowPrefs({ startMenu: value })),
  dockEditorBoot: () =>
    desktop()
      ? call<ShellEditorBoot>("dock_editor_boot")
      : Promise.resolve({
          dock: getSampleWindowPrefs().dock!,
          startMenu: getSampleWindowPrefs().startMenu!,
          shellLayout: getSampleWindowPrefs().shellLayout ?? { version: 1, blocks: [] },
          prayer: getSampleWindowPrefs().prayer!,
          weather: getSampleWindowPrefs().weather,
          monitorWidth: window.innerWidth || 1920,
          monitorHeight: window.innerHeight || 1080,
          monitorScale: window.devicePixelRatio || 1,
          features: getSampleWindowPrefs().features,
        } satisfies ShellEditorBoot),
  dockEditorOpen: () =>
    desktop() ? call<void>("dock_editor_open") : Promise.resolve(),
  dockEditorClose: () =>
    desktop() ? call<void>("dock_editor_close") : Promise.resolve(),
  setShellLayout: (payload: {
    shellLayout: ShellLayout;
    dock?: DockPrefs;
    startMenu?: StartMenuPrefs;
    prayerShowInToolbar?: boolean;
    weatherShowInToolbar?: boolean;
  }) =>
    desktop()
      ? call<WindowPrefs>("set_shell_layout", {
          shellLayout: payload.shellLayout,
          dock: payload.dock ?? null,
          startMenu: payload.startMenu ?? null,
          prayerShowInToolbar: payload.prayerShowInToolbar ?? null,
          weatherShowInToolbar: payload.weatherShowInToolbar ?? null,
        })
      : Promise.resolve(
          patchSampleWindowPrefs({
            shellLayout: payload.shellLayout,
            ...(payload.dock ? { dock: payload.dock } : {}),
            ...(payload.startMenu ? { startMenu: payload.startMenu } : {}),
          }),
        ),
  dockModulePlace: (blockId: string, width: number, height: number) =>
    desktop() ? call<void>("dock_module_place", { blockId, width, height }) : Promise.resolve(),
  startMenuBoot: () =>
    desktop()
      ? call<StartMenuBoot>("start_menu_boot")
      : Promise.resolve<StartMenuBoot>({
          startMenu: getSampleWindowPrefs().startMenu!,
          dock: getSampleWindowPrefs().dock!,
          shellLayout: getSampleWindowPrefs().shellLayout ?? null,
          userName: "Камал Муталимов",
          userAvatar: "",
          userAvatarColor: "#0078D4",
          open: true,
          phoneEnabled: true,
          mediaEnabled: true,
        }),
  startMenuToggle: () =>
    desktop() ? call<boolean>("start_menu_toggle") : Promise.resolve(true),
  startMenuClose: () =>
    desktop() ? call<void>("start_menu_close") : Promise.resolve(),
  startMenuCatalog: (refresh = false) =>
    desktop()
      ? call<StartMenuCatalogSnapshot>("start_menu_catalog", { refresh })
      : Promise.resolve({
          apps: [],
          pins: [],
          recent: [],
          userName: "Камал Муталимов",
          userAvatar: "",
          userAvatarColor: "#0078D4",
          loaded: true,
        }),
  startMenuSetPins: (pins: StartMenuPin[]) =>
    desktop() ? call<StartMenuPin[]>("start_menu_set_pins", { pins }) : Promise.resolve(pins),
  startMenuResetPins: () =>
    desktop() ? call<StartMenuPin[]>("start_menu_reset_pins") : Promise.resolve([]),
  startMenuLaunch: (id: string, asAdmin = false) =>
    desktop() ? call<void>("start_menu_launch", { id, asAdmin }) : Promise.resolve(),
  startMenuOpenLocation: (id: string) =>
    desktop() ? call<void>("start_menu_open_location", { id }) : Promise.resolve(),
  startMenuQuickAction: (action: StartMenuQuickAction) =>
    desktop() ? call<void>("start_menu_quick_action", { action }) : Promise.resolve(),
  dockBoot: () => call<DockLive>("dock_boot"),
  dockSnapshot: (opts?: { includeApps?: boolean; includeTray?: boolean }) =>
    desktop()
      ? call<DockSnapshot>("dock_snapshot", {
          includeApps: opts?.includeApps ?? true,
          includeTray: opts?.includeTray ?? true,
        })
      : Promise.resolve(sampleDockSnapshot),
  dockActivate: (hwnd: string, minimize: boolean) =>
    call<void>("dock_activate", { hwnd, minimize }),
  dockLaunch: (path: string) => call<void>("dock_launch", { path }),
  dockClose: (hwnd: string) => call<void>("dock_close", { hwnd }),
  dockStart: () => call<void>("dock_start"),
  dockSearch: () => call<void>("dock_search"),
  dockTrayClick: (id: string) => call<void>("dock_tray_click", { id }),
  dockTrayAction: (id: string, action: "left" | "double" | "right") =>
    desktop() ? call<void>("dock_tray_action", { id, action }) : Promise.resolve(),
  dockTrayMove: (id: string, hidden: boolean, targetIndex?: number) =>
    desktop()
      ? call<void>("dock_tray_move", { id, hidden, targetIndex: targetIndex ?? null })
      : Promise.resolve(),
  dockTrayDragStart: (id: string, source: "flyout" | "bar", icon?: string) =>
    desktop()
      ? call<void>("dock_tray_drag_start", { id, source, icon: icon ?? null })
      : Promise.resolve(),
  dockAppsReorder: (key: string, targetIndex: number) =>
    desktop() ? call<void>("dock_apps_reorder", { key, targetIndex }) : Promise.resolve(),
  dockAppsDragging: (active: boolean) =>
    desktop() ? call<void>("dock_apps_dragging", { active }) : Promise.resolve(),
  dockAppMenuOpen: (key: string, anchorX: number, anchorY: number) =>
    desktop()
      ? call<boolean>("dock_app_menu_open", { key, anchorX, anchorY })
      : Promise.resolve(true),
  dockAppMenuInfo: () =>
    desktop()
      ? call<DockAppMenuInfo | null>("dock_app_menu_info")
      : Promise.resolve<DockAppMenuInfo>({
          orderKey: "pin:explorer",
          title: "Проводник",
          icon: "",
          running: true,
          pinned: true,
          minimized: false,
          maximized: false,
          canLaunch: true,
          canRunAsAdmin: true,
          canOpenLocation: true,
          canPin: false,
          windowCount: 1,
        }),
  dockAppMenuAction: (key: string, action: DockAppMenuAction) =>
    desktop() ? call<void>("dock_app_menu_action", { key, action }) : Promise.resolve(),
  dockPlace: (width: number, height: number, seq: number) =>
    call<number>("dock_place", { width, height, seq }),
  dockReveal: (open: boolean, ms: number) => call<void>("dock_reveal", { open, ms }),
  dockRevealZonePreview: (show: boolean, revealZone: number, revealWidth: number) =>
    desktop()
      ? call<void>("dock_reveal_zone_preview", { show, revealZone, revealWidth })
      : Promise.resolve(),
  dockFlyoutToggle: (
    kind: DockFlyoutKind,
    width: number,
    height: number,
    align: "left" | "center" | "right" = "right",
  ) =>
    desktop()
      ? call<boolean>("dock_flyout_toggle", { kind, width, height, align })
      : Promise.resolve(true),
  dockFlyoutResize: (width: number, height: number) =>
    desktop() ? call<void>("dock_flyout_resize", { width, height }) : Promise.resolve(),
  dockFlyoutClose: () => (desktop() ? call<void>("dock_flyout_close") : Promise.resolve()),
  dockFlyoutFocusable: (allow: boolean) =>
    desktop() ? call<void>("dock_flyout_focusable", { allow }) : Promise.resolve(),
  dockFlyoutState: () =>
    desktop() ? call<DockFlyoutKind | null>("dock_flyout_state") : Promise.resolve(null),
  dockOpenSettings: (uri: string) =>
    desktop() ? call<void>("dock_open_settings", { uri }) : Promise.resolve(),
  dockPreviewShow: (
    hwnd: string,
    title: string,
    anchorX: number,
    anchorY: number,
    windows?: DockAppWindow[],
    options?: { force?: boolean; toggle?: boolean },
  ) =>
    desktop()
      ? call<boolean>("dock_preview_show", {
          hwnd,
          title,
          anchorX,
          anchorY,
          windows: windows ?? null,
          force: options?.force ?? false,
          toggle: options?.toggle ?? false,
        })
      : Promise.resolve(false),
  dockPreviewHide: (delayMs = 0) =>
    desktop() ? call<void>("dock_preview_hide", { delayMs }) : Promise.resolve(),
  dockLangList: () =>
    desktop()
      ? call<DockLangItem[]>("dock_lang_list")
      : Promise.resolve([
          { hkl: "0x4190419", code: "РУС", name: "Русский", layoutName: "Русская", active: true },
          {
            hkl: "0x4090409",
            code: "ENG",
            name: "Английский (США)",
            layoutName: "США",
            active: false,
          },
        ]),
  dockLangSet: (hkl: string) =>
    desktop() ? call<void>("dock_lang_set", { hkl }) : Promise.resolve(),
  dockNotificationsList: () =>
    desktop()
      ? call<DockNotificationsSnapshot>("dock_notifications_list")
      : Promise.resolve({ dnd: false, items: [] }),
  dockNotificationDismiss: (id: string) =>
    desktop()
      ? call<DockNotificationsSnapshot>("dock_notification_dismiss", { id })
      : Promise.resolve({ dnd: false, items: [] }),
  dockNotificationsClear: () =>
    desktop()
      ? call<DockNotificationsSnapshot>("dock_notifications_clear")
      : Promise.resolve({ dnd: false, items: [] }),
  dockDndSet: (value: boolean) =>
    desktop()
      ? call<DockNotificationsSnapshot>("dock_dnd_set", { value })
      : Promise.resolve({ dnd: value, items: [] }),
  dockQuickState: () =>
    desktop()
      ? call<DockQuickState>("dock_quick_state")
      : Promise.resolve({
          wifiAvailable: true,
          wifiEnabled: true,
          wifiSsid: "TP-Link_5G",
          btAvailable: true,
          btEnabled: true,
          btLabel: "Не подключено",
          nightLight: false,
          volume: 62,
          muted: false,
          outputName: "Динамики",
        }),
  dockWifiToggle: (enabled: boolean) =>
    desktop()
      ? call<DockQuickState>("dock_wifi_toggle", { enabled })
      : Promise.resolve({
          wifiAvailable: true,
          wifiEnabled: enabled,
          wifiSsid: enabled ? "TP-Link_5G" : "",
          btAvailable: true,
          btEnabled: true,
          btLabel: "Не подключено",
          nightLight: false,
          volume: 62,
          muted: false,
          outputName: "Динамики",
        }),
  dockWifiList: (scan = true) =>
    desktop()
      ? call<DockWifiNetwork[]>("dock_wifi_list", { scan })
      : Promise.resolve([
          { ssid: "TP-Link_5G", signal: 92, secured: true, connected: true, hasProfile: true },
          { ssid: "Home_2.4G", signal: 74, secured: true, connected: false, hasProfile: true },
          { ssid: "Guest", signal: 48, secured: false, connected: false, hasProfile: false },
        ]),
  dockWifiConnect: (ssid: string, password?: string, autoConnect = true) =>
    desktop()
      ? call<DockQuickState>("dock_wifi_connect", {
          ssid,
          password: password ?? null,
          autoConnect,
        })
      : Promise.resolve({
          wifiAvailable: true,
          wifiEnabled: true,
          wifiSsid: ssid,
          btAvailable: true,
          btEnabled: true,
          btLabel: "Не подключено",
          nightLight: false,
          volume: 62,
          muted: false,
          outputName: "Динамики",
        }),
  dockWifiDisconnect: () =>
    desktop()
      ? call<DockQuickState>("dock_wifi_disconnect")
      : Promise.resolve({
          wifiAvailable: true,
          wifiEnabled: true,
          wifiSsid: "",
          btAvailable: true,
          btEnabled: true,
          btLabel: "Не подключено",
          nightLight: false,
          volume: 62,
          muted: false,
          outputName: "Динамики",
        }),
  dockBtToggle: (enabled: boolean) =>
    desktop()
      ? call<DockQuickState>("dock_bt_toggle", { enabled })
      : Promise.resolve({
          wifiAvailable: true,
          wifiEnabled: true,
          wifiSsid: "TP-Link_5G",
          btAvailable: true,
          btEnabled: enabled,
          btLabel: enabled ? "Не подключено" : "Выкл.",
          nightLight: false,
          volume: 62,
          muted: false,
          outputName: "Динамики",
        }),
  dockBtList: () =>
    desktop()
      ? call<DockBtDevice[]>("dock_bt_list")
      : Promise.resolve([
          {
            id: "1",
            address: "001122334455",
            name: "AirPods Pro",
            kind: "headphones",
            connected: false,
            battery: 88,
          },
          {
            id: "2",
            address: "AABBCCDDEEFF",
            name: "MX Master 3S",
            kind: "mouse",
            connected: true,
            battery: 72,
          },
        ]),
  dockBtToggleDevice: (address: string, connect: boolean) =>
    desktop()
      ? call<DockQuickState>("dock_bt_toggle_device", { address, connect })
      : Promise.resolve({
          wifiAvailable: true,
          wifiEnabled: true,
          wifiSsid: "TP-Link_5G",
          btAvailable: true,
          btEnabled: true,
          btLabel: connect ? "Подключено" : "Не подключено",
          nightLight: false,
          volume: 62,
          muted: false,
          outputName: "Динамики",
        }),
  dockNightLightToggle: (enabled: boolean) =>
    desktop()
      ? call<DockQuickState>("dock_night_light_toggle", { enabled })
      : Promise.resolve({
          wifiAvailable: true,
          wifiEnabled: true,
          wifiSsid: "TP-Link_5G",
          btAvailable: true,
          btEnabled: true,
          btLabel: "Не подключено",
          nightLight: enabled,
          volume: 62,
          muted: false,
          outputName: "Динамики",
        }),
  dockVolumeSet: (level: number) =>
    desktop() ? call<void>("dock_volume_set", { level }) : Promise.resolve(),
  dockVolumeMute: (muted: boolean) =>
    desktop() ? call<void>("dock_volume_mute", { muted }) : Promise.resolve(),
  dockAudioOutputs: () =>
    desktop()
      ? call<AudioDevice[]>("dock_audio_outputs")
      : Promise.resolve<AudioDevice[]>([
          { id: "1", name: "Наушники (AirPods Pro)", form: "headphones", selected: true },
          { id: "2", name: "Динамики (Realtek Audio)", form: "speakers", selected: false },
        ]),
  dockAudioSelect: (id: string) =>
    desktop()
      ? call<DockQuickState>("dock_audio_select", { id })
      : Promise.resolve({
          wifiAvailable: true,
          wifiEnabled: true,
          wifiSsid: "TP-Link_5G",
          btAvailable: true,
          btEnabled: true,
          btLabel: "Не подключено",
          nightLight: false,
          volume: 62,
          muted: false,
          outputName: "Выход",
          micAvailable: true,
          micVolume: 86,
          micMuted: false,
        }),
  dockMicMute: () =>
    desktop()
      ? call<DockQuickState>("dock_mic_mute")
      : Promise.resolve({
          wifiAvailable: true,
          wifiEnabled: true,
          wifiSsid: "TP-Link_5G",
          btAvailable: true,
          btEnabled: true,
          btLabel: "Не подключено",
          nightLight: false,
          volume: 62,
          muted: false,
          outputName: "Выход",
          micAvailable: true,
          micVolume: 86,
          micMuted: true,
        }),
  pickObsidianFolder: () =>
    desktop() ? call<string | null>("pick_obsidian_folder") : Promise.resolve(null),
  setObsidianPath: (path: string) => call<WindowPrefs>("set_obsidian_path", { path }),
  setObsidianAppendLast: (value: boolean) =>
    call<WindowPrefs>("set_obsidian_append_last", { value }),
  setLoadColorApps: (value: boolean) =>
    call<WindowPrefs>("set_load_color_apps", { value }),
  setUpsLink: (link: UpsLink) =>
    desktop()
      ? call<WindowPrefs>("set_ups_link", { link })
      : Promise.resolve(patchSampleWindowPrefs({ ups: link })),
  setUpsShowTemperature: (value: boolean) =>
    desktop()
      ? call<WindowPrefs>("set_ups_show_temperature", { value })
      : Promise.resolve(patchSampleWindowPrefs({ upsShowTemperature: value })),
  setPanelIgnoredPorts: (ports: string[]) =>
    desktop()
      ? call<WindowPrefs>("set_panel_ignored_ports", { ports })
      : Promise.resolve(patchSampleWindowPrefs({ panelIgnoredPorts: ports })),
  setZones: (value: ZonesPrefs) =>
    desktop()
      ? call<WindowPrefs>("set_zones", { value })
      : Promise.resolve(patchSampleWindowPrefs({ zones: value })),
  zonesMove: (dir: -1 | 1) =>
    desktop() ? call<void>("zones_move", { dir }) : Promise.resolve(),
  zonesFancyzonesLayouts: () =>
    desktop() ? call<FancyZonesLayout[]>("zones_fancyzones_layouts") : Promise.resolve([]),
  status: () =>
    desktop()
      ? call<{ shortcutError: string | null }>("app_status")
      : Promise.resolve({ shortcutError: null }),
  resetAllData: () =>
    desktop()
      ? call<void>("reset_all_data")
      : Promise.resolve().then(() => {
          window.location.reload();
        }),
  exportConfigBundle: (frontend: Record<string, unknown>) =>
    desktop()
      ? call<string>("export_config_bundle", { frontend })
      : Promise.resolve(
          JSON.stringify(
            {
              format: "lumen-config",
              version: 1,
              appVersion: "0.10.0",
              exportedAt: Date.now(),
              prefs: getSampleWindowPrefs(),
              frontend,
            },
            null,
            2,
          ),
        ),
  exportConfigSaveDialog: (content: string) =>
    desktop() ? call<boolean>("export_config_save_dialog", { content }) : Promise.resolve(false),
  importConfigOpenDialog: () =>
    desktop() ? call<string | null>("import_config_open_dialog") : Promise.resolve(null),
  importConfigBundle: (rawJson: string) =>
    desktop()
      ? call<ImportConfigResult>("import_config_bundle", { rawJson })
      : Promise.resolve().then(() => {
          const parsed = JSON.parse(rawJson) as {
            format?: string;
            version?: number;
            prefs?: Partial<WindowPrefs>;
            frontend?: Record<string, unknown> | null;
          };
          if (parsed.format !== "lumen-config" || parsed.version !== 1 || !parsed.prefs) {
            throw new Error("Некорректный файл профиля Lumen");
          }
          const prefs = patchSampleWindowPrefs(parsed.prefs);
          return {
            prefs,
            sections: ["Настройки и хоткеи"],
            frontend: parsed.frontend ?? null,
          } satisfies ImportConfigResult;
        }),
};
