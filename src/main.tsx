import React from "react";
import ReactDOM from "react-dom/client";

import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { getCurrentWindow } from "@tauri-apps/api/window";

import App from "./App";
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
if (!desktop() && !browserStudio && !browserClipboard) document.documentElement.classList.add("preview");
bindCaret();
if (browserStudio || (desktop() && getCurrentWindow().label === "studio")) {
  document.documentElement.classList.add("studio");
}
if (browserClipboard || (desktop() && getCurrentWindow().label === "clipboard")) {
  document.documentElement.classList.add("clipboard-win");
}
const copiedWin = desktop() && getCurrentWindow().label === "copied";
if (copiedWin) document.documentElement.classList.add("copied-win");
const sideSurface =
  document.documentElement.classList.contains("studio") ||
  document.documentElement.classList.contains("clipboard-win") ||
  document.documentElement.classList.contains("copied-win");
if (!sideSurface) startBatterySampler();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{copiedWin ? <CopyToast /> : <App />}</React.StrictMode>,
);
