import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { api, desktop } from "@shared/api";
import type { DockApp, DockFlyoutEvent, DockFlyoutKind, UpsStatus } from "@shared/model/types";
import { DockBar } from "./bar";
import { CALENDAR_FLYOUT_DEFAULT_HEIGHT, CALENDAR_FLYOUT_WIDTH } from "./flyout/calendar-flyout";
import { LANG_FLYOUT_WIDTH, langFlyoutHeight } from "./flyout/lang-flyout";
import { QUICK_FLYOUT_DEFAULT_HEIGHT, QUICK_FLYOUT_WIDTH } from "./flyout/quick-flyout";
import { trayFlyoutSize } from "./flyout/tray-flyout";
import { UPS_FLYOUT_HEIGHT, UPS_FLYOUT_WIDTH } from "./flyout/ups-flyout";
import { SAMPLE_DOCK, clampDock, defaultDock, dockPrefsKey, edgeIsSide, type DockLive, type DockPrefs, type DockSnapshot } from "./model";

export function DockScreen() {
  if (!desktop()) {
    return (
      <div className="dock-stage">
        <DockBar prefs={defaultDock()} snapshot={SAMPLE_DOCK} interactive={false} showHidden={false} />
      </div>
    );
  }
  return <LiveDock />;
}

function LiveDock() {
  const role = getCurrentWindow().label === "dock-tools" ? "tools" : "apps";
  const barRef = useRef<HTMLDivElement>(null);
  const [prefs, setPrefs] = useState<DockPrefs>(defaultDock);
  const [shown, setShown] = useState(true);
  const [snap, setSnap] = useState<DockSnapshot>(SAMPLE_DOCK);
  const [hidden, setHidden] = useState(false);
  const [activeFlyout, setActiveFlyout] = useState<DockFlyoutKind | null>(null);
  const [ups, setUps] = useState<UpsStatus | null>(null);

  const prefsRef = useRef(prefs);
  const shownRef = useRef(shown);
  prefsRef.current = prefs;
  shownRef.current = shown;

  useEffect(() => {
    if (role !== "tools") return;
    let stop = false;
    let timer = 0;
    const delay = { ms: 5000 };
    const pull = () => {
      void api
        .upsStatus()
        .then((next) => {
          if (!stop) setUps(next);
        })
        .catch(() => {
          if (!stop) setUps(null);
        })
        .finally(() => {
          if (!stop) timer = window.setTimeout(pull, delay.ms);
        });
    };
    void api.windowPrefs().then((prefs) => {
      const ms = prefs.ups?.pollMs;
      if (!stop && typeof ms === "number" && ms >= 1000) delay.ms = ms;
    }).catch(() => undefined);
    const unlisten = listen<number>("ups-link", (event) => {
      if (typeof event.payload === "number" && event.payload >= 1000) delay.ms = event.payload;
    });
    pull();
    return () => {
      stop = true;
      window.clearTimeout(timer);
      void unlisten.then((stopListen) => stopListen());
    };
  }, [role]);

  useEffect(() => {
    let stop = false;
    const pull = () => {
      void api.dockBoot().then((live) => {
        if (stop) return;
        const next = clampDock(live.dock);
        if (dockPrefsKey(next) !== dockPrefsKey(prefsRef.current) || live.taskbarShown !== shownRef.current) {
          applyLive(live, setPrefs, setShown);
        }
      }).catch(() => undefined);
    };
    pull();
    const unlisten = listen<DockLive>("dock-prefs", (event) => {
      if (!stop) applyLive(event.payload, setPrefs, setShown);
    });
    const unlistenFlyout = listen<DockFlyoutEvent>("dock-flyout", (event) => {
      if (!stop) setActiveFlyout(event.payload.kind);
    });
    let snapBusy = false;
    const tick = () => {
      if (snapBusy) return;
      snapBusy = true;
      void api
        .dockSnapshot()
        .then((next) => {
          if (!stop) setSnap(next);
        })
        .catch(() => undefined)
        .finally(() => {
          snapBusy = false;
        });
    };
    tick();
    const snapId = window.setInterval(tick, 700);
    const prefsId = window.setInterval(pull, 5000);
    return () => {
      stop = true;
      window.clearInterval(snapId);
      window.clearInterval(prefsId);
      void unlisten.then((drop) => drop());
      void unlistenFlyout.then((drop) => drop());
    };
  }, []);

  const cover = snap.fullscreen && !prefs.overFullscreen;
  const visible = !shown && prefs.enabled && !cover;
  const placeSeq = useRef(0);
  const hoverOpenTimer = useRef<number | null>(null);
  const hoverOffTimer = useRef<number | null>(null);
  const previewActiveRef = useRef(false);

  const clearHoverTimers = () => {
    if (hoverOpenTimer.current !== null) {
      window.clearTimeout(hoverOpenTimer.current);
      hoverOpenTimer.current = null;
    }
    if (hoverOffTimer.current !== null) {
      window.clearTimeout(hoverOffTimer.current);
      hoverOffTimer.current = null;
    }
  };

  const dismissPreviewNow = () => {
    clearHoverTimers();
    previewActiveRef.current = false;
    void api.dockPreviewHide(0);
  };

  useEffect(() => clearHoverTimers, []);

  useEffect(() => {
    if (!visible || !prefs.preview) {
      dismissPreviewNow();
    }
  }, [visible, prefs.preview]);

  useEffect(() => {
    const win = getCurrentWindow();
    void win.setIgnoreCursorEvents(!visible);
  }, [visible]);

  const shape = [
    prefs.height,
    prefs.icon,
    prefs.radius,
    prefs.margin,
    prefs.gap,
    prefs.start,
    prefs.search,
    prefs.appsEdge,
    prefs.toolsPlace,
    prefs.date,
    prefs.seconds,
    prefs.hour24,
    prefs.lang,
    prefs.network,
    prefs.volume,
    prefs.tray,
    prefs.trayHidden,
    prefs.monitor,
    hidden,
    snap.lang,
    snap.apps.map((app) => app.hwnd).join("|"),
    snap.tray.map((icon) => `${icon.id}:${icon.hidden ? 1 : 0}`).join("|"),
  ].join("~");

  const lastSizeRef = useRef<{ natural: number; thick: number } | null>(null);

  useLayoutEffect(() => {
    const bar = barRef.current;
    if (!bar || !visible) return;
    const edge = prefs.appsEdge;
    const side = edgeIsSide(edge);
    let cancel = false;

    const measureAndPlace = (force: boolean) => {
      const el = barRef.current;
      if (!el || cancel) return;
      const prevW = el.style.width;
      const prevH = el.style.height;
      el.style.width = side ? `${prefs.height}px` : "max-content";
      el.style.height = side ? "max-content" : "";
      el.style.maxWidth = "none";
      el.style.maxHeight = "none";
      const rect = el.getBoundingClientRect();
      const natural =
        Math.ceil(Math.max(side ? el.scrollHeight : el.scrollWidth, side ? rect.height : rect.width)) +
        2;
      const thick = Math.ceil(
        Math.max(side ? el.offsetWidth : el.offsetHeight, prefs.height),
      );
      if (
        !force &&
        lastSizeRef.current &&
        lastSizeRef.current.natural === natural &&
        lastSizeRef.current.thick === thick
      ) {
        el.style.width = prevW;
        el.style.height = prevH;
        return;
      }
      lastSizeRef.current = { natural, thick };
      const seq = ++placeSeq.current;
      void place(natural, thick, seq).then((capped) => {
        if (cancel || seq !== placeSeq.current || !barRef.current) return;
        if (capped > 0 && natural > capped + 1) {
          if (side) barRef.current.style.height = `${Math.round(capped)}px`;
          else barRef.current.style.width = `${Math.round(capped)}px`;
        }
      });
    };

    measureAndPlace(true);

    const observer =
      typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(() => measureAndPlace(false))
        : null;
    observer?.observe(bar);

    return () => {
      cancel = true;
      observer?.disconnect();
    };
  }, [shape, visible, prefs, role]);

  return (
    <div className="dock-host" style={{ opacity: visible ? 1 : 0 }}>
      <DockBar
        barRef={barRef}
        prefs={prefs}
        snapshot={snap}
        role={role}
        side={edgeIsSide(prefs.appsEdge)}
        activeFlyout={activeFlyout}
        interactive
        showHidden={hidden}
        onToggleHidden={() => setHidden((open) => !open)}
        onOpenTray={() => {
          const hiddenCount = snap.tray.filter((icon) => icon.hidden).length;
          const count = hiddenCount > 0 ? hiddenCount : snap.tray.length;
          const { width, height } = trayFlyoutSize(count);
          void api.dockFlyoutToggle("tray", width, height, "left");
        }}
        onOpenLang={() => {
          void api.dockFlyoutToggle("lang", LANG_FLYOUT_WIDTH, langFlyoutHeight(2), "center");
        }}
        onOpenQuick={() => {
          void api.dockFlyoutToggle(
            "quick",
            QUICK_FLYOUT_WIDTH,
            QUICK_FLYOUT_DEFAULT_HEIGHT,
            "right",
          );
        }}
        onOpenCalendar={() => {
          void api.dockFlyoutToggle(
            "calendar",
            CALENDAR_FLYOUT_WIDTH,
            CALENDAR_FLYOUT_DEFAULT_HEIGHT,
            "right",
          );
        }}
        ups={role === "tools" ? ups : null}
        onOpenUps={() => {
          void api.dockFlyoutToggle("ups", UPS_FLYOUT_WIDTH, UPS_FLYOUT_HEIGHT, "right");
        }}
        onTrayContext={(id) => {
          void api.dockTrayAction(id, "right");
        }}
        onActivate={(hwnd, active) => {
          dismissPreviewNow();
          void api.dockActivate(hwnd, prefs.minimizeActive && active);
        }}
        onLaunch={(path) => {
          dismissPreviewNow();
          void api.dockLaunch(path);
        }}
        onClose={(hwnd) => {
          dismissPreviewNow();
          void api.dockClose(hwnd);
        }}
        onAppHover={(app: DockApp, anchorX: number, anchorY: number) => {
          if (!prefs.preview || !visible) return;
          clearHoverTimers();
          if (previewActiveRef.current) {
            void api.dockPreviewShow(app.hwnd, app.title, anchorX, anchorY);
          } else {
            hoverOpenTimer.current = window.setTimeout(() => {
              hoverOpenTimer.current = null;
              previewActiveRef.current = true;
              void api.dockPreviewShow(app.hwnd, app.title, anchorX, anchorY);
            }, 220);
          }
        }}
        onAppLeave={() => {
          if (hoverOpenTimer.current !== null) {
            window.clearTimeout(hoverOpenTimer.current);
            hoverOpenTimer.current = null;
          }
          if (previewActiveRef.current) {
            void api.dockPreviewHide(220);
            hoverOffTimer.current = window.setTimeout(() => {
              hoverOffTimer.current = null;
              previewActiveRef.current = false;
            }, 240);
          }
        }}
        onStart={() => {
          dismissPreviewNow();
          void api.dockStart();
        }}
        onSearch={() => {
          dismissPreviewNow();
          void api.dockSearch();
        }}
        onTray={(id) => {
          void api.dockTrayClick(id);
        }}
      />
    </div>
  );
}

function applyLive(
  live: DockLive,
  setPrefs: (prefs: DockPrefs) => void,
  setShown: (shown: boolean) => void,
) {
  setShown(live.taskbarShown);
  setPrefs(clampDock(live.dock));
}

async function place(natural: number, height: number, seq: number) {
  if (natural < 8 || height < 8) return 0;
  return api.dockPlace(natural, height, seq);
}
