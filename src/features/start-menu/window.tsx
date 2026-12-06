import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { clampDock, defaultDock, dockPrefsKey } from "@features/taskbar";
import { api, desktop } from "@shared/api";
import type { DockLive, DockPrefs, StartMenuEvent, StartMenuPrefs } from "@shared/model/types";
import { clampStartMenu, defaultStartMenu, startMenuPrefsKey } from "./model";
import { StartMenuCard } from "./start-menu-card";

export function StartMenuScreen() {
  const live = desktop();
  const [prefs, setPrefs] = useState<StartMenuPrefs>(defaultStartMenu);
  const [dockPrefs, setDockPrefs] = useState<DockPrefs>(defaultDock);
  const [userName, setUserName] = useState("Камал Муталимов");
  const [open, setOpen] = useState(!live);
  const [closing, setClosing] = useState(false);
  const [seq, setSeq] = useState(0);

  const openRef = useRef(open);
  openRef.current = open;
  const prefsRef = useRef(prefs);
  prefsRef.current = prefs;
  const dockRef = useRef(dockPrefs);
  dockRef.current = dockPrefs;
  const latestSeqRef = useRef(0);
  const closeTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (!live) return;
    let stop = false;

    const clearCloseTimer = () => {
      if (closeTimerRef.current !== null) {
        window.clearTimeout(closeTimerRef.current);
        closeTimerRef.current = null;
      }
    };

    const pullBoot = (applyOpen: boolean) => {
      void api
        .startMenuBoot()
        .then((boot) => {
          if (stop) return;
          const nextSm = clampStartMenu(boot.startMenu);
          if (startMenuPrefsKey(nextSm) !== startMenuPrefsKey(prefsRef.current)) {
            setPrefs(nextSm);
          }
          const nextDock = clampDock(boot.dock);
          if (dockPrefsKey(nextDock) !== dockPrefsKey(dockRef.current)) {
            setDockPrefs(nextDock);
          }
          if (boot.userName) setUserName(boot.userName);
          if (applyOpen && latestSeqRef.current === 0 && boot.open) {
            clearCloseTimer();
            setClosing(false);
            openRef.current = true;
            setOpen(true);
          }
        })
        .catch(() => undefined);
    };

    pullBoot(true);

    const subPrefs = listen<StartMenuPrefs>("start-menu-prefs", (event) => {
      if (!stop) setPrefs(clampStartMenu(event.payload));
    });
    const subDock = listen<DockLive>("dock-prefs", (event) => {
      if (!stop && event.payload?.dock) setDockPrefs(clampDock(event.payload.dock));
    });
    const subOpen = listen<StartMenuEvent>("start-menu-open", (event) => {
      if (stop) return;
      latestSeqRef.current = Math.max(latestSeqRef.current, event.payload.seq);
      if (event.payload.open) {
        clearCloseTimer();
        setClosing(false);
        setSeq(event.payload.seq);
        openRef.current = true;
        setOpen(true);
        pullBoot(false);
      } else if (openRef.current) {
        clearCloseTimer();
        setClosing(true);
        closeTimerRef.current = window.setTimeout(() => {
          closeTimerRef.current = null;
          if (!stop) {
            setClosing(false);
            openRef.current = false;
            setOpen(false);
          }
        }, 150);
      }
    });

    return () => {
      stop = true;
      clearCloseTimer();
      void subPrefs.then((drop) => drop());
      void subDock.then((drop) => drop());
      void subOpen.then((drop) => drop());
    };
  }, [live]);

  if (!open) return null;

  return (
    <div className="sm-stage" data-edge={dockPrefs.appsEdge}>
      <div key={seq} className={`sm-anim${closing ? " is-closing" : ""}`}>
        <StartMenuCard
          prefs={prefs}
          dockPrefs={dockPrefs}
          userName={userName}
          interactive
          onClose={() => {
            if (live) void api.startMenuClose();
          }}
        />
      </div>
    </div>
  );
}
