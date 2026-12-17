import { useEffect, useRef, useState, type CSSProperties } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import type {
  DockFlyoutEvent,
  DockFlyoutKind,
  DockPrefs,
  HwMonSnapshot,
  MachineStats,
  WeatherStatus,
} from "@shared/model/types";
import { clampDock, defaultDock } from "../model";
import { deriveDockThemeVars } from "../themes";
import {
  ingestCachedSensors,
  prewarmFlyoutCache,
  selectTrayIcons,
  setCachedStats,
  setCachedTray,
  setCachedWeather,
} from "./cache";
import { AppMenuFlyout } from "./app-menu-flyout";
import { CalendarFlyout } from "./calendar-flyout";
import { LangFlyout } from "./lang-flyout";
import { QuickFlyout } from "./quick-flyout";
import { TrayFlyout } from "./tray-flyout";
import { UpsFlyout } from "./ups-flyout";
import { PrayerFlyout } from "./prayer-flyout";
import { WeatherFlyout } from "./weather-flyout";
import { SensorsFlyout } from "./sensors-flyout";
import type { DockLoadMetricId } from "../sensors-summary";
import "./flyout.css";

function sensorsMetricFromKind(kind: DockFlyoutKind): DockLoadMetricId | null {
  switch (kind) {
    case "sensors:cpu":
      return "cpu";
    case "sensors:ram":
      return "ram";
    case "sensors:disk":
      return "disk";
    case "sensors:net":
      return "net";
    case "sensors:gpu":
      return "gpu";
    default:
      return null;
  }
}

function isSensorsKind(kind: DockFlyoutKind): boolean {
  return kind === "sensors" || sensorsMetricFromKind(kind) !== null;
}

function previewKindFromUrl(): DockFlyoutKind | null {
  const raw = new URLSearchParams(window.location.search).get("kind");
  if (
    raw === "lang" ||
    raw === "tray" ||
    raw === "calendar" ||
    raw === "quick" ||
    raw === "ups" ||
    raw === "prayer" ||
    raw === "weather" ||
    raw === "sensors" ||
    raw === "sensors:cpu" ||
    raw === "sensors:ram" ||
    raw === "sensors:disk" ||
    raw === "sensors:net" ||
    raw === "sensors:gpu" ||
    raw === "app-menu"
  ) {
    return raw;
  }
  return "lang";
}

type RenderedFlyout = {
  kind: DockFlyoutKind;
  seq: number;
  width?: number | null;
};

export function DockFlyoutScreen() {
  const live = desktop();
  const [prefs, setPrefs] = useState<DockPrefs>(defaultDock);
  const [rendered, setRendered] = useState<RenderedFlyout | null>(() => {
    if (live) return null;
    const initial = previewKindFromUrl();
    return initial ? { kind: initial, seq: 0 } : null;
  });
  const [closing, setClosing] = useState(false);
  const closeTimerRef = useRef<number | null>(null);
  const openRef = useRef(false);
  openRef.current = rendered !== null && !closing;

  useEffect(() => {
    if (!live) return;
    let stop = false;
    prewarmFlyoutCache();

    const clearCloseTimer = () => {
      if (closeTimerRef.current !== null) {
        window.clearTimeout(closeTimerRef.current);
        closeTimerRef.current = null;
      }
    };

    void api
      .dockBoot()
      .then((boot) => {
        if (!stop) setPrefs(clampDock(boot.dock));
      })
      .catch(() => undefined);
    void api
      .dockFlyoutState()
      .then((openKind) => {
        if (!stop && openKind) {
          clearCloseTimer();
          setClosing(false);
          setRendered((cur) => (cur?.kind === openKind ? cur : { kind: openKind, seq: 0 }));
        }
      })
      .catch(() => undefined);

    const warmTrayId = window.setInterval(() => {
      if (openRef.current) return;
      void api
        .dockSnapshot()
        .then((snap) => {
          if (!stop) setCachedTray(selectTrayIcons(snap.tray));
        })
        .catch(() => undefined);
    }, 4000);

    const subPrefs = listen<{ dock: DockPrefs }>("dock-prefs", (event) => {
      if (!stop) setPrefs(clampDock(event.payload.dock));
    });
    const subHwmon = listen<HwMonSnapshot>("hwmon-tick", (event) => {
      if (!stop && event.payload) ingestCachedSensors(event.payload);
    });
    const subStats = listen<MachineStats>("stats-tick", (event) => {
      if (!stop && event.payload) setCachedStats(event.payload);
    });
    const subWeather = listen<WeatherStatus>("weather-status", (event) => {
      if (!stop && event.payload) setCachedWeather(event.payload);
    });
    const subFlyout = listen<DockFlyoutEvent>("dock-flyout", (event) => {
      if (stop) return;
      const nextKind = event.payload.kind;
      const nextSeq = event.payload.seq;
      const nextWidth = event.payload.width;
      if (nextKind) {
        clearCloseTimer();
        setClosing(false);
        setRendered({ kind: nextKind, seq: nextSeq, width: nextWidth });
      } else {
        setRendered((cur) => {
          if (!cur) return null;
          clearCloseTimer();
          setClosing(true);
          closeTimerRef.current = window.setTimeout(() => {
            closeTimerRef.current = null;
            if (!stop) {
              setClosing(false);
              setRendered(null);
            }
          }, 140);
          return cur;
        });
      }
    });
    return () => {
      stop = true;
      clearCloseTimer();
      window.clearInterval(warmTrayId);
      void subPrefs.then((drop) => drop());
      void subHwmon.then((drop) => drop());
      void subStats.then((drop) => drop());
      void subWeather.then((drop) => drop());
      void subFlyout.then((drop) => drop());
    };
  }, [live]);

  if (!rendered) return null;

  const style = deriveDockThemeVars(prefs) as CSSProperties;

  const sensorsOpen = isSensorsKind(rendered.kind);
  const animKey = sensorsOpen ? "sensors" : `${rendered.kind}-${rendered.seq}`;

  return (
    <div
      className="flyout-stage"
      data-edge={prefs.appsEdge}
      style={style}
      onContextMenu={(event) => event.preventDefault()}
    >
      <div
        key={animKey}
        className={`flyout-anim${closing ? " is-closing" : ""}`}
      >
        {rendered.kind === "lang" ? <LangFlyout seq={rendered.seq} /> : null}
        {rendered.kind === "tray" ? <TrayFlyout seq={rendered.seq} /> : null}
        {rendered.kind === "calendar" ? <CalendarFlyout seq={rendered.seq} /> : null}
        {rendered.kind === "quick" ? <QuickFlyout seq={rendered.seq} /> : null}
        {rendered.kind === "ups" ? <UpsFlyout seq={rendered.seq} /> : null}
        {rendered.kind === "prayer" ? <PrayerFlyout seq={rendered.seq} /> : null}
        {rendered.kind === "weather" ? <WeatherFlyout seq={rendered.seq} /> : null}
        {sensorsOpen ? (
          <SensorsFlyout
            seq={rendered.seq}
            metricId={sensorsMetricFromKind(rendered.kind)}
            width={rendered.width}
          />
        ) : null}
        {rendered.kind === "app-menu" ? <AppMenuFlyout seq={rendered.seq} /> : null}
      </div>
    </div>
  );
}
