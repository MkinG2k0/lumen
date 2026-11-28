import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { LogicalPosition, LogicalSize } from "@tauri-apps/api/dpi";
import { cursorPosition, getCurrentWindow, monitorFromPoint, primaryMonitor } from "@tauri-apps/api/window";

import { api, desktop } from "../../api";
import { DockBar } from "./bar";
import { SAMPLE_DOCK, clampDock, defaultDock, type DockLive, type DockPrefs, type DockSnapshot } from "./model";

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
  const barRef = useRef<HTMLDivElement>(null);
  const [prefs, setPrefs] = useState<DockPrefs>(defaultDock);
  const [shown, setShown] = useState(true);
  const [snap, setSnap] = useState<DockSnapshot>(SAMPLE_DOCK);
  const [hidden, setHidden] = useState(false);

  useEffect(() => {
    let stop = false;
    void api.dockBoot().then((live) => {
      if (stop) return;
      applyLive(live, setPrefs, setShown);
    });
    const unlisten = listen<DockLive>("dock-prefs", (event) => {
      applyLive(event.payload, setPrefs, setShown);
    });
    const tick = () => {
      void api.dockSnapshot().then((next) => {
        if (!stop) setSnap(next);
      });
    };
    tick();
    const id = window.setInterval(tick, 700);
    return () => {
      stop = true;
      window.clearInterval(id);
      void unlisten.then((drop) => drop());
    };
  }, []);

  const cover = snap.fullscreen && !prefs.overFullscreen;
  const visible = !shown && prefs.enabled && !cover;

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
    prefs.label,
    prefs.labelLen,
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
    snap.apps.map((app) => `${app.hwnd}:${app.active ? 1 : 0}:${app.title}`).join("|"),
    snap.tray.map((icon) => `${icon.id}:${icon.hidden ? 1 : 0}`).join("|"),
  ].join("~");

  useLayoutEffect(() => {
    const bar = barRef.current;
    if (!bar || !visible) return;
    bar.style.width = "max-content";
    const natural = bar.scrollWidth;
    const height = bar.offsetHeight;
    let cancel = false;
    void place(natural, height, prefs).then((capped) => {
      if (cancel || !barRef.current) return;
      if (capped) barRef.current.style.width = `${capped}px`;
    });
    return () => {
      cancel = true;
    };
  }, [shape, visible, prefs]);

  return (
    <div className="dock-host" style={{ opacity: visible ? 1 : 0 }}>
      <DockBar
        barRef={barRef}
        prefs={prefs}
        snapshot={snap}
        interactive
        showHidden={hidden}
        onToggleHidden={() => setHidden((open) => !open)}
        onActivate={(hwnd, active) => {
          void api.dockActivate(hwnd, prefs.minimizeActive && active);
        }}
        onClose={(hwnd) => {
          void api.dockClose(hwnd);
        }}
        onStart={() => {
          void api.dockStart();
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

async function place(natural: number, height: number, prefs: DockPrefs) {
  const cursor = prefs.monitor === "cursor" ? await cursorPosition().catch(() => null) : null;
  const monitor = cursor
    ? await monitorFromPoint(cursor.x, cursor.y).catch(() => null)
    : await primaryMonitor();
  const mon = monitor ?? (await primaryMonitor());
  if (!mon) return 0;
  const scale = mon.scaleFactor || 1;
  const width = mon.size.width / scale;
  const screenHeight = mon.size.height / scale;
  const left = mon.position.x / scale;
  const top = mon.position.y / scale;
  const cap = Math.max(280, width - 16);
  const barWidth = Math.min(natural, cap);
  const x = left + (width - barWidth) / 2;
  const y = top + screenHeight - height - prefs.margin;
  const win = getCurrentWindow();
  await win.setAlwaysOnTop(true);
  await win.setSize(new LogicalSize(Math.ceil(barWidth), Math.ceil(height)));
  await win.setPosition(new LogicalPosition(Math.round(x), Math.round(y)));
  return natural > cap ? barWidth : 0;
}
