import { Suspense, useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { Outlet, useLocation, useNavigate } from "react-router";

import { useMainState } from "@entities/app";
import { modeAllowed } from "@entities/feature";
import { BoardStream } from "@features/panel";
import { FeatureSettingsHost } from "@pages/settings";
import { api, desktop } from "@shared/api";
import { devLog } from "@shared/lib/dev-log";
import { isString } from "@shared/lib/guards";
import { isMode } from "@shared/model/types";
import { Shell } from "./frame";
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
      navHidden={state.navHidden}
      updateAvailable={state.updater.phase === "available"}
    >
      <Suspense fallback={<div className="p-4 text-[12px] text-faint">Загрузка…</div>}>
        <Outlet />
      </Suspense>
      {desktop() && state.features.panel ? <BoardStream /> : null}
      {state.featureSettings ? (
        <FeatureSettingsHost
          featureId={state.featureSettings}
          onClose={() => state.setFeatureSettings(null)}
        />
      ) : null}
    </Shell>
  );
}
