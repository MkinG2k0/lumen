import { defaultFeatures, writeNavOrder } from "@entities/feature";
import { api, desktop } from "@shared/api";
import { devLog } from "@shared/lib/dev-log";
import type { HotkeyActionId } from "@shared/lib/hotkeys";
import { applyTheme, writeStoredTheme } from "@shared/lib/theme";
import { setUpsPollMs } from "@shared/lib/ups-history";
import {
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

export async function applyFeature(state: MainState, id: FeatureId, value: boolean) {
  if (!desktop()) {
    state.setFeatures((current) => ({ ...current, [id]: value }));
    return;
  }
  const next = await api.setFeature(id, value);
  state.setFeatures({ ...defaultFeatures(), ...next.features });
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

export async function saveApiKey(state: MainState, key: string) {
  state.setKeyBusy(true);
  try {
    const status = await api.saveKey(key);
    state.setKeyStatus(status);
    state.refreshGrok(status.saved);
    state.say("Ключ сохранён");
  } finally {
    state.setKeyBusy(false);
  }
}

export async function importApiKey(state: MainState) {
  state.setKeyBusy(true);
  try {
    const status = await api.importKey();
    state.setKeyStatus(status);
    state.refreshGrok(status.saved);
    state.say("Ключ взят из grok login");
  } finally {
    state.setKeyBusy(false);
  }
}

export async function clearApiKey(state: MainState) {
  state.setKeyBusy(true);
  try {
    state.setKeyStatus(await api.clearKey());
    state.refreshGrok(false);
    state.say("Ключ удалён");
  } finally {
    state.setKeyBusy(false);
  }
}

export async function saveAi(state: MainState, apiKey: string, endpoint: string) {
  state.setAiBusy(true);
  try {
    if (!desktop()) {
      state.setAiStatus({ saved: true, hint: "••••demo", endpoint });
      state.say("ИИ API сохранён");
      return;
    }
    state.setAiStatus(await api.saveAiConfig(apiKey, endpoint));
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
