import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { defaultStartMenu } from "@features/start-menu";
import { api, desktop } from "@shared/api";
import type {
  DockApp,
  DockFlyoutEvent,
  DockFlyoutKind,
  DockTrayDragEvent,
  HwMonSnapshot,
  PrayerStatus,
  ShellLayout,
  StartMenuEvent,
  UpsStatus,
  WeatherStatus,
} from "@shared/model/types";
import { appOrderKey, reorderAppsByKeys, shouldSuppressAppClickAfterDrag } from "./apps-dnd";
import { DockBar, type DockTrayDragState } from "./bar";
import { DockSensorsBar } from "./sensors-bar";
import {
  EMPTY_DOCK_LOAD_HISTORY,
  appendDockLoadHistory,
  extractDockLoadSummary,
  type DockLoadHistory,
  type DockLoadMetric,
} from "./sensors-summary";
import { CALENDAR_FLYOUT_DEFAULT_HEIGHT, CALENDAR_FLYOUT_WIDTH } from "./flyout/calendar-flyout";
import { LANG_FLYOUT_WIDTH, langFlyoutHeight } from "./flyout/lang-flyout";
import { PRAYER_FLYOUT_HEIGHT, PRAYER_FLYOUT_WIDTH } from "./flyout/prayer-flyout";
import { WEATHER_FLYOUT_HEIGHT, WEATHER_FLYOUT_WIDTH } from "./flyout/weather-flyout";
import { QUICK_FLYOUT_DEFAULT_HEIGHT, QUICK_FLYOUT_WIDTH } from "./flyout/quick-flyout";
import { SENSORS_FLYOUT_DEFAULT_HEIGHT, SENSORS_FLYOUT_WIDTH } from "./flyout/sensors-flyout";
import { trayFlyoutSize } from "./flyout/tray-flyout";
import { UPS_FLYOUT_HEIGHT, UPS_FLYOUT_WIDTH } from "./flyout/ups-flyout";
import { SAMPLE_DOCK, clampDock, defaultDock, dockPrefsKey, edgeIsSide, type DockLive, type DockPrefs, type DockSnapshot } from "./model";
import { clampShellLayout, computeExplicitNotchJoins } from "./shell-layout";
import { adjustMoveIndex, computeBarInsertIndex, pointInRect } from "./tray-dnd";
import "./dock.css";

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
  const winLabel = getCurrentWindow().label;
  const role: "apps" | "tools" | "sensors" =
    winLabel === "dock-tools" ? "tools" : winLabel === "dock-sensors" ? "sensors" : "apps";
  const barRef = useRef<HTMLDivElement>(null);
  const appsRef = useRef<HTMLDivElement>(null);
  const trayRef = useRef<HTMLDivElement>(null);
  const chevronRef = useRef<HTMLButtonElement>(null);
  const [prefs, setPrefs] = useState<DockPrefs>(defaultDock);
  const [shellLayout, setShellLayout] = useState<ShellLayout | null>(null);
  const [startMenuOpen, setStartMenuOpen] = useState(false);
  const [shown, setShown] = useState(true);
  const [sensorsEnabled, setSensorsEnabled] = useState(false);
  const [weatherEnabled, setWeatherEnabled] = useState(false);
  const [snap, setSnap] = useState<DockSnapshot>(SAMPLE_DOCK);
  const [hidden, setHidden] = useState(false);
  const [activeFlyout, setActiveFlyout] = useState<DockFlyoutKind | null>(null);
  const [ups, setUps] = useState<UpsStatus | null>(null);
  const [prayer, setPrayer] = useState<PrayerStatus | null>(null);
  const [weather, setWeather] = useState<WeatherStatus | null>(null);
  const [loadState, setLoadState] = useState<{
    metrics: DockLoadMetric[];
    history: DockLoadHistory;
  }>({ metrics: [], history: EMPTY_DOCK_LOAD_HISTORY });
  const [trayDrag, setTrayDrag] = useState<DockTrayDragState | null>(null);
  const [draggingAppKey, setDraggingAppKey] = useState<string | null>(null);

  const prefsRef = useRef(prefs);
  const shownRef = useRef(shown);
  const sensorsEnabledRef = useRef(sensorsEnabled);
  const weatherEnabledRef = useRef(weatherEnabled);
  const snapRef = useRef(snap);
  const activeFlyoutRef = useRef(activeFlyout);
  const chevronOpenTimerRef = useRef<number | null>(null);
  const suppressTrayClickUntilRef = useRef(0);
  const appDragActiveRef = useRef(false);
  const suppressAppClickUntilRef = useRef(0);
  const dragStartIndexRef = useRef(-1);
  const latestOrderedKeysRef = useRef<string[] | null>(null);
  const snapEpochRef = useRef(0);
  const tickRef = useRef<(() => void) | null>(null);
  prefsRef.current = prefs;
  shownRef.current = shown;
  sensorsEnabledRef.current = sensorsEnabled;
  weatherEnabledRef.current = weatherEnabled;
  snapRef.current = snap;
  activeFlyoutRef.current = activeFlyout;

  const openTrayFlyout = () => {
    const hiddenCount = snapRef.current.tray.filter((icon) => icon.hidden).length;
    const { width, height } = trayFlyoutSize(hiddenCount);
    void api.dockFlyoutToggle("tray", width, height, "left");
  };

  const hasInlineKind = (kind: string) =>
    Boolean(
      shellLayout?.blocks.some(
        (b) =>
          b.enabled &&
          b.kind === kind &&
          b.placement.mode === "inline" &&
          b.placement.container === role,
      ),
    );
  const needUps = role === "tools" || hasInlineKind("ups");
  const needPrayer = role === "tools" || hasInlineKind("prayer");
  const needWeather = weatherEnabled && (role === "tools" || hasInlineKind("weather"));
  const needSensors =
    (role === "sensors" && prefs.sensors && sensorsEnabled) ||
    (sensorsEnabled && hasInlineKind("sensors"));
  const needApps = role === "apps" || hasInlineKind("apps");
  const needTray = role === "tools" || hasInlineKind("tray");
  const needAppsRef = useRef(needApps);
  const needTrayRef = useRef(needTray);
  needAppsRef.current = needApps;
  needTrayRef.current = needTray;

  useEffect(() => {
    if (!needUps) return;
    let stop = false;
    void api
      .upsStatus()
      .then((next) => {
        if (!stop) setUps(next);
      })
      .catch(() => {
        if (!stop) setUps(null);
      });
    const unlisten = desktop()
      ? listen<UpsStatus | null>("ups-status", (event) => {
          if (!stop) setUps(event.payload);
        })
      : null;
    return () => {
      stop = true;
      if (unlisten) void unlisten.then((stopListen) => stopListen());
    };
  }, [needUps]);

  useEffect(() => {
    if (!needPrayer) return;
    let stop = false;
    void api
      .prayerStatus()
      .then((next) => {
        if (!stop) setPrayer(next);
      })
      .catch(() => {
        if (!stop) setPrayer(null);
      });
    const unlisten = desktop()
      ? listen<PrayerStatus>("prayer-status", (event) => {
          if (!stop) setPrayer(event.payload);
        })
      : null;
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
      if (unlisten) void unlisten.then((stopListen) => stopListen());
    };
  }, [needPrayer]);

  useEffect(() => {
    if (!needWeather) return;
    let stop = false;
    void api
      .weatherStatus()
      .then((next) => {
        if (!stop) setWeather(next);
      })
      .catch(() => {
        if (!stop) setWeather(null);
      });
    const unlisten = desktop()
      ? listen<WeatherStatus>("weather-status", (event) => {
          if (!stop) setWeather(event.payload);
        })
      : null;
    return () => {
      stop = true;
      if (unlisten) void unlisten.then((stopListen) => stopListen());
    };
  }, [needWeather]);

  useEffect(() => {
    if (!needSensors) return;
    let stop = false;
    let lastTickAt = 0;
    const ingest = (hw: HwMonSnapshot) => {
      lastTickAt = Date.now();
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
    const unlisten = desktop()
      ? listen<HwMonSnapshot>("hwmon-tick", (event) => {
          if (!stop && event.payload) ingest(event.payload);
        })
      : null;
    const fallbackId = desktop()
      ? window.setInterval(() => {
          if (!stop && Date.now() - lastTickAt > 1800) {
            pull();
          }
        }, 1500)
      : null;
    return () => {
      stop = true;
      if (fallbackId !== null) window.clearInterval(fallbackId);
      if (unlisten) void unlisten.then((stopListen) => stopListen());
    };
  }, [needSensors]);

  useEffect(() => {
    let stop = false;
    const pull = () => {
      void api.dockBoot().then((live) => {
        if (stop) return;
        const next = clampDock(live.dock);
        const nextSensorsEnabled = live.sensorsEnabled ?? false;
        const nextWeatherEnabled = live.weatherEnabled ?? false;
        setShellLayout(live.shellLayout ?? null);
        if (
          dockPrefsKey(next) !== dockPrefsKey(prefsRef.current) ||
          live.taskbarShown !== shownRef.current ||
          nextSensorsEnabled !== sensorsEnabledRef.current ||
          nextWeatherEnabled !== weatherEnabledRef.current
        ) {
          applyLive(live, setPrefs, setShown, setSensorsEnabled, setWeatherEnabled);
        }
      }).catch(() => undefined);
    };
    pull();
    const unlisten = listen<DockLive>("dock-prefs", (event) => {
      if (!stop) {
        setShellLayout(event.payload.shellLayout ?? null);
        applyLive(event.payload, setPrefs, setShown, setSensorsEnabled, setWeatherEnabled);
      }
    });
    const unlistenShellLayout = listen<ShellLayout | null>("shell-layout", (event) => {
      if (!stop) setShellLayout(event.payload ?? null);
    });
    const unlistenStartOpen = listen<StartMenuEvent>("start-menu-open", (event) => {
      if (!stop) setStartMenuOpen(Boolean(event.payload?.open));
    });
    const unlistenFlyout = listen<DockFlyoutEvent>("dock-flyout", (event) => {
      if (!stop) setActiveFlyout(event.payload.kind);
    });
    let snapBusy = false;
    const tick = () => {
      if (snapBusy || appDragActiveRef.current) return;
      snapBusy = true;
      const epoch = snapEpochRef.current;
      void api
        .dockSnapshot({
          includeApps: needAppsRef.current,
          includeTray: needTrayRef.current,
        })
        .then((next) => {
          if (!stop && !appDragActiveRef.current && epoch === snapEpochRef.current) {
            setSnap(next);
          }
        })
        .catch(() => undefined)
        .finally(() => {
          snapBusy = false;
        });
    };
    tickRef.current = tick;
    tick();
    const snapId = window.setInterval(tick, 1000);
    const prefsId = window.setInterval(pull, 15000);
    const unlistenTrayChanged = listen("dock-tray-changed", () => {
      if (!stop) tick();
    });
    const unlistenAppsChanged =
      role === "apps"
        ? listen("dock-apps-changed", () => {
            if (!stop) tick();
          })
        : null;

    const clearChevronTimer = () => {
      if (chevronOpenTimerRef.current !== null) {
        window.clearTimeout(chevronOpenTimerRef.current);
        chevronOpenTimerRef.current = null;
      }
    };

    const unlistenTrayDrag =
      role === "tools"
        ? listen<DockTrayDragEvent>("dock-tray-drag", (event) => {
            if (stop) return;
            const payload = event.payload;
            const side = edgeIsSide(prefsRef.current.appsEdge);
            const trayEl = trayRef.current;
            const cells = trayEl
              ? Array.from(trayEl.querySelectorAll<HTMLElement>("[data-tray-id]"))
              : [];
            const rects = cells.map((el) => el.getBoundingClientRect());
            const overChevron =
              payload.source === "bar" &&
              chevronRef.current !== null &&
              pointInRect(
                chevronRef.current.getBoundingClientRect(),
                payload.toolsX,
                payload.toolsY,
              );

            if (payload.phase === "move") {
              if (payload.over === "tools" && prefsRef.current.tray) {
                if (overChevron) {
                  setTrayDrag({ dragId: payload.id, insertIndex: null, chevronDrop: true });
                  if (activeFlyoutRef.current !== "tray" && chevronOpenTimerRef.current === null) {
                    chevronOpenTimerRef.current = window.setTimeout(() => {
                      chevronOpenTimerRef.current = null;
                      openTrayFlyout();
                    }, 300);
                  }
                } else {
                  clearChevronTimer();
                  const insertIndex = computeBarInsertIndex(
                    rects,
                    payload.toolsX,
                    payload.toolsY,
                    side,
                  );
                  setTrayDrag({ dragId: payload.id, insertIndex, chevronDrop: false });
                }
              } else {
                clearChevronTimer();
                setTrayDrag({ dragId: payload.id, insertIndex: null, chevronDrop: false });
              }
              return;
            }

            clearChevronTimer();
            suppressTrayClickUntilRef.current = Date.now() + 350;
            setTrayDrag(null);

            if (payload.phase === "drop" && payload.over === "tools" && prefsRef.current.tray) {
              if (overChevron) {
                void api.dockTrayMove(payload.id, true);
              } else {
                const rawIndex = computeBarInsertIndex(
                  rects,
                  payload.toolsX,
                  payload.toolsY,
                  side,
                );
                const fromIndex =
                  payload.source === "bar"
                    ? cells.findIndex((el) => el.dataset.trayId === payload.id)
                    : -1;
                const targetIndex =
                  payload.source === "bar" ? adjustMoveIndex(rawIndex, fromIndex) : rawIndex;
                void api.dockTrayMove(payload.id, false, targetIndex);
              }
            }
          })
        : null;

    return () => {
      stop = true;
      tickRef.current = null;
      clearChevronTimer();
      window.clearInterval(snapId);
      window.clearInterval(prefsId);
      void unlisten.then((drop) => drop());
      void unlistenShellLayout.then((drop) => drop());
      void unlistenStartOpen.then((drop) => drop());
      void unlistenFlyout.then((drop) => drop());
      void unlistenTrayChanged.then((drop) => drop());
      if (unlistenAppsChanged) void unlistenAppsChanged.then((drop) => drop());
      if (unlistenTrayDrag) void unlistenTrayDrag.then((drop) => drop());
    };
  }, [role]);

  const cover = snap.fullscreen && !prefs.overFullscreen;
  const visible =
    !shown &&
    prefs.enabled &&
    !cover &&
    (role !== "sensors" || (prefs.sensors && sensorsEnabled && !shellLayout));
  const placeSeq = useRef(Date.now());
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

  const notchJoin =
    prefs.style === "notch" && shellLayout
      ? computeExplicitNotchJoins(
          clampShellLayout(shellLayout, prefs, defaultStartMenu()),
          prefs,
        )[role]
      : undefined;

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
    prefs.style,
    notchJoin?.joinStart ? "js1" : "js0",
    notchJoin?.joinEnd ? "je1" : "je0",
    prefs.date,
    prefs.seconds,
    prefs.hour24,
    prefs.lang,
    prefs.network,
    prefs.volume,
    prefs.tray,
    prefs.trayHidden,
    prefs.sensors,
    prefs.ups,
    prefs.groupApps,
    prefs.monitor,
    hidden,
    snap.lang,
    prefs.ups && ups ? `${ups.charge}:${ups.onBattery ? 1 : 0}` : "",
    prayer && prayer.showInToolbar && prayer.nextPrayer ? prayer.nextTime : "",
    weather && weather.showInToolbar ? `${Math.round(weather.current.temp)}:${weather.current.rainChance}` : "",
    role === "sensors"
      ? loadState.metrics.map((m) => `${m.id}:${m.primary.length}:${m.subline.length}`).join(",")
      : "",
    [...snap.apps.map((app) => `${app.hwnd}:${app.windows?.length ?? 0}`)].sort().join("|"),
    snap.tray.map((icon) => `${icon.id}:${icon.hidden ? 1 : 0}`).join("|"),
    shellLayout?.blocks.some(
      (b) =>
        b.enabled &&
        b.placement.mode === "inline" &&
        b.placement.container === role &&
        b.whenVisible === "start-menu",
    )
      ? startMenuOpen
        ? "sm1"
        : "sm0"
      : "sm-",
    shellLayout
      ? shellLayout.blocks
          .filter((b) => b.enabled && b.placement.mode === "inline" && b.placement.container === role)
          .map((b) => `${b.id}:${b.placement.mode === "inline" ? b.placement.order : 0}:${b.whenVisible}:${JSON.stringify(b.settings)}`)
          .join(",")
      : "legacy",
    role === "tools" && shellLayout?.toolsPanel ? JSON.stringify(shellLayout.toolsPanel) : "",
  ].join("~");

  const lastSizeRef = useRef<{ natural: number; thick: number } | null>(null);

  useLayoutEffect(() => {
    const bar = barRef.current;
    if (!bar || !visible) return;
    const edge = prefs.appsEdge;
    const side = edgeIsSide(edge);
    let cancel = false;

    const isNotch = prefs.style === "notch";
    const measureAndPlace = (force: boolean) => {
      const el = barRef.current;
      if (!el || cancel || appDragActiveRef.current) return;
      const prevW = el.style.width;
      const prevH = el.style.height;
      el.style.width = side ? `${prefs.height}px` : "max-content";
      el.style.height = side ? "max-content" : "";
      el.style.maxWidth = "none";
      el.style.maxHeight = "none";
      const rect = el.getBoundingClientRect();
      const natural =
        Math.ceil(Math.max(side ? el.scrollHeight : el.scrollWidth, side ? rect.height : rect.width)) +
        (isNotch ? 0 : 2);
      if (natural < 18) {
        el.style.width = prevW;
        el.style.height = prevH;
        return;
      }
      const thick = Math.ceil(
        Math.max(side ? el.offsetWidth : el.offsetHeight, prefs.height),
      );
      if (
        !force &&
        lastSizeRef.current &&
        lastSizeRef.current.natural === natural &&
        lastSizeRef.current.thick === thick
      ) {
        el.style.width = isNotch && !side ? "100%" : prevW;
        el.style.height = isNotch && side ? "100vh" : prevH;
        return;
      }
      lastSizeRef.current = { natural, thick };
      if (isNotch) {
        if (side) {
          el.style.width = `${prefs.height}px`;
          el.style.height = "100vh";
        } else {
          el.style.width = "100%";
          el.style.height = "";
        }
      }
      const seq = ++placeSeq.current;
      void place(natural, thick, seq).then((capped) => {
        if (cancel || seq !== placeSeq.current || !barRef.current) return;
        if (isNotch) {
          if (side) {
            barRef.current.style.width = `${prefs.height}px`;
            barRef.current.style.height = "100vh";
          } else {
            barRef.current.style.width = "100%";
            barRef.current.style.height = "";
          }
        } else if (capped > 0 && natural > capped + 1) {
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

  const handleAppDragStart = (key: string) => {
    appDragActiveRef.current = true;
    setDraggingAppKey(key);
    dismissPreviewNow();
    dragStartIndexRef.current = snapRef.current.apps.findIndex((a) => appOrderKey(a) === key);
    latestOrderedKeysRef.current = snapRef.current.apps.map(appOrderKey);
    void api.dockAppsDragging(true);
  };

  const handleAppReorder = (nextKeys: string[]) => {
    latestOrderedKeysRef.current = nextKeys;
    snapEpochRef.current += 1;
    setSnap((prev) => ({
      ...prev,
      apps: reorderAppsByKeys(prev.apps, nextKeys),
    }));
  };

  const handleAppDragEnd = (key: string, offset?: { x: number; y: number }) => {
    appDragActiveRef.current = false;
    setDraggingAppKey(null);
    void api.dockAppsDragging(false);
    const ordered = latestOrderedKeysRef.current ?? snapRef.current.apps.map(appOrderKey);
    const finalIndex = ordered.indexOf(key);
    latestOrderedKeysRef.current = null;
    if (
      shouldSuppressAppClickAfterDrag(
        dragStartIndexRef.current,
        finalIndex,
        offset?.x ?? 0,
        offset?.y ?? 0,
      )
    ) {
      suppressAppClickUntilRef.current = Date.now() + 350;
    }
    if (finalIndex >= 0 && finalIndex !== dragStartIndexRef.current) {
      snapEpochRef.current += 1;
      void api.dockAppsReorder(key, finalIndex).finally(() => {
        tickRef.current?.();
      });
    }
    dragStartIndexRef.current = -1;
  };

  const isSide = edgeIsSide(prefs.appsEdge);

  return (
    <div
      className="dock-host"
      style={{
        opacity: visible ? 1 : 0,
        width: prefs.style === "notch" && !isSide ? "100%" : undefined,
        height: prefs.style === "notch" && isSide ? "100vh" : undefined,
      }}
      onContextMenu={(event) => event.preventDefault()}
    >
      {role === "sensors" ? (
        <DockSensorsBar
          barRef={barRef}
          prefs={prefs}
          metrics={loadState.metrics.length > 0 ? loadState.metrics : undefined}
          history={loadState.metrics.length > 0 ? loadState.history : undefined}
          side={edgeIsSide(prefs.appsEdge)}
          isOpen={
            activeFlyout === "sensors" ||
            (typeof activeFlyout === "string" && activeFlyout.startsWith("sensors:"))
          }
          activeMetric={
            activeFlyout === "sensors:cpu"
              ? "cpu"
              : activeFlyout === "sensors:ram"
                ? "ram"
                : activeFlyout === "sensors:disk"
                  ? "disk"
                  : activeFlyout === "sensors:net"
                    ? "net"
                    : activeFlyout === "sensors:gpu"
                      ? "gpu"
                      : null
          }
          onOpenMetric={(metricId) => {
            const measured = Math.round(barRef.current?.getBoundingClientRect().width ?? 0);
            const width =
              !edgeIsSide(prefs.appsEdge) && measured >= SENSORS_FLYOUT_WIDTH
                ? measured
                : SENSORS_FLYOUT_WIDTH;
            void api.dockFlyoutToggle(
              `sensors:${metricId}`,
              width,
              SENSORS_FLYOUT_DEFAULT_HEIGHT,
              "center",
            );
          }}
          interactive
        />
      ) : (
      <DockBar
        barRef={barRef}
        appsRef={role === "apps" ? appsRef : undefined}
        trayRef={role === "tools" ? trayRef : undefined}
        chevronRef={role === "tools" ? chevronRef : undefined}
        trayDrag={role === "tools" ? trayDrag : null}
        draggingAppKey={role === "apps" ? draggingAppKey : null}
        prefs={prefs}
        snapshot={snap}
        role={role}
        side={edgeIsSide(prefs.appsEdge)}
        activeFlyout={activeFlyout}
        interactive
        showHidden={hidden}
        onToggleHidden={() => setHidden((open) => !open)}
        onOpenTray={openTrayFlyout}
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
        onToggleMic={() => {
          void api
            .dockMicMute()
            .then((next) => {
              setSnap((cur) => ({ ...cur, micMuted: next.micMuted ?? !cur.micMuted }));
              tickRef.current?.();
            })
            .catch(() => undefined);
        }}
        ups={needUps ? ups : null}
        onOpenUps={() => {
          void api.dockFlyoutToggle("ups", UPS_FLYOUT_WIDTH, UPS_FLYOUT_HEIGHT, "right");
        }}
        prayer={needPrayer ? prayer : null}
        onOpenPrayer={() => {
          void api.dockFlyoutToggle("prayer", PRAYER_FLYOUT_WIDTH, PRAYER_FLYOUT_HEIGHT, "right");
        }}
        weather={needWeather ? weather : null}
        onOpenWeather={() => {
          void api.dockFlyoutToggle("weather", WEATHER_FLYOUT_WIDTH, WEATHER_FLYOUT_HEIGHT, "right");
        }}
        shellLayout={shellLayout}
        startMenuOpen={startMenuOpen}
        loadMetrics={loadState.metrics}
        notchJoin={notchJoin}
        onOpenSensors={(metricId) => {
          const kind = metricId ? (`sensors:${metricId}` as DockFlyoutKind) : "sensors";
          void api.dockFlyoutToggle(
            kind,
            SENSORS_FLYOUT_WIDTH,
            SENSORS_FLYOUT_DEFAULT_HEIGHT,
            "right",
          );
        }}
        onTrayContext={(id) => {
          void api.dockTrayAction(id, "right");
        }}
        onActivate={(hwnd, _active) => {
          if (Date.now() < suppressAppClickUntilRef.current) return;
          dismissPreviewNow();
          void api.dockActivate(hwnd, prefs.minimizeActive);
        }}
        onAppGroupClick={
          role === "apps"
            ? (app, anchorX, anchorY) => {
                if (Date.now() < suppressAppClickUntilRef.current) return;
                clearHoverTimers();
                void api
                  .dockPreviewShow(app.hwnd, app.title, anchorX, anchorY, app.windows, {
                    force: true,
                    toggle: true,
                  })
                  .then((shown) => {
                    previewActiveRef.current = shown;
                  });
              }
            : undefined
        }
        onLaunch={(path) => {
          if (Date.now() < suppressAppClickUntilRef.current) return;
          dismissPreviewNow();
          void api.dockLaunch(path);
        }}
        onAppReorder={role === "apps" ? handleAppReorder : undefined}
        onAppDragStart={role === "apps" ? handleAppDragStart : undefined}
        onAppDragEnd={role === "apps" ? handleAppDragEnd : undefined}
        onAppContextMenu={
          role === "apps"
            ? (app, anchorX, anchorY) => {
                dismissPreviewNow();
                void api.dockAppMenuOpen(appOrderKey(app), anchorX, anchorY);
              }
            : undefined
        }
        onClose={(hwnd) => {
          dismissPreviewNow();
          void api.dockClose(hwnd);
        }}
        onAppHover={(app: DockApp, anchorX: number, anchorY: number) => {
          if (!prefs.preview || !visible) return;
          clearHoverTimers();
          if (previewActiveRef.current) {
            void api.dockPreviewShow(app.hwnd, app.title, anchorX, anchorY, app.windows);
          } else {
            hoverOpenTimer.current = window.setTimeout(() => {
              hoverOpenTimer.current = null;
              previewActiveRef.current = true;
              void api.dockPreviewShow(app.hwnd, app.title, anchorX, anchorY, app.windows);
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
          if (Date.now() < suppressTrayClickUntilRef.current) return;
          void api.dockTrayClick(id);
        }}
        onTrayDragStart={(id, icon) => {
          void api.dockTrayDragStart(id, "bar", icon);
        }}
        onTraySuppressClick={() => {
          suppressTrayClickUntilRef.current = Date.now() + 350;
        }}
      />
      )}
    </div>
  );
}

function applyLive(
  live: DockLive,
  setPrefs: (prefs: DockPrefs) => void,
  setShown: (shown: boolean) => void,
  setSensorsEnabled: (enabled: boolean) => void,
  setWeatherEnabled: (enabled: boolean) => void,
) {
  setShown(live.taskbarShown);
  setSensorsEnabled(live.sensorsEnabled ?? false);
  setWeatherEnabled(live.weatherEnabled ?? false);
  setPrefs(clampDock(live.dock));
}

async function place(natural: number, height: number, seq: number) {
  if (natural < 8 || height < 8) return 0;
  return api.dockPlace(natural, height, seq);
}
