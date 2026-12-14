import React from "react";
import ReactDOM from "react-dom/client";

import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { getCurrentWindow } from "@tauri-apps/api/window";

import App from "@app/App";
import { ErrorBoundary } from "@app/error-boundary";
import "@app/styles.css";
import { VolumeOsdWindow } from "@features/audio";
import { ScreenshotOverlay } from "@features/capture";
import { HudOverlayWindow } from "@features/hud";
import { StartMenuScreen } from "@features/start-menu";
import {
  DockEditorScreen,
  DockFlyoutScreen,
  DockModuleScreen,
  DockScreen,
} from "@features/taskbar";
import { desktop } from "@shared/api";
import { startBatterySampler } from "@shared/lib/battery-forecast";
import { startUpsSampler } from "@shared/lib/ups-history";
import { bindCaret } from "@shared/lib/caret";
import { restoreThemeOnStartup, subscribeThemeSync } from "@shared/lib/theme";
import { BrowserToastHost, NoticeWindow } from "@shared/notifications";

restoreThemeOnStartup();

const params = new URLSearchParams(window.location.search);
const browserStudio = !desktop() && params.get("studio") === "1";
const browserClipboard = !desktop() && params.get("clipboard") === "1";
const browserAudio = !desktop() && params.get("audio") === "1";
const dockLabel = desktop() ? getCurrentWindow().label : "";
const noticeWin = params.get("notice") === "1" || dockLabel === "notice";
const hudWin = !noticeWin && (params.get("hud") === "1" || dockLabel === "hud");
const volumeOsdWin =
  !noticeWin && !hudWin && (params.get("volume-osd") === "1" || dockLabel === "volume-osd");
const screenshotWin =
  !noticeWin &&
  !hudWin &&
  !volumeOsdWin &&
  (params.get("screenshot") === "1" || dockLabel === "screenshot");
const startMenuWin =
  !noticeWin &&
  !hudWin &&
  !volumeOsdWin &&
  !screenshotWin &&
  (params.get("start-menu") === "1" || dockLabel === "start-menu");
const dockFlyoutWin =
  !noticeWin &&
  !hudWin &&
  !volumeOsdWin &&
  !screenshotWin &&
  !startMenuWin &&
  (params.get("dock-flyout") === "1" || dockLabel === "dock-flyout");
const dockEditorWin =
  !noticeWin &&
  !hudWin &&
  !volumeOsdWin &&
  !screenshotWin &&
  !startMenuWin &&
  !dockFlyoutWin &&
  (params.get("dock-editor") === "1" || dockLabel === "dock-editor");
const dockModuleId =
  !noticeWin &&
  !hudWin &&
  !volumeOsdWin &&
  !screenshotWin &&
  !startMenuWin &&
  !dockFlyoutWin &&
  !dockEditorWin
    ? (params.get("dock-module") ??
        (dockLabel.startsWith("dock-mod-") ? dockLabel.slice("dock-mod-".length) : null))
    : null;
const dockWin =
  !noticeWin &&
  !hudWin &&
  !volumeOsdWin &&
  !screenshotWin &&
  !startMenuWin &&
  !dockFlyoutWin &&
  !dockEditorWin &&
  !dockModuleId &&
  (params.get("dock") === "1" ||
    dockLabel === "dock" ||
    dockLabel === "dock-tools" ||
    dockLabel === "dock-sensors");
if (
  !desktop() &&
  !browserStudio &&
  !browserClipboard &&
  !browserAudio &&
  !dockWin &&
  !dockFlyoutWin &&
  !dockEditorWin &&
  !dockModuleId &&
  !startMenuWin &&
  !screenshotWin &&
  !noticeWin &&
  !hudWin &&
  !volumeOsdWin
) {
  document.documentElement.classList.add("preview");
}
if (!desktop() && dockWin) document.documentElement.classList.add("dock-preview");
if (!desktop() && startMenuWin) document.documentElement.classList.add("start-menu-preview");
bindCaret();
if (browserStudio || (desktop() && getCurrentWindow().label === "studio")) {
  document.documentElement.classList.add("studio");
}
if (browserClipboard || (desktop() && getCurrentWindow().label === "clipboard")) {
  document.documentElement.classList.add("clipboard-win");
}
if (browserAudio || (desktop() && getCurrentWindow().label === "audio")) {
  document.documentElement.classList.add("audio-win");
}
if (screenshotWin) document.documentElement.classList.add("screenshot-win");
if (dockWin || dockModuleId) document.documentElement.classList.add("dock-win");
if (dockEditorWin) document.documentElement.classList.add("hud-win");
if (dockFlyoutWin) document.documentElement.classList.add("dock-flyout-win");
if (startMenuWin) document.documentElement.classList.add("start-menu-win");
if (noticeWin) document.documentElement.classList.add("notice-win");
if (hudWin) document.documentElement.classList.add("hud-win");
if (volumeOsdWin) document.documentElement.classList.add("volume-osd-win");
const sideSurface =
  document.documentElement.classList.contains("studio") ||
  document.documentElement.classList.contains("clipboard-win") ||
  document.documentElement.classList.contains("audio-win") ||
  document.documentElement.classList.contains("screenshot-win") ||
  document.documentElement.classList.contains("notice-win") ||
  document.documentElement.classList.contains("hud-win") ||
  document.documentElement.classList.contains("volume-osd-win") ||
  document.documentElement.classList.contains("dock-win") ||
  document.documentElement.classList.contains("dock-flyout-win") ||
  document.documentElement.classList.contains("start-menu-win");
if (!sideSurface) {
  startBatterySampler();
  startUpsSampler();
}
if (!dockWin && !dockFlyoutWin && !startMenuWin && !dockEditorWin && !dockModuleId) {
  subscribeThemeSync();
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      {noticeWin ? (
        <NoticeWindow />
      ) : hudWin ? (
        <HudOverlayWindow />
      ) : volumeOsdWin ? (
        <VolumeOsdWindow />
      ) : screenshotWin ? (
        <ScreenshotOverlay />
      ) : startMenuWin ? (
        <StartMenuScreen />
      ) : dockFlyoutWin ? (
        <DockFlyoutScreen />
      ) : dockEditorWin ? (
        <DockEditorScreen />
      ) : dockModuleId ? (
        <DockModuleScreen blockId={dockModuleId} />
      ) : dockWin ? (
        <DockScreen />
      ) : (
        <>
          <App />
          {!desktop() ? <BrowserToastHost /> : null}
        </>
      )}
    </ErrorBoundary>
  </React.StrictMode>,
);
