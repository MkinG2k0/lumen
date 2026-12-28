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
const DockEditorScreen = lazy(() =>
  import("@features/taskbar/editor/editor-window").then((m) => ({ default: m.DockEditorScreen })),
);
const BrowserToastHost = lazy(() =>
  import("@shared/notifications/browser-toast-host").then((m) => ({ default: m.BrowserToastHost })),
);

restoreThemeOnStartup();

const params = new URLSearchParams(window.location.search);
const browserStudio = !desktop() && params.get("studio") === "1";
const dockLabel = desktop() ? getCurrentWindow().label : "";
const dockEditorWin = params.get("dock-editor") === "1" || dockLabel === "dock-editor";
if (!desktop() && !browserStudio && !dockEditorWin) {
  document.documentElement.classList.add("preview");
}
bindCaret();
if (browserStudio || (desktop() && getCurrentWindow().label === "studio")) {
  document.documentElement.classList.add("studio");
}
if (dockEditorWin) document.documentElement.classList.add("hud-win");
const sideSurface =
  document.documentElement.classList.contains("studio") ||
  document.documentElement.classList.contains("hud-win");
if (!sideSurface) {
  void import("@shared/lib/battery-forecast").then((m) => m.startBatterySampler());
  void import("@shared/lib/ups-history").then((m) => m.startUpsSampler());
}
if (!dockEditorWin) {
  subscribeThemeSync();
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <Suspense fallback={null}>
        {dockEditorWin ? (
          <DockEditorScreen />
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
