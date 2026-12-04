import React from "react";
import ReactDOM from "react-dom/client";

import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { getCurrentWindow } from "@tauri-apps/api/window";

import App from "./App";
import { ErrorBoundary } from "./shell/error-boundary";
import { DockScreen } from "./features/taskbar/window";
import { desktop } from "./api";
import { CopyToast } from "./shared/copy-toast";
import { startBatterySampler } from "./lib/battery-forecast";
import { bindCaret } from "./lib/caret";
import { restoreThemeOnStartup } from "./lib/theme";
import "./styles.css";

restoreThemeOnStartup();

const params = new URLSearchParams(window.location.search);
const browserStudio = !desktop() && params.get("studio") === "1";
const browserClipboard = !desktop() && params.get("clipboard") === "1";
const browserAudio = !desktop() && params.get("audio") === "1";
const dockLabel = desktop() ? getCurrentWindow().label : "";
const dockWin =
  params.get("dock") === "1" || dockLabel === "dock" || dockLabel === "dock-tools";
if (!desktop() && !browserStudio && !browserClipboard && !browserAudio && !dockWin) {
  document.documentElement.classList.add("preview");
}
if (!desktop() && dockWin) document.documentElement.classList.add("dock-preview");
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
const copiedWin = desktop() && getCurrentWindow().label === "copied";
if (copiedWin) document.documentElement.classList.add("copied-win");
const sideSurface =
  document.documentElement.classList.contains("studio") ||
  document.documentElement.classList.contains("clipboard-win") ||
  document.documentElement.classList.contains("audio-win") ||
  document.documentElement.classList.contains("copied-win") ||
  document.documentElement.classList.contains("dock-win");
if (!sideSurface) startBatterySampler();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>{copiedWin ? <CopyToast /> : dockWin ? <DockScreen /> : <App />}</ErrorBoundary>
  </React.StrictMode>,
);
