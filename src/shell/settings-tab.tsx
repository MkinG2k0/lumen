import { useLocation } from "react-router";

import { SettingsView } from "./settings";
import {
  applyAudioFollowPlug,
  applyAutostart,
  applyClipboardCloseOnPaste,
  applyClipboardLayout,
  applyCloseOutside,
  applyFeature,
  applyHotkey,
  applyHotkeyHints,
  applyLoadColorApps,
  applyNavOrder,
  applyObsidianAppendLast,
  applyObsidianPath,
  applyRememberLastMode,
  applyThemeChoice,
  applyWindowSize,
  clearAi,
  clearApiKey,
  importApiKey,
  saveAi,
  saveApiKey,
} from "./main-actions";
import { useMainState } from "./main-state";
import { tabFromPathname } from "./paths";
import { useGoTab } from "./use-go-tab";

export function SettingsTab() {
  const state = useMainState();
  const go = useGoTab();
  const { pathname } = useLocation();

  return (
    <SettingsView
      status={state.keyStatus}
      busy={state.keyBusy}
      aiStatus={state.aiStatus}
      aiBusy={state.aiBusy}
      closeOutside={state.closeOutside}
      rememberLastMode={state.rememberLastMode}
      hotkeyHints={state.hotkeyHints}
      hotkeys={state.hotkeys}
      theme={state.theme}
      clipboardLayout={state.clipboardLayout}
      clipboardCloseOnPaste={state.clipboardCloseOnPaste}
      audioFollowPlug={state.audioFollowPlug}
      autostart={state.autostart}
      windowWidth={state.windowWidth}
      windowHeight={state.windowHeight}
      features={state.features}
      obsidianPath={state.obsidianPath}
      obsidianAppendLast={state.obsidianAppendLast}
      loadColorApps={state.loadColorApps}
      navOrder={state.navOrder}
      onNavOrder={(order) => applyNavOrder(state, order)}
      onHotkey={(action, value) => applyHotkey(state, action, value)}
      onClipboardLayout={(value) => applyClipboardLayout(state, value)}
      onClipboardCloseOnPaste={(value) => applyClipboardCloseOnPaste(state, value)}
      onAudioFollowPlug={(value) => applyAudioFollowPlug(state, value)}
      onTheme={(value) => applyThemeChoice(state, value)}
      onObsidianPath={(path) => applyObsidianPath(state, path)}
      onObsidianAppendLast={(value) => applyObsidianAppendLast(state, value)}
      onLoadColorApps={(value) => applyLoadColorApps(state, value)}
      onFeature={async (id, value) => {
        if (!value && tabFromPathname(pathname) === id) go("home");
        await applyFeature(state, id, value);
      }}
      onCloseOutside={(value) => applyCloseOutside(state, value)}
      onRememberLastMode={(value) => applyRememberLastMode(state, value)}
      onHotkeyHints={(value) => applyHotkeyHints(state, value)}
      onWindowSize={(width, height) => applyWindowSize(state, width, height)}
      onAutostart={(value) => applyAutostart(state, value)}
      onSave={(key) => saveApiKey(state, key)}
      onImport={() => importApiKey(state)}
      onClear={() => clearApiKey(state)}
      onSaveAi={(apiKey, endpoint) => saveAi(state, apiKey, endpoint)}
      onClearAi={() => clearAi(state)}
    />
  );
}
