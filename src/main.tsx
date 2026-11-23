import React from "react";
import ReactDOM from "react-dom/client";

import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { getCurrentWindow } from "@tauri-apps/api/window";

import App from "./App";
import { desktop } from "./api";
import { bindCaret } from "./lib/caret";
import "./styles.css";

const browserStudio = !desktop() && new URLSearchParams(window.location.search).get("studio") === "1";
if (!desktop() && !browserStudio) document.documentElement.classList.add("preview");
bindCaret();
if (browserStudio || (desktop() && getCurrentWindow().label === "studio")) document.documentElement.classList.add("studio");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
