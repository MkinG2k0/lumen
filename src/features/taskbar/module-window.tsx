import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { clampStartMenu, defaultStartMenu } from "@features/start-menu";
import { api, desktop } from "@shared/api";
import type {
  DockFlyoutEvent,
  DockFlyoutKind,
  DockLive,
  DockPrefs,
  DockSnapshot,
  HwMonSnapshot,
  PrayerStatus,
  ShellLayout,
  StartMenuPrefs,
  UpsStatus,
  WeatherStatus,
} from "@shared/model/types";
import { CALENDAR_FLYOUT_DEFAULT_HEIGHT, CALENDAR_FLYOUT_WIDTH } from "./flyout/calendar-flyout";
import { LANG_FLYOUT_WIDTH, langFlyoutHeight } from "./flyout/lang-flyout";
import { PRAYER_FLYOUT_HEIGHT, PRAYER_FLYOUT_WIDTH } from "./flyout/prayer-flyout";
import { WEATHER_FLYOUT_HEIGHT, WEATHER_FLYOUT_WIDTH } from "./flyout/weather-flyout";
import { QUICK_FLYOUT_DEFAULT_HEIGHT, QUICK_FLYOUT_WIDTH } from "./flyout/quick-flyout";
import { SENSORS_FLYOUT_DEFAULT_HEIGHT, SENSORS_FLYOUT_WIDTH } from "./flyout/sensors-flyout";
import { trayFlyoutSize } from "./flyout/tray-flyout";
import { UPS_FLYOUT_HEIGHT, UPS_FLYOUT_WIDTH } from "./flyout/ups-flyout";
import { clampDock, defaultDock, SAMPLE_DOCK } from "./model";
import {
  appendDockLoadHistory,
  EMPTY_DOCK_LOAD_HISTORY,
  extractDockLoadSummary,
  type DockLoadHistory,
  type DockLoadMetric,
} from "./sensors-summary";
import { clampShellLayout, computeExplicitNotchJoins } from "./shell-layout";
import { StandaloneBlockView } from "./standalone-block";
import "./dock.css";
import "@features/start-menu/start-menu.css";

export function DockModuleScreen({ blockId }: { blockId: string }) {
  const contentRef = useRef<HTMLDivElement>(null);
  const [dockPrefs, setDockPrefs] = useState<DockPrefs>(defaultDock);
  const [startMenuPrefs, setStartMenuPrefs] = useState<StartMenuPrefs>(defaultStartMenu);
  const [shellLayout, setShellLayout] = useState<ShellLayout | null>(null);
  const [snap, setSnap] = useState<DockSnapshot>(SAMPLE_DOCK);
  const [activeFlyout, setActiveFlyout] = useState<DockFlyoutKind | null>(null);
  const [revealed, setRevealed] = useState(true);
  const [fullscreen, setFullscreen] = useState(false);
  const [fadeMs, setFadeMs] = useState(180);
  const [ups, setUps] = useState<UpsStatus | null>(null);
  const [prayer, setPrayer] = useState<PrayerStatus | null>(null);
  const [weather, setWeather] = useState<WeatherStatus | null>(null);
  const [loadState, setLoadState] = useState<{
    metrics: DockLoadMetric[];
    history: DockLoadHistory;
  }>({ metrics: [], history: EMPTY_DOCK_LOAD_HISTORY });

  useEffect(() => {
    let stop = false;
    const pull = () => {
      void api
        .dockBoot()
        .then((live) => {
          if (stop) return;
          setDockPrefs(clampDock(live.dock));
          setShellLayout(live.shellLayout ?? null);
          if (typeof live.fullscreen === "boolean") {
            setFullscreen(live.fullscreen);
          }
        })
        .catch(() => undefined);
      void api
        .startMenuBoot()
        .then((boot) => {
          if (stop) return;
          setStartMenuPrefs(clampStartMenu(boot.startMenu));
        })
        .catch(() => undefined);
    };
    pull();
    if (!desktop()) return () => { stop = true; };

    const subDock = listen<DockLive>("dock-prefs", (event) => {
      if (stop || !event.payload) return;
      setDockPrefs(clampDock(event.payload.dock));
      if (event.payload.shellLayout !== undefined) {
        setShellLayout(event.payload.shellLayout ?? null);
      }
      if (typeof event.payload.fullscreen === "boolean") {
        setFullscreen(event.payload.fullscreen);
      }
    });
    const subFullscreen = listen<boolean>("dock-fullscreen", (event) => {
      if (!stop) setFullscreen(Boolean(event.payload));
    });
    const subLayout = listen<ShellLayout | null>("shell-layout", (event) => {
      if (!stop) setShellLayout(event.payload ?? null);
    });
    const subSm = listen<StartMenuPrefs>("start-menu-prefs", (event) => {
      if (!stop && event.payload) setStartMenuPrefs(clampStartMenu(event.payload));
    });
    const subFlyout = listen<DockFlyoutEvent>("dock-flyout", (event) => {
      if (!stop) setActiveFlyout(event.payload.kind);
    });
    let revealRaf: number | null = null;
    const cancelRevealRaf = () => {
      if (revealRaf !== null) {
        window.cancelAnimationFrame(revealRaf);
        revealRaf = null;
      }
    };
    const subReveal = listen<{ open: boolean; ms: number }>("dock-modules-reveal", (event) => {
      if (stop || !event.payload) return;
      cancelRevealRaf();
      const nextMs = Math.max(0, Math.round(event.payload.ms ?? 180));
      const nextOpen = Boolean(event.payload.open);
      setFadeMs(nextMs);
      if (nextOpen && nextMs > 0) {
        revealRaf = window.requestAnimationFrame(() => {
          revealRaf = null;
          if (!stop) setRevealed(true);
        });
      } else {
        setRevealed(nextOpen);
      }
    });
    return () => {
      stop = true;
      cancelRevealRaf();
      void subDock.then((drop) => drop());
      void subFullscreen.then((drop) => drop());
      void subLayout.then((drop) => drop());
      void subSm.then((drop) => drop());
      void subFlyout.then((drop) => drop());
      void subReveal.then((drop) => drop());
    };
  }, []);

  const layout = clampShellLayout(shellLayout, dockPrefs, startMenuPrefs);
  const block = layout.blocks.find((b) => b.id === blockId) ?? null;
  const kind = block?.kind ?? null;
  const notchJoin =
    dockPrefs.style === "notch"
      ? computeExplicitNotchJoins(layout, dockPrefs)[blockId]
      : undefined;

  useEffect(() => {
    if (!kind || !desktop()) return;
    if (kind !== "tray" && kind !== "lang" && kind !== "mic" && kind !== "quick") return;
    let stop = false;
    const tick = () => {
      void api
        .dockSnapshot()
        .then((next) => {
          if (!stop) setSnap(next);
        })
        .catch(() => undefined);
    };
    tick();
    const id = window.setInterval(tick, 900);
    return () => {
      stop = true;
      window.clearInterval(id);
    };
  }, [kind]);

  useEffect(() => {
    if (kind !== "ups" || !desktop()) return;
    let stop = false;
    void api.upsStatus().then((next) => { if (!stop) setUps(next); }).catch(() => undefined);
    const sub = listen<UpsStatus | null>("ups-status", (e) => { if (!stop) setUps(e.payload); });
    return () => { stop = true; void sub.then((drop) => drop()); };
  }, [kind]);

  useEffect(() => {
    if (kind !== "prayer" || !desktop()) return;
    let stop = false;
    void api.prayerStatus().then((next) => { if (!stop) setPrayer(next); }).catch(() => undefined);
    const sub = listen<PrayerStatus>("prayer-status", (e) => { if (!stop) setPrayer(e.payload); });
    const tick = window.setInterval(() => {
      setPrayer((cur) =>
        cur && cur.remainingSeconds > 0
          ? { ...cur, remainingSeconds: cur.remainingSeconds - 1 }
          : cur,
      );
    }, 1000);
    return () => { stop = true; window.clearInterval(tick); void sub.then((drop) => drop()); };
  }, [kind]);

  useEffect(() => {
    if (kind !== "weather" || !desktop()) return;
    let stop = false;
    void api.weatherStatus().then((next) => { if (!stop) setWeather(next); }).catch(() => undefined);
    const sub = listen<WeatherStatus>("weather-status", (e) => { if (!stop) setWeather(e.payload); });
    return () => { stop = true; void sub.then((drop) => drop()); };
  }, [kind]);

  useEffect(() => {
    if (kind !== "sensors" || !desktop()) return;
    let stop = false;
    const ingest = (hw: HwMonSnapshot) => {
      const metrics = extractDockLoadSummary(hw);
      setLoadState((prev) => ({
        metrics,
        history: appendDockLoadHistory(prev.history, metrics),
      }));
    };
    void api.hwmonSnapshot().then((hw) => { if (!stop) ingest(hw); }).catch(() => undefined);
    const sub = listen<HwMonSnapshot>("hwmon-tick", (e) => {
      if (!stop && e.payload) ingest(e.payload);
    });
    return () => { stop = true; void sub.then((drop) => drop()); };
  }, [kind]);

  const standalone = block?.placement.mode === "standalone" ? block.placement : null;
  const autoSize = standalone ? standalone.autoSize : false;
  const side = dockPrefs.appsEdge === "left" || dockPrefs.appsEdge === "right";
  const mergedNotch = Boolean(dockPrefs.style === "notch" && block?.settings.mergeNotch);
  const fixedW =
    mergedNotch && side
      ? dockPrefs.height
      : standalone && !autoSize
        ? standalone.width
        : undefined;
  const fixedH =
    mergedNotch && !side
      ? dockPrefs.height
      : standalone && !autoSize
        ? standalone.height
        : undefined;

  useLayoutEffect(() => {
    if (!desktop() || !block || !autoSize) return;
    const el = contentRef.current;
    if (!el) return;
    const report = () => {
      const rect = el.getBoundingClientRect();
      const w = Math.ceil(Math.max(el.scrollWidth, rect.width));
      const h = Math.ceil(Math.max(el.scrollHeight, rect.height));
      if (w >= 24 && h >= 24) {
        void api.dockModulePlace(block.id, w, h);
      }
    };
    report();
    const obs = new ResizeObserver(report);
    obs.observe(el);
    return () => obs.disconnect();
  }, [block, autoSize, loadState.metrics.length, dockPrefs.height]);

  const cover = fullscreen && !dockPrefs.overFullscreen;
  const effectiveRevealed = revealed && !cover;

  useEffect(() => {
    if (!desktop()) return;
    void getCurrentWindow().setIgnoreCursorEvents(!effectiveRevealed);
  }, [effectiveRevealed]);

  if (!block || !block.enabled || block.placement.mode !== "standalone") {
    return null;
  }

  const hiddenTransform =
    dockPrefs.appsEdge === "top"
      ? "translate3d(0, -18px, 0) scale(0.98)"
      : dockPrefs.appsEdge === "left"
        ? "translate3d(-18px, 0, 0) scale(0.98)"
        : dockPrefs.appsEdge === "right"
          ? "translate3d(18px, 0, 0) scale(0.98)"
          : "translate3d(0, 18px, 0) scale(0.98)";

  const mergedSide =
    mergedNotch && standalone && "side" in standalone.anchor
      ? standalone.anchor.side
      : null;
  const notchAlignClass =
    dockPrefs.style === "notch"
      ? dockPrefs.appsEdge === "top"
        ? mergedSide === "left"
          ? "items-start justify-end"
          : mergedSide === "right"
            ? "items-start justify-start"
            : "items-start justify-center"
        : dockPrefs.appsEdge === "left"
          ? mergedSide === "top"
            ? "items-end justify-start"
            : mergedSide === "bottom"
              ? "items-start justify-start"
              : "items-center justify-start"
          : dockPrefs.appsEdge === "right"
            ? mergedSide === "top"
              ? "items-end justify-end"
              : mergedSide === "bottom"
                ? "items-start justify-end"
                : "items-center justify-end"
            : mergedSide === "left"
              ? "items-end justify-end"
              : mergedSide === "right"
                ? "items-end justify-start"
                : "items-end justify-center"
      : "items-center justify-center";

  return (
    <div
      className={`flex h-screen w-screen ${notchAlignClass} overflow-hidden bg-transparent`}
      style={{
        opacity: effectiveRevealed ? 1 : 0,
        transform: effectiveRevealed ? "translate3d(0, 0, 0) scale(1)" : hiddenTransform,
        transition:
          fadeMs > 0
            ? `opacity ${fadeMs}ms cubic-bezier(0.33, 1, 0.68, 1), transform ${fadeMs}ms cubic-bezier(0.33, 1, 0.68, 1)`
            : "none",
        pointerEvents: effectiveRevealed ? "auto" : "none",
      }}
    >
      <div
        ref={contentRef}
        className={autoSize ? "inline-flex h-max w-max" : "h-full w-full"}
      >
        <StandaloneBlockView
          block={block}
          dockPrefs={dockPrefs}
          startMenuPrefs={startMenuPrefs}
          snapshot={snap}
          interactive
          open
          activeFlyout={activeFlyout}
          ups={ups}
          prayer={prayer}
          weather={weather}
          loadMetrics={loadState.metrics.length > 0 ? loadState.metrics : undefined}
          loadHistory={loadState.history}
          width={fixedW}
          height={fixedH}
          notchJoin={notchJoin}
          onStart={() => void api.dockStart()}
          onSearch={() => void api.dockSearch()}
          onOpenTray={() => {
            const hiddenCount = snap.tray.filter((icon) => icon.hidden).length;
            const { width, height } = trayFlyoutSize(hiddenCount);
            void api.dockFlyoutToggle("tray", width, height, "left");
          }}
          onTray={(id) => void api.dockTrayClick(id)}
          onTrayContext={(id) => void api.dockTrayAction(id, "right")}
          onOpenLang={() => {
            void api.dockFlyoutToggle("lang", LANG_FLYOUT_WIDTH, langFlyoutHeight(3), "right");
          }}
          onToggleMic={() => {
            void api.dockMicMute().catch(() => undefined);
          }}
          onOpenQuick={() => {
            void api.dockFlyoutToggle("quick", QUICK_FLYOUT_WIDTH, QUICK_FLYOUT_DEFAULT_HEIGHT, "right");
          }}
          onOpenCalendar={() => {
            void api.dockFlyoutToggle("calendar", CALENDAR_FLYOUT_WIDTH, CALENDAR_FLYOUT_DEFAULT_HEIGHT, "right");
          }}
          onOpenUps={() => {
            void api.dockFlyoutToggle("ups", UPS_FLYOUT_WIDTH, UPS_FLYOUT_HEIGHT, "right");
          }}
          onOpenPrayer={() => {
            void api.dockFlyoutToggle("prayer", PRAYER_FLYOUT_WIDTH, PRAYER_FLYOUT_HEIGHT, "right");
          }}
          onOpenWeather={() => {
            void api.dockFlyoutToggle("weather", WEATHER_FLYOUT_WIDTH, WEATHER_FLYOUT_HEIGHT, "right");
          }}
          onOpenSensors={(metricId) => {
            void api.dockFlyoutToggle(
              `sensors:${metricId}` as DockFlyoutKind,
              SENSORS_FLYOUT_WIDTH,
              SENSORS_FLYOUT_DEFAULT_HEIGHT,
              "left",
            );
          }}
        />
      </div>
    </div>
  );
}
