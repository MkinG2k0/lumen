import { useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import isString from "lodash/isString";
import { Outlet, useLocation, useNavigate } from "react-router";

import { api, desktop } from "../api";
import { devLog } from "../lib/dev-log";
import { isMode, modeAllowed } from "../types";
import { BoardStream } from "../platform/panel/board-stream";
import { FeatureSettingsHost } from "./settings";
import { Shell } from "./frame";
import {
  applyAudioFollowPlug,
  applyClipboardCloseOnPaste,
  applyClipboardLayout,
  applyHotkey,
  applyLoadColorApps,
  applyObsidianAppendLast,
  applyObsidianPath,
} from "./main-actions";
import { useMainState } from "./main-state";
import { tabFromPathname, tabPath } from "./paths";

export function MainLayout() {
  const state = useMainState();
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const mode = tabFromPathname(pathname) ?? "home";
  const skipLastMode = useRef(true);

  useEffect(() => {
    const tab = tabFromPathname(pathname);
    if (!pathname.startsWith("/main")) return;
    if (tab && modeAllowed(tab, state.features)) return;
    navigate(tabPath("home"), { replace: true });
  }, [navigate, pathname, state.features]);

  useEffect(() => {
    state.setFeatureSettings(null);
  }, [pathname, state.setFeatureSettings]);

  useEffect(() => {
    if (pathname !== tabPath("settings")) return;
    void api.keyStatus().then(state.setKeyStatus).catch(() => undefined);
    void api.aiConfig().then(state.setAiStatus).catch(() => undefined);
  }, [pathname, state.setAiStatus, state.setKeyStatus]);

  useEffect(() => {
    if (!desktop()) return;
    const tab = tabFromPathname(pathname);
    devLog(`вкладка ${tab ?? pathname}`);
    if (!tab) return;
    if (skipLastMode.current) {
      skipLastMode.current = false;
      return;
    }
    void api.setLastMode(tab).catch(() => undefined);
  }, [pathname]);

  useEffect(() => {
    if (!desktop()) return;
    let beat = 0;
    const id = window.setInterval(() => {
      beat += 1;
      devLog(`beat ${beat}`);
    }, 2000);
    return () => window.clearInterval(id);
  }, []);

  useEffect(() => {
    if (!desktop()) return;
    const sub = listen<string>("visor-open", (event) => {
      if (isString(event.payload) && isMode(event.payload)) navigate(tabPath(event.payload));
    });
    return () => {
      void sub.then((stop) => stop());
    };
  }, [navigate]);

  return (
    <Shell
      mode={mode}
      pinned={state.pinned}
      features={state.features}
      hotkeyHints={state.hotkeyHints}
      hotkeys={state.hotkeys}
      toast={state.toast}
      shortcutError={state.shortcutError}
      onHide={state.onHide}
      onPin={state.onPin}
      onDrag={state.onDrag}
      onFeatureSettings={state.setFeatureSettings}
      navOrder={state.navOrder}
    >
      <Outlet />
      {desktop() ? <BoardStream /> : null}
      {state.featureSettings ? (
        <FeatureSettingsHost
          featureId={state.featureSettings}
          hotkeys={state.hotkeys}
          obsidianPath={state.obsidianPath}
          obsidianAppendLast={state.obsidianAppendLast}
          loadColorApps={state.loadColorApps}
          clipboardLayout={state.clipboardLayout}
          clipboardCloseOnPaste={state.clipboardCloseOnPaste}
          audioFollowPlug={state.audioFollowPlug}
          onClose={() => state.setFeatureSettings(null)}
          onHotkey={(action, value) => {
            void applyHotkey(state, action, value);
          }}
          onObsidianPath={(path) => {
            void applyObsidianPath(state, path);
          }}
          onObsidianAppendLast={(value) => {
            void applyObsidianAppendLast(state, value);
          }}
          onLoadColorApps={(value) => {
            void applyLoadColorApps(state, value);
          }}
          onClipboardLayout={(value) => {
            void applyClipboardLayout(state, value);
          }}
          onClipboardCloseOnPaste={(value) => {
            void applyClipboardCloseOnPaste(state, value);
          }}
          onAudioFollowPlug={(value) => {
            void applyAudioFollowPlug(state, value);
          }}
        />
      ) : null}
    </Shell>
  );
}
