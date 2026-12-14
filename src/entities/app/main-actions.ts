import {
  CATALOG,
  defaultFeatures,
  effectiveFeatures,
  featureEntry,
  resolveInstalledFeatures,
  toggleHubHidden,
  toggleNavHidden,
  writeHubHideToolbar,
  writeHubHidden,
  writeNavHidden,
  writeNavOrder,
} from "@entities/feature";
import { api, desktop } from "@shared/api";
import { devLog } from "@shared/lib/dev-log";
import type { HotkeyActionId } from "@shared/lib/hotkeys";
import { applyTheme, writeStoredTheme } from "@shared/lib/theme";
import { setUpsPollMs } from "@shared/lib/ups-history";
import { notify } from "@shared/notifications";
import {
  clampNotificationPrefs,
  clampWindowMargin,
  clampZonesPrefs,
  DEFAULT_AI_ENDPOINT,
  isClipboardLayout,
  isUiTheme,
  isWindowMonitor,
  isWindowPosition,
  readUpsLink,
  type ClipboardLayout,
  type FeatureId,
  type Mode,
  type NotificationPrefs,
  type UiTheme,
  type UpsLink,
  type WindowMonitor,
  type WindowPosition,
  type ZonesPrefs,
} from "@shared/model/types";
import type { MainState } from "./main-state";

const HOTKEY_HINTS_KEY = "lumen.hotkeyHints";

function writeHotkeyHints(value: boolean) {
  try {
    window.localStorage.setItem(HOTKEY_HINTS_KEY, value ? "1" : "0");
  } catch {
    /* ignore */
  }
}

export async function applyHotkey(state: MainState, action: HotkeyActionId, value: string) {
  if (!desktop()) {
    state.setHotkeys((current) => ({ ...current, [action]: value }));
    return;
  }
  const next = await api.setHotkey(action, value);
  if (next.hotkeys && typeof next.hotkeys === "object") {
    state.setHotkeys(next.hotkeys as MainState["hotkeys"]);
  } else {
    state.setHotkeys((current) => ({ ...current, [action]: value }));
  }
  void api
    .status()
    .then((status) => state.setShortcutError(status.shortcutError))
    .catch(() => undefined);
}

export async function applyClipboardLayout(state: MainState, value: ClipboardLayout) {
  state.setClipboardLayout(value);
  if (!desktop()) return;
  try {
    const next = await api.setClipboardLayout(value);
    if (typeof next.clipboardLayout === "string" && isClipboardLayout(next.clipboardLayout)) {
      state.setClipboardLayout(next.clipboardLayout);
    }
  } catch {
    /* UI already updated */
  }
}

export async function applyClipboardCloseOnPaste(state: MainState, value: boolean) {
  state.setClipboardCloseOnPaste(value);
  if (!desktop()) return;
  try {
    const next = await api.setClipboardCloseOnPaste(value);
    state.setClipboardCloseOnPaste(next.clipboardCloseOnPaste !== false);
  } catch {
    /* UI already updated */
  }
}

export async function applyClipboardShowSaveButton(state: MainState, value: boolean) {
  state.setClipboardShowSaveButton(value);
  if (!desktop()) return;
  try {
    const next = await api.setClipboardShowSaveButton(value);
    state.setClipboardShowSaveButton(next.clipboardShowSaveButton !== false);
  } catch {
    /* UI already updated */
  }
}

export async function applyClipboardSaveDir(state: MainState, path: string | null) {
  const normalized = path?.trim() ?? "";
  if (!desktop()) {
    state.setClipboardSaveDir(normalized);
    return;
  }
  const next = await api.setClipboardSaveDir(normalized || null);
  state.setClipboardSaveDir(
    typeof next.clipboardSaveDir === "string" ? next.clipboardSaveDir : normalized,
  );
}

export async function applyClipboardSize(state: MainState, width: number, height: number) {
  const clampedW = Math.round(Math.min(960, Math.max(320, width)));
  const clampedH = Math.round(Math.min(900, Math.max(360, height)));
  if (!desktop()) {
    state.setClipboardWidth(clampedW);
    state.setClipboardHeight(clampedH);
    return;
  }
  const next = await api.setClipboardSize(clampedW, clampedH);
  state.setClipboardWidth(
    typeof next.clipboardW === "number" && Number.isFinite(next.clipboardW)
      ? Math.round(next.clipboardW)
      : clampedW,
  );
  state.setClipboardHeight(
    typeof next.clipboardH === "number" && Number.isFinite(next.clipboardH)
      ? Math.round(next.clipboardH)
      : clampedH,
  );
}

export async function applyThemeChoice(state: MainState, value: UiTheme) {
  state.setTheme(value);
  applyTheme(value);
  writeStoredTheme(value);
  if (!desktop()) return;
  try {
    const next = await api.setTheme(value);
    if (typeof next.theme === "string" && isUiTheme(next.theme)) {
      state.setTheme(next.theme);
      applyTheme(next.theme);
      writeStoredTheme(next.theme);
    }
  } catch {
    /* UI already updated */
  }
}

export async function applyUpsLink(state: MainState, link: UpsLink) {
  if (!desktop()) {
    state.setUps(link);
    setUpsPollMs(link.pollMs);
    return;
  }
  const next = await api.setUpsLink(link);
  const saved = readUpsLink(next.ups);
  setUpsPollMs(saved.pollMs);
  state.setUps(saved);
}

export async function applyUpsShowTemperature(state: MainState, value: boolean) {
  if (!desktop()) {
    state.setUpsShowTemperature(value);
    return;
  }
  const next = await api.setUpsShowTemperature(value);
  state.setUpsShowTemperature(next.upsShowTemperature === true);
}

export async function applyObsidianPath(state: MainState, path: string) {
  if (!desktop()) {
    state.setObsidianPath(path);
    return;
  }
  const next = await api.setObsidianPath(path);
  state.setObsidianPath(typeof next.obsidianPath === "string" ? next.obsidianPath : path);
}

export async function applyObsidianAppendLast(state: MainState, value: boolean) {
  if (!desktop()) {
    state.setObsidianAppendLast(value);
    return;
  }
  const next = await api.setObsidianAppendLast(value);
  state.setObsidianAppendLast(
    typeof next.obsidianAppendLast === "boolean" ? next.obsidianAppendLast : value,
  );
}

export async function applyAudioFollowPlug(state: MainState, value: boolean) {
  if (!desktop()) {
    state.setAudioFollowPlug(value);
    return;
  }
  const next = await api.setAudioFollowPlug(value);
  state.setAudioFollowPlug(next.audioFollowPlug !== false);
}

export async function applyAudioVolumeOsd(state: MainState, value: boolean) {
  if (!desktop()) {
    state.setAudioVolumeOsd(value);
    return;
  }
  const next = await api.setAudioVolumeOsd(value);
  state.setAudioVolumeOsd(next.audioVolumeOsd === true);
}

export async function applyAudioVolumeOsdStyle(
  state: MainState,
  value: "bar" | "notch",
) {
  if (!desktop()) {
    state.setAudioVolumeOsdStyle(value);
    return;
  }
  const next = await api.setAudioVolumeOsdStyle(value);
  state.setAudioVolumeOsdStyle(next.audioVolumeOsdStyle === "notch" ? "notch" : "bar");
}

export async function applyAudioVolumeOsdSide(
  state: MainState,
  value: "left" | "right" | "top" | "bottom",
) {
  if (!desktop()) {
    state.setAudioVolumeOsdSide(value);
    return;
  }
  const next = await api.setAudioVolumeOsdSide(value);
  const side = next.audioVolumeOsdSide;
  state.setAudioVolumeOsdSide(
    side === "right" || side === "top" || side === "bottom" ? side : "left",
  );
}

export async function applyLoadColorApps(state: MainState, value: boolean) {
  if (!desktop()) {
    state.setLoadColorApps(value);
    return;
  }
  const next = await api.setLoadColorApps(value);
  state.setLoadColorApps(next.loadColorApps === true);
}

export async function applyPanelIgnoredPorts(state: MainState, ports: string[]) {
  if (!desktop()) {
    state.setPanelIgnoredPorts(ports);
    return;
  }
  const next = await api.setPanelIgnoredPorts(ports);
  state.setPanelIgnoredPorts(Array.isArray(next.panelIgnoredPorts) ? next.panelIgnoredPorts : ports);
}

export async function applyZones(state: MainState, value: ZonesPrefs) {
  const clamped = clampZonesPrefs(value);
  state.setZones(clamped);
  if (!desktop()) return;
  const next = await api.setZones(clamped);
  if (next.zones) {
    state.setZones(clampZonesPrefs(next.zones));
  }
}

export async function applyScreenshotDir(state: MainState, path: string | null) {
  const normalized = path?.trim() ?? "";
  if (!desktop()) {
    state.setScreenshotDir(normalized);
    return;
  }
  const next = await api.screenshotSetDir(normalized || null);
  state.setScreenshotDir(typeof next.screenshotDir === "string" ? next.screenshotDir : normalized);
}

export async function applyNotifications(
  state: MainState,
  patch: Partial<NotificationPrefs>,
) {
  const nextValue = clampNotificationPrefs({ ...state.notifications, ...patch });
  state.setNotifications(nextValue);
  notify.setBrowserPrefs(nextValue);
  if (!desktop()) return;
  const saved = await api.setNotificationsPrefs(nextValue);
  if (saved.notifications) {
    const clamped = clampNotificationPrefs(saved.notifications);
    state.setNotifications(clamped);
    notify.setBrowserPrefs(clamped);
  }
}

function syncPrefsFeatures(
  state: MainState,
  next: {
    features: MainState["features"];
    installedFeatures?: MainState["installedFeatures"];
    extensionSettings?: MainState["extensionSettings"];
  },
) {
  const installed = resolveInstalledFeatures(next.installedFeatures, next.features);
  state.setInstalledFeatures(installed);
  state.setFeatures(effectiveFeatures({ ...defaultFeatures(), ...next.features }, installed));
  if (next.extensionSettings && typeof next.extensionSettings === "object") {
    state.setExtensionSettings(next.extensionSettings);
  }
}

export async function applyFeature(state: MainState, id: FeatureId, value: boolean) {
  if (!desktop()) {
    if (value) {
      state.setInstalledFeatures((current) => ({ ...current, [id]: true }));
    }
    state.setFeatures((current) => ({ ...current, [id]: value }));
    return;
  }
  const next = await api.setFeature(id, value);
  syncPrefsFeatures(state, next);
}

export async function applyInstallExtension(state: MainState, id: FeatureId) {
  const next = await api.installExtension(id);
  syncPrefsFeatures(state, next);
}

export async function applyUninstallExtension(state: MainState, id: FeatureId) {
  const next = await api.uninstallExtension(id);
  syncPrefsFeatures(state, next);
  const entry = featureEntry(id);
  if (entry && state.navHidden.includes(entry.mode as Mode)) {
    const nextInstalled = resolveInstalledFeatures(next.installedFeatures, next.features);
    const stillHasMode = CATALOG.some(
      (item) => item.mode === entry.mode && nextInstalled[item.id],
    );
    if (!stillHasMode) {
      applyNavHidden(
        state,
        state.navHidden.filter((mode) => mode !== entry.mode),
      );
    }
  }
}

export async function applyExtensionSetting(
  state: MainState,
  extId: FeatureId,
  key: string,
  value: unknown,
) {
  const next = await api.setExtensionSetting(extId, key, value);
  if (extId === "obsidian" && key === "appendLast") {
    state.setObsidianAppendLast(Boolean(next.obsidianAppendLast ?? value));
  } else if (extId === "obsidian" && key === "vaultPath") {
    state.setObsidianPath(typeof next.obsidianPath === "string" ? next.obsidianPath : String(value ?? ""));
  } else if (extId === "clipboard" && key === "layout" && typeof next.clipboardLayout === "string" && isClipboardLayout(next.clipboardLayout)) {
    state.setClipboardLayout(next.clipboardLayout);
  } else if (extId === "clipboard" && key === "closeOnPaste") {
    state.setClipboardCloseOnPaste(next.clipboardCloseOnPaste !== false);
  } else if (extId === "clipboard" && key === "showSaveButton") {
    state.setClipboardShowSaveButton(next.clipboardShowSaveButton !== false);
  } else if (extId === "clipboard" && key === "saveDir") {
    state.setClipboardSaveDir(
      typeof next.clipboardSaveDir === "string" ? next.clipboardSaveDir : String(value ?? ""),
    );
  } else if (extId === "audio" && key === "followPlug") {
    state.setAudioFollowPlug(next.audioFollowPlug !== false);
  } else if (extId === "load" && key === "colorApps") {
    state.setLoadColorApps(next.loadColorApps === true);
  } else if (extId === "ups" && key === "showTemperature") {
    state.setUpsShowTemperature(next.upsShowTemperature === true);
  } else if (next.extensionSettings && typeof next.extensionSettings === "object") {
    state.setExtensionSettings(next.extensionSettings);
  }
}

export async function applyCloseOutside(state: MainState, value: boolean) {
  if (!desktop()) {
    state.setCloseOutside(value);
    return;
  }
  const next = await api.setCloseOutside(value);
  state.setCloseOutside(next.closeOutside);
}

export async function applyRememberLastMode(state: MainState, value: boolean) {
  if (!desktop()) {
    state.setRememberLastMode(value);
    return;
  }
  const next = await api.setRememberLastMode(value);
  state.setRememberLastMode(Boolean(next.rememberLastMode));
}

export async function applyHotkeyHints(state: MainState, value: boolean) {
  state.setHotkeyHints(value);
  writeHotkeyHints(value);
  if (!desktop()) return;
  try {
    const next = await api.setHotkeyHints(value);
    if (typeof next.hotkeyHints === "boolean") {
      state.setHotkeyHints(next.hotkeyHints);
      writeHotkeyHints(next.hotkeyHints);
    }
  } catch {
    /* UI already updated; prefs sync may catch up on next restart */
  }
}

let windowSizeEpoch = 0;

export async function applyWindowSize(state: MainState, width: number, height: number) {
  const epoch = ++windowSizeEpoch;
  devLog(`размер ${width}×${height} →`);
  state.setWindowWidth(width);
  state.setWindowHeight(height);
  if (!desktop()) return;
  const next = await api.setWindowSize(width, height);
  if (epoch !== windowSizeEpoch) {
    devLog(`размер ${width}×${height} устарел`);
    return;
  }
  state.setWindowWidth(typeof next.w === "number" ? next.w : width);
  state.setWindowHeight(typeof next.h === "number" ? next.h : height);
  devLog(`размер ${next.w}×${next.h} ←`);
}

let windowPlacementEpoch = 0;

export async function applyWindowPlacement(
  state: MainState,
  patch: { position?: WindowPosition; monitor?: WindowMonitor; margin?: number },
) {
  const epoch = ++windowPlacementEpoch;
  const position = patch.position ?? state.windowPosition;
  const monitor = patch.monitor ?? state.windowMonitor;
  const margin = clampWindowMargin(patch.margin ?? state.windowMargin);
  state.setWindowPosition(position);
  state.setWindowMonitor(monitor);
  state.setWindowMargin(margin);
  if (!desktop()) return;
  const next = await api.setWindowPlacement(position, monitor, margin);
  if (epoch !== windowPlacementEpoch) return;
  if (typeof next.windowPosition === "string" && isWindowPosition(next.windowPosition)) {
    state.setWindowPosition(next.windowPosition);
  }
  if (typeof next.windowMonitor === "string" && isWindowMonitor(next.windowMonitor)) {
    state.setWindowMonitor(next.windowMonitor);
  }
  if (typeof next.windowMargin === "number") {
    state.setWindowMargin(clampWindowMargin(next.windowMargin));
  }
}

export async function applyAutostart(state: MainState, value: boolean) {
  if (!desktop()) {
    state.setAutostart(value);
    return;
  }
  const next = await api.setAutostart(value);
  state.setAutostart(next.autostart);
}

export function applyNavOrder(state: MainState, order: MainState["navOrder"]) {
  writeNavOrder(order);
  state.setNavOrder(order);
}

export function applyNavHidden(state: MainState, hidden: MainState["navHidden"]) {
  writeNavHidden(hidden);
  state.setNavHidden(hidden);
}

export function toggleNavVisibility(state: MainState, id: Mode): boolean {
  const next = toggleNavHidden(state.navHidden, id);
  applyNavHidden(state, next);
  return next.includes(id);
}

export function applyHubHidden(state: MainState, hidden: MainState["hubHidden"]) {
  writeHubHidden(hidden);
  state.setHubHidden(hidden);
}

export function toggleHubVisibility(state: MainState, id: FeatureId): boolean {
  const next = toggleHubHidden(state.hubHidden, id);
  applyHubHidden(state, next);
  return next.includes(id);
}

export function applyHubHideToolbar(state: MainState, value: boolean) {
  writeHubHideToolbar(value);
  state.setHubHideToolbar(value);
}

export async function saveAi(state: MainState, apiKey: string, endpoint: string, model?: string) {
  state.setAiBusy(true);
  try {
    if (!desktop()) {
      state.setAiStatus({ saved: true, hint: "••••demo", endpoint, model: model ?? "" });
      state.say("ИИ API сохранён");
      return;
    }
    state.setAiStatus(await api.saveAiConfig(apiKey, endpoint, model));
    state.say("ИИ API сохранён");
  } finally {
    state.setAiBusy(false);
  }
}

export async function clearAi(state: MainState) {
  state.setAiBusy(true);
  try {
    if (!desktop()) {
      state.setAiStatus({
        saved: false,
        hint: "",
        endpoint: state.aiStatus?.endpoint ?? DEFAULT_AI_ENDPOINT,
        model: "",
      });
      state.say("ИИ API удалён");
      return;
    }
    state.setAiStatus(await api.clearAiConfig());
    state.say("ИИ API удалён");
  } finally {
    state.setAiBusy(false);
  }
}
