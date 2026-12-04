import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { api, desktop } from "../../api";
import { DockBar } from "./bar";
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

  const prefsRef = useRef(prefs);
  const shownRef = useRef(shown);
  prefsRef.current = prefs;
  shownRef.current = shown;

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
    const tick = () => {
      void api.dockSnapshot().then((next) => {
        if (!stop) setSnap(next);
      }).catch(() => undefined);
    };
    tick();
    const snapId = window.setInterval(tick, 700);
    const prefsId = window.setInterval(pull, 150);
    return () => {
      stop = true;
      window.clearInterval(snapId);
      window.clearInterval(prefsId);
      void unlisten.then((drop) => drop());
    };
  }, []);

  const cover = snap.fullscreen && !prefs.overFullscreen;
  const visible = !shown && prefs.enabled && !cover;
  const placeSeq = useRef(0);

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

  useLayoutEffect(() => {
    const bar = barRef.current;
    if (!bar || !visible) return;
    const edge = prefs.appsEdge;
    const side = edgeIsSide(edge);
    bar.style.width = side ? `${prefs.height}px` : "max-content";
    bar.style.height = side ? "max-content" : "";
    bar.style.maxWidth = "none";
    bar.style.maxHeight = "none";
    const natural = side ? bar.scrollHeight : bar.scrollWidth;
    const thick = side ? Math.max(bar.offsetWidth, prefs.height) : Math.max(bar.offsetHeight, prefs.height);
    const seq = ++placeSeq.current;
    let cancel = false;
    void place(natural, thick, seq).then((capped) => {
      if (cancel || seq !== placeSeq.current || !barRef.current) return;
      if (capped > 0 && natural > capped + 1) {
        if (side) barRef.current.style.height = `${Math.round(capped)}px`;
        else barRef.current.style.width = `${Math.round(capped)}px`;
      }
    });
    return () => {
      cancel = true;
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
        interactive
        showHidden={hidden}
        onToggleHidden={() => setHidden((open) => !open)}
        onActivate={(hwnd, active) => {
          void api.dockActivate(hwnd, prefs.minimizeActive && active);
        }}
        onLaunch={(path) => {
          void api.dockLaunch(path);
        }}
        onClose={(hwnd) => {
          void api.dockClose(hwnd);
        }}
        onStart={() => {
          void api.dockStart();
        }}
        onSearch={() => {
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
