import React from "react";
import ReactDOM from "react-dom/client";

import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { getCurrentWindow } from "@tauri-apps/api/window";

import App from "@app/App";
import { ErrorBoundary } from "@app/error-boundary";
import "@app/styles.css";
import { StartMenuScreen } from "@features/start-menu";
import { DockFlyoutScreen, DockScreen } from "@features/taskbar";
import { desktop } from "@shared/api";
import { startBatterySampler } from "@shared/lib/battery-forecast";
import { startUpsSampler } from "@shared/lib/ups-history";
import { bindCaret } from "@shared/lib/caret";
import { restoreThemeOnStartup } from "@shared/lib/theme";
import { CopyToast } from "@shared/ui";

restoreThemeOnStartup();

const params = new URLSearchParams(window.location.search);
const browserStudio = !desktop() && params.get("studio") === "1";
const browserClipboard = !desktop() && params.get("clipboard") === "1";
const browserAudio = !desktop() && params.get("audio") === "1";
const dockLabel = desktop() ? getCurrentWindow().label : "";
const startMenuWin = params.get("start-menu") === "1" || dockLabel === "start-menu";
const dockFlyoutWin = !startMenuWin && (params.get("dock-flyout") === "1" || dockLabel === "dock-flyout");
const dockWin =
  !startMenuWin &&
  !dockFlyoutWin &&
  (params.get("dock") === "1" || dockLabel === "dock" || dockLabel === "dock-tools");
if (!desktop() && !browserStudio && !browserClipboard && !browserAudio && !dockWin && !dockFlyoutWin && !startMenuWin) {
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
if (dockWin) document.documentElement.classList.add("dock-win");
if (dockFlyoutWin) document.documentElement.classList.add("dock-flyout-win");
if (startMenuWin) document.documentElement.classList.add("start-menu-win");
const copiedWin = desktop() && getCurrentWindow().label === "copied";
if (copiedWin) document.documentElement.classList.add("copied-win");
const sideSurface =
  document.documentElement.classList.contains("studio") ||
  document.documentElement.classList.contains("clipboard-win") ||
  document.documentElement.classList.contains("audio-win") ||
  document.documentElement.classList.contains("copied-win") ||
  document.documentElement.classList.contains("dock-win") ||
  document.documentElement.classList.contains("dock-flyout-win") ||
  document.documentElement.classList.contains("start-menu-win");
if (!sideSurface) {
  startBatterySampler();
  startUpsSampler();
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      {copiedWin ? (
        <CopyToast />
      ) : startMenuWin ? (
        <StartMenuScreen />
      ) : dockFlyoutWin ? (
        <DockFlyoutScreen />
      ) : dockWin ? (
        <DockScreen />
      ) : (
        <App />
      )}
    </ErrorBoundary>
  </React.StrictMode>,
);
