import { type CSSProperties, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import {
  clampDock,
  defaultDock,
  dockPrefsKey,
  SAMPLE_DOCK,
  StandaloneBlockView,
  clampShellLayout,
  computeStartMenuBoundingBox,
  resolveShellLayout,
  standaloneBlocksFor,
} from "@features/taskbar";
import { api, desktop } from "@shared/api";
import type {
  DockLive,
  DockPrefs,
  ShellLayout,
  StartMenuCatalogSnapshot,
  StartMenuEvent,
  StartMenuPin,
  StartMenuPrefs,
  StartMenuRecent,
} from "@shared/model/types";
import { clampStartMenu, defaultStartMenu, startMenuPrefsKey } from "./model";
import { StartMenuMediaSidebar } from "./media-sidebar";
import { StartMenuPhoneSidebar } from "./phone-sidebar";
import { markPhoneMediaDirty, refreshPhoneSidebarCache } from "./phone-sidebar-cache";
import { mockCatalogSnapshot } from "./pins";
import { StartMenuCard } from "./start-menu-card";
import "./start-menu.css";

export function StartMenuScreen() {
  const live = desktop();
  const [prefs, setPrefs] = useState<StartMenuPrefs>(defaultStartMenu);
  const [dockPrefs, setDockPrefs] = useState<DockPrefs>(defaultDock);
  const [shellLayout, setShellLayout] = useState<ShellLayout | null>(null);
  const [userName, setUserName] = useState(() => (live ? "" : "Камал Муталимов"));
  const [userAvatar, setUserAvatar] = useState("");
  const [userAvatarColor, setUserAvatarColor] = useState("#0078D4");
  const [catalog, setCatalog] = useState<StartMenuCatalogSnapshot | null>(() =>
    live ? null : mockCatalogSnapshot(),
  );
  const [open, setOpen] = useState(!live);
  const [phoneEnabled, setPhoneEnabled] = useState(() => !live);
  const [mediaEnabled, setMediaEnabled] = useState(() => !live);
  const [closing, setClosing] = useState(false);
  const [closeMs, setCloseMs] = useState(140);
  const [animSeq, setAnimSeq] = useState(0);
  const [focusSearchNonce, setFocusSearchNonce] = useState(0);

  const openRef = useRef(open);
  openRef.current = open;
  const prefsRef = useRef(prefs);
  prefsRef.current = prefs;
  const dockRef = useRef(dockPrefs);
  dockRef.current = dockPrefs;
  const catalogRef = useRef(catalog);
  catalogRef.current = catalog;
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

    const pullCatalog = (refresh = false) => {
      void api
        .startMenuCatalog(refresh)
        .then((snap) => {
          if (stop) return;
          setCatalog(snap);
          if (snap.userName) setUserName(snap.userName);
          setUserAvatar(snap.userAvatar ?? "");
          if (snap.userAvatarColor) setUserAvatarColor(snap.userAvatarColor);
        })
        .catch(() => undefined);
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
          if (boot.shellLayout !== undefined) {
            setShellLayout(boot.shellLayout ?? null);
          }
          if (boot.userName) setUserName(boot.userName);
          setUserAvatar(boot.userAvatar ?? "");
          if (boot.userAvatarColor) setUserAvatarColor(boot.userAvatarColor);
          if (typeof boot.phoneEnabled === "boolean") {
            setPhoneEnabled(boot.phoneEnabled);
          }
          if (typeof boot.mediaEnabled === "boolean") {
            setMediaEnabled(boot.mediaEnabled);
          }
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
    pullCatalog(false);

    const subPrefs = listen<StartMenuPrefs>("start-menu-prefs", (event) => {
      if (!stop) setPrefs(clampStartMenu(event.payload));
    });
    const subDock = listen<DockLive>("dock-prefs", (event) => {
      if (!stop && event.payload?.dock) setDockPrefs(clampDock(event.payload.dock));
      if (!stop && event.payload?.shellLayout !== undefined) {
        setShellLayout(event.payload.shellLayout ?? null);
      }
    });
    const subLayout = listen<ShellLayout | null>("shell-layout", (event) => {
      if (!stop) setShellLayout(event.payload ?? null);
    });
    const subCatalog = listen<StartMenuCatalogSnapshot>("start-menu-catalog", (event) => {
      if (stop || !event.payload) return;
      setCatalog(event.payload);
      if (event.payload.userName) setUserName(event.payload.userName);
      setUserAvatar(event.payload.userAvatar ?? "");
      if (event.payload.userAvatarColor) setUserAvatarColor(event.payload.userAvatarColor);
    });
    const subPins = listen<StartMenuPin[]>("start-menu-pins", (event) => {
      if (stop || !Array.isArray(event.payload)) return;
      setCatalog((cur) => (cur ? { ...cur, pins: event.payload } : cur));
    });
    const subRecent = listen<StartMenuRecent[]>("start-menu-recent", (event) => {
      if (stop || !Array.isArray(event.payload)) return;
      setCatalog((cur) => (cur ? { ...cur, recent: event.payload } : cur));
    });
    const subOpen = listen<StartMenuEvent>("start-menu-open", (event) => {
      if (stop) return;
      latestSeqRef.current = Math.max(latestSeqRef.current, event.payload.seq);
      if (event.payload.open) {
        const wasOpen = openRef.current && !closing;
        clearCloseTimer();
        setClosing(false);
        if (!wasOpen) {
          setAnimSeq(event.payload.seq);
        }
        if (event.payload.focusSearch) {
          setFocusSearchNonce((n) => n + 1);
        }
        openRef.current = true;
        setOpen(true);
        pullBoot(false);
        if (!catalogRef.current?.loaded) {
          pullCatalog(false);
        }
      } else if (openRef.current) {
        clearCloseTimer();
        const duration = Math.max(0, Math.round(event.payload.closeMs ?? 140));
        setCloseMs(duration);
        setClosing(true);
        closeTimerRef.current = window.setTimeout(() => {
          closeTimerRef.current = null;
          if (!stop) {
            setClosing(false);
            openRef.current = false;
            setOpen(false);
          }
        }, duration + 10);
      }
    });

    return () => {
      stop = true;
      clearCloseTimer();
      void subPrefs.then((drop) => drop());
      void subDock.then((drop) => drop());
      void subLayout.then((drop) => drop());
      void subCatalog.then((drop) => drop());
      void subPins.then((drop) => drop());
      void subRecent.then((drop) => drop());
      void subOpen.then((drop) => drop());
    };
  }, [live]);

  const showPhone = Boolean(prefs.showPhone && phoneEnabled);
  const showMedia = Boolean(prefs.showMedia && mediaEnabled);

  useEffect(() => {
    if (!live || !showPhone) return;
    let stop = false;
    void refreshPhoneSidebarCache();
    const subMedia = listen("phone:media-changed", () => {
      if (stop) return;
      markPhoneMediaDirty();
      void refreshPhoneSidebarCache({ forceMedia: true });
    });
    return () => {
      stop = true;
      void subMedia.then((drop) => drop());
    };
  }, [live, showPhone]);

  if (!open) return null;

  const closeMenu = () => {
    if (live) void api.startMenuClose();
  };

  const startCardNode = (
    <StartMenuCard
      prefs={prefs}
      dockPrefs={dockPrefs}
      catalog={catalog}
      userName={userName}
      userAvatar={userAvatar}
      userAvatarColor={userAvatarColor}
      interactive
      focusSearchNonce={focusSearchNonce}
      onClose={closeMenu}
      onLaunch={(id, asAdmin) => api.startMenuLaunch(id, asAdmin)}
      onOpenLocation={(id) => api.startMenuOpenLocation(id)}
      onQuickAction={(action) => api.startMenuQuickAction(action)}
      onChangePins={async (nextPins) => {
        setCatalog((cur) => (cur ? { ...cur, pins: nextPins } : cur));
        if (!live) return nextPins;
        const saved = await api.startMenuSetPins(nextPins);
        setCatalog((cur) => (cur ? { ...cur, pins: saved } : cur));
        return saved;
      }}
      onChangeAllView={(allView) => {
        const next = clampStartMenu({ ...prefsRef.current, allView });
        setPrefs(next);
        if (live) void api.setStartMenu(next);
      }}
      onChangeIconSize={(iconSize) => {
        const next = clampStartMenu({ ...prefsRef.current, iconSize });
        setPrefs(next);
        if (live) void api.setStartMenu(next);
      }}
    />
  );

  if (shellLayout) {
    const clamped = clampShellLayout(shellLayout, dockPrefs, prefs);
    const smBlocks = standaloneBlocksFor(clamped, "start-menu").filter((b) => {
      if (b.kind === "phone" && !phoneEnabled) return false;
      if (b.kind === "media" && !mediaEnabled) return false;
      return true;
    });
    const screenW = window.screen?.width || 1920;
    const screenH = window.screen?.height || 1080;
    const rects = resolveShellLayout({
      screenW,
      screenH,
      dock: dockPrefs,
      startMenu: prefs,
      layout: clamped,
    });
    const smRect = rects["start-menu"];
    const modRects = smBlocks
      .map((b) => rects[b.id])
      .filter((r): r is NonNullable<typeof r> => Boolean(r));
    const bbox = computeStartMenuBoundingBox(smRect, modRects, 16);

    return (
      <div className="sm-stage" data-edge={dockPrefs.appsEdge} style={{ padding: 0 }}>
        <div
          key={animSeq}
          className={`sm-anim${closing ? " is-closing" : ""}`}
          style={
            {
              "--sm-close-ms": `${closeMs}ms`,
              position: "relative",
              width: `${bbox.w}px`,
              height: `${bbox.h}px`,
            } as CSSProperties
          }
        >
          <div
            style={{
              position: "absolute",
              left: `${smRect.x - bbox.x}px`,
              top: `${smRect.y - bbox.y}px`,
              width: `${smRect.w}px`,
              height: `${smRect.h}px`,
            }}
          >
            {startCardNode}
          </div>
          {smBlocks.map((block) => {
            const r = rects[block.id];
            if (!r) return null;
            return (
              <div
                key={block.id}
                style={{
                  position: "absolute",
                  left: `${r.x - bbox.x}px`,
                  top: `${r.y - bbox.y}px`,
                  width: `${r.w}px`,
                  height: `${r.h}px`,
                }}
              >
                <StandaloneBlockView
                  block={block}
                  dockPrefs={dockPrefs}
                  startMenuPrefs={prefs}
                  snapshot={SAMPLE_DOCK}
                  interactive
                  open={open && !closing}
                  width={r.w}
                  height={r.h}
                />
              </div>
            );
          })}
        </div>
      </div>
    );
  }

  return (
    <div className="sm-stage" data-edge={dockPrefs.appsEdge}>
      <div
        key={animSeq}
        className={`sm-anim${closing ? " is-closing" : ""}`}
        style={{ "--sm-close-ms": `${closeMs}ms` } as CSSProperties}
      >
        <div className="sm-pair">
          {showMedia ? (
            <StartMenuMediaSidebar
              prefs={prefs}
              dockPrefs={dockPrefs}
              open={open && !closing}
            />
          ) : null}
          {startCardNode}
          {showPhone ? (
            <StartMenuPhoneSidebar
              prefs={prefs}
              dockPrefs={dockPrefs}
              open={open && !closing}
              onCloseMenu={closeMenu}
            />
          ) : null}
        </div>
      </div>
    </div>
  );
}
