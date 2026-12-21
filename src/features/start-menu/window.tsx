import { type CSSProperties, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import {
  appendDockLoadHistory,
  clampDock,
  defaultDock,
  dockPrefsKey,
  EMPTY_DOCK_LOAD_HISTORY,
  extractDockLoadSummary,
  SAMPLE_DOCK,
  StandaloneBlockView,
  clampShellLayout,
  computeStartMenuBoundingBox,
  resolveShellLayout,
  standaloneBlocksFor,
  type DockLoadHistory,
  type DockLoadMetric,
} from "@features/taskbar";
import { api, desktop } from "@shared/api";
import type {
  DockLive,
  DockPrefs,
  DockSnapshot,
  HwMonSnapshot,
  PrayerStatus,
  ShellLayout,
  StartMenuCatalogSnapshot,
  StartMenuEvent,
  StartMenuPin,
  StartMenuPrefs,
  StartMenuRecent,
  UpsStatus,
  WeatherStatus,
} from "@shared/model/types";
import { clampStartMenu, defaultStartMenu, startMenuPrefsKey } from "./model";
import { StartMenuCalendarSidebar } from "./calendar-sidebar";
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
  const [sensorsEnabled, setSensorsEnabled] = useState(() => !live);
  const [prayerEnabled, setPrayerEnabled] = useState(() => !live);
  const [weatherEnabled, setWeatherEnabled] = useState(() => !live);
  const [upsEnabled, setUpsEnabled] = useState(() => !live);
  const [loadState, setLoadState] = useState<{
    metrics: DockLoadMetric[];
    history: DockLoadHistory;
  }>({ metrics: [], history: EMPTY_DOCK_LOAD_HISTORY });
  const [ups, setUps] = useState<UpsStatus | null>(null);
  const [prayer, setPrayer] = useState<PrayerStatus | null>(null);
  const [weather, setWeather] = useState<WeatherStatus | null>(null);
  const [dockSnap, setDockSnap] = useState<DockSnapshot>(SAMPLE_DOCK);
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
  const lastHwmonTickRef = useRef(0);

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
          if (typeof boot.sensorsEnabled === "boolean") {
            setSensorsEnabled(boot.sensorsEnabled);
          }
          if (typeof boot.prayerEnabled === "boolean") {
            setPrayerEnabled(boot.prayerEnabled);
          }
          if (typeof boot.weatherEnabled === "boolean") {
            setWeatherEnabled(boot.weatherEnabled);
          }
          if (typeof boot.upsEnabled === "boolean") {
            setUpsEnabled(boot.upsEnabled);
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
      if (stop || !event.payload) return;
      if (event.payload.dock) setDockPrefs(clampDock(event.payload.dock));
      if (event.payload.shellLayout !== undefined) {
        setShellLayout(event.payload.shellLayout ?? null);
      }
      if (typeof event.payload.phoneEnabled === "boolean") {
        setPhoneEnabled(event.payload.phoneEnabled);
      }
      if (typeof event.payload.mediaEnabled === "boolean") {
        setMediaEnabled(event.payload.mediaEnabled);
      }
      if (typeof event.payload.sensorsEnabled === "boolean") {
        setSensorsEnabled(event.payload.sensorsEnabled);
      }
      if (typeof event.payload.prayerEnabled === "boolean") {
        setPrayerEnabled(event.payload.prayerEnabled);
      }
      if (typeof event.payload.weatherEnabled === "boolean") {
        setWeatherEnabled(event.payload.weatherEnabled);
      }
      if (typeof event.payload.upsEnabled === "boolean") {
        setUpsEnabled(event.payload.upsEnabled);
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

  const clampedLayout = shellLayout ? clampShellLayout(shellLayout, dockPrefs, prefs) : null;
  const smBlocks = clampedLayout
    ? standaloneBlocksFor(clampedLayout, "start-menu").filter((b) => {
        if (b.kind === "phone" && !phoneEnabled) return false;
        if (b.kind === "media" && !mediaEnabled) return false;
        if (b.kind === "sensors" && !sensorsEnabled) return false;
        if (b.kind === "prayer" && !prayerEnabled) return false;
        if (b.kind === "weather" && !weatherEnabled) return false;
        if (b.kind === "ups" && !upsEnabled) return false;
        return true;
      })
    : [];

  const hasSensors = smBlocks.some((b) => b.kind === "sensors");
  const hasUps = smBlocks.some((b) => b.kind === "ups");
  const hasPrayer = smBlocks.some((b) => b.kind === "prayer");
  const hasWeather = smBlocks.some((b) => b.kind === "weather");
  const hasSnapBlock = smBlocks.some(
    (b) => b.kind === "tray" || b.kind === "lang" || b.kind === "mic" || b.kind === "quick",
  );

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

  useEffect(() => {
    if (!live || !hasSensors) return;
    let stop = false;
    const ingest = (hw: HwMonSnapshot) => {
      lastHwmonTickRef.current = Date.now();
      const metrics = extractDockLoadSummary(hw);
      setLoadState((prev) => ({
        metrics,
        history: appendDockLoadHistory(prev.history, metrics),
      }));
    };
    const pull = () => {
      void api
        .hwmonSnapshot()
        .then((hw) => {
          if (!stop) ingest(hw);
        })
        .catch(() => undefined);
    };
    pull();
    const sub = listen<HwMonSnapshot>("hwmon-tick", (event) => {
      if (!stop && event.payload) ingest(event.payload);
    });
    const fallbackId = window.setInterval(() => {
      if (!stop && openRef.current && Date.now() - lastHwmonTickRef.current > 1800) {
        pull();
      }
    }, 1500);
    return () => {
      stop = true;
      window.clearInterval(fallbackId);
      void sub.then((drop) => drop());
    };
  }, [live, hasSensors]);

  useEffect(() => {
    if (!live || !hasSensors || !open) return;
    if (Date.now() - lastHwmonTickRef.current <= 1500) return;
    let stop = false;
    void api
      .hwmonSnapshot()
      .then((hw) => {
        if (stop) return;
        lastHwmonTickRef.current = Date.now();
        const metrics = extractDockLoadSummary(hw);
        setLoadState((prev) => ({
          metrics,
          history: appendDockLoadHistory(prev.history, metrics),
        }));
      })
      .catch(() => undefined);
    return () => {
      stop = true;
    };
  }, [live, hasSensors, open]);

  useEffect(() => {
    if (!live || !hasUps || !open) return;
    let stop = false;
    void api
      .upsStatus()
      .then((next) => {
        if (!stop) setUps(next);
      })
      .catch(() => undefined);
    const sub = listen<UpsStatus | null>("ups-status", (event) => {
      if (!stop) setUps(event.payload);
    });
    return () => {
      stop = true;
      void sub.then((drop) => drop());
    };
  }, [live, hasUps, open]);

  useEffect(() => {
    if (!live || !hasPrayer || !open) return;
    let stop = false;
    void api
      .prayerStatus()
      .then((next) => {
        if (!stop) setPrayer(next);
      })
      .catch(() => undefined);
    const sub = listen<PrayerStatus>("prayer-status", (event) => {
      if (!stop) setPrayer(event.payload);
    });
    const tick = window.setInterval(() => {
      setPrayer((cur) =>
        cur && cur.remainingSeconds > 0
          ? { ...cur, remainingSeconds: cur.remainingSeconds - 1 }
          : cur,
      );
    }, 1000);
    return () => {
      stop = true;
      window.clearInterval(tick);
      void sub.then((drop) => drop());
    };
  }, [live, hasPrayer, open]);

  useEffect(() => {
    if (!live || !hasWeather) return;
    let stop = false;
    void api
      .weatherStatus()
      .then((next) => {
        if (!stop) setWeather(next);
      })
      .catch(() => undefined);
    const sub = listen<WeatherStatus>("weather-status", (event) => {
      if (!stop) setWeather(event.payload);
    });
    return () => {
      stop = true;
      void sub.then((drop) => drop());
    };
  }, [live, hasWeather]);

  useEffect(() => {
    if (!live || !hasSnapBlock || !open) return;
    let stop = false;
    const tick = () => {
      void api
        .dockSnapshot()
        .then((next) => {
          if (!stop) setDockSnap(next);
        })
        .catch(() => undefined);
    };
    tick();
    const id = window.setInterval(tick, 900);
    return () => {
      stop = true;
      window.clearInterval(id);
    };
  }, [live, hasSnapBlock, open]);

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

  if (clampedLayout) {
    const screenW = window.screen?.width || 1920;
    const screenH = window.screen?.height || 1080;
    const rects = resolveShellLayout({
      screenW,
      screenH,
      dock: dockPrefs,
      startMenu: prefs,
      layout: clampedLayout,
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
                  snapshot={live && hasSnapBlock ? dockSnap : SAMPLE_DOCK}
                  interactive
                  open={open && !closing}
                  ups={ups}
                  prayer={prayer}
                  weather={weather}
                  loadMetrics={
                    live ? (loadState.metrics.length > 0 ? loadState.metrics : undefined) : undefined
                  }
                  loadHistory={live ? loadState.history : undefined}
                  width={r.w}
                  height={r.h}
                  onToggleMic={() => {
                    if (live) void api.dockMicMute().catch(() => undefined);
                  }}
                  onTray={(id) => {
                    if (live) void api.dockTrayClick(id);
                  }}
                  onTrayContext={(id) => {
                    if (live) void api.dockTrayAction(id, "right");
                  }}
                  onOpenUps={() => {
                    closeMenu();
                    if (live) void api.show("ups");
                  }}
                  onOpenPrayer={() => {
                    closeMenu();
                    if (live) void api.show("prayer");
                  }}
                  onOpenWeather={() => {
                    closeMenu();
                    if (live) void api.show("weather");
                  }}
                  onOpenSensors={() => {
                    closeMenu();
                    if (live) void api.show("load");
                  }}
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
          {prefs.showCalendar ? (
            <StartMenuCalendarSidebar
              prefs={prefs}
              dockPrefs={dockPrefs}
              open={open && !closing}
              width={300}
              height={prefs.height}
            />
          ) : null}
        </div>
      </div>
    </div>
  );
}
