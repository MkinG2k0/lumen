import React, { Suspense, lazy } from "react";
import ReactDOM from "react-dom/client";

import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { ErrorBoundary } from "@app/error-boundary";
import "@app/styles.css";
import { desktop } from "@shared/api";
import { bindCaret } from "@shared/lib/caret";
import { restoreThemeOnStartup, subscribeThemeSync } from "@shared/lib/theme";

const App = lazy(() => import("@app/App"));
const AudioPopupWindow = lazy(() =>
  import("@features/audio/popup-window").then((m) => ({ default: m.AudioPopupWindow })),
);
const ClipboardPopupWindow = lazy(() =>
  import("@features/clipboard/popup-window").then((m) => ({ default: m.ClipboardPopupWindow })),
);
const VolumeOsdWindow = lazy(() =>
  import("@features/audio/volume-osd").then((m) => ({ default: m.VolumeOsdWindow })),
);
const ScreenshotOverlay = lazy(() =>
  import("@features/capture/overlay/screen").then((m) => ({ default: m.ScreenshotOverlay })),
);
const HudOverlayWindow = lazy(() =>
  import("@features/hud/hud-overlay-window").then((m) => ({ default: m.HudOverlayWindow })),
);
const StartMenuScreen = lazy(() =>
  import("@features/start-menu/window").then((m) => ({ default: m.StartMenuScreen })),
);
const DockEditorScreen = lazy(() =>
  import("@features/taskbar/editor/editor-window").then((m) => ({ default: m.DockEditorScreen })),
);
const DockFlyoutScreen = lazy(() =>
  import("@features/taskbar/flyout/screen").then((m) => ({ default: m.DockFlyoutScreen })),
);
const DockModuleScreen = lazy(() =>
  import("@features/taskbar/module-window").then((m) => ({ default: m.DockModuleScreen })),
);
const DockScreen = lazy(() =>
  import("@features/taskbar/window").then((m) => ({ default: m.DockScreen })),
);
const NoticeWindow = lazy(() =>
  import("@shared/notifications/notice-window").then((m) => ({ default: m.NoticeWindow })),
);
const BrowserToastHost = lazy(() =>
  import("@shared/notifications/browser-toast-host").then((m) => ({ default: m.BrowserToastHost })),
);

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
const clipboardWin =
  !noticeWin &&
  !hudWin &&
  !volumeOsdWin &&
  !screenshotWin &&
  !startMenuWin &&
  !dockFlyoutWin &&
  !dockEditorWin &&
  !dockModuleId &&
  !dockWin &&
  (params.get("clipboard") === "1" || dockLabel === "clipboard");
const audioWin =
  !noticeWin &&
  !hudWin &&
  !volumeOsdWin &&
  !screenshotWin &&
  !startMenuWin &&
  !dockFlyoutWin &&
  !dockEditorWin &&
  !dockModuleId &&
  !dockWin &&
  !clipboardWin &&
  (params.get("audio") === "1" || dockLabel === "audio");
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
  void import("@shared/lib/battery-forecast").then((m) => m.startBatterySampler());
  void import("@shared/lib/ups-history").then((m) => m.startUpsSampler());
}
if (!dockWin && !dockFlyoutWin && !startMenuWin && !dockEditorWin && !dockModuleId) {
  subscribeThemeSync();
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <Suspense fallback={null}>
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
        ) : clipboardWin ? (
          <ClipboardPopupWindow />
        ) : audioWin ? (
          <AudioPopupWindow />
        ) : (
          <>
            <App />
            {!desktop() ? <BrowserToastHost /> : null}
          </>
        )}
      </Suspense>
    </ErrorBoundary>
  </React.StrictMode>,
);
