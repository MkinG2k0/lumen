import type { CSSProperties, Ref } from "react";

import { StartMenuCalendarSidebar } from "@features/start-menu/calendar-sidebar";
import { StartMenuMediaSidebar } from "@features/start-menu/media-sidebar";
import { StartMenuPhoneSidebar } from "@features/start-menu/phone-sidebar";
import { StartMenuWeatherSidebar } from "@features/start-menu/weather-sidebar";
import type {
  DockFlyoutKind,
  DockPrefs,
  DockSnapshot,
  PrayerStatus,
  ShellBlock,
  StartMenuPrefs,
  UpsStatus,
  WeatherStatus,
} from "@shared/model/types";
import { DockBar } from "./bar";
import type { DockNotchJoin } from "./dock-notch";
import { DockSensorsBar } from "./sensors-bar";
import {
  SAMPLE_DOCK_LOAD_HISTORY,
  SAMPLE_DOCK_LOAD_METRICS,
  type DockLoadHistory,
  type DockLoadMetric,
  type DockLoadMetricId,
} from "./sensors-summary";

type Props = {
  block: ShellBlock;
  dockPrefs: DockPrefs;
  startMenuPrefs: StartMenuPrefs;
  snapshot: DockSnapshot;
  interactive: boolean;
  open?: boolean;
  activeFlyout?: DockFlyoutKind | null;
  ups?: UpsStatus | null;
  prayer?: PrayerStatus | null;
  weather?: WeatherStatus | null;
  loadMetrics?: DockLoadMetric[];
  loadHistory?: DockLoadHistory;
  width?: number;
  height?: number;
  barRef?: Ref<HTMLDivElement>;
  notchJoin?: DockNotchJoin;
  onStart?: () => void;
  onSearch?: () => void;
  onOpenTray?: () => void;
  onTray?: (id: string) => void;
  onTrayContext?: (id: string) => void;
  onOpenLang?: () => void;
  onToggleMic?: () => void;
  onOpenQuick?: () => void;
  onOpenCalendar?: () => void;
  onOpenUps?: () => void;
  onOpenPrayer?: () => void;
  onOpenWeather?: () => void;
  onOpenSensors?: (metricId: DockLoadMetricId) => void;
};

export function StandaloneBlockView({
  block,
  dockPrefs,
  startMenuPrefs,
  snapshot,
  interactive,
  open = true,
  activeFlyout = null,
  ups = null,
  prayer = null,
  weather = null,
  loadMetrics = SAMPLE_DOCK_LOAD_METRICS,
  loadHistory = SAMPLE_DOCK_LOAD_HISTORY,
  width,
  height,
  barRef,
  notchJoin,
  onStart,
  onSearch,
  onOpenTray,
  onTray,
  onTrayContext,
  onOpenLang,
  onToggleMic,
  onOpenQuick,
  onOpenCalendar,
  onOpenUps,
  onOpenPrayer,
  onOpenWeather,
  onOpenSensors,
}: Props) {
  const sizeStyle: CSSProperties = {
    ...(width ? { width: `${width}px` } : {}),
    ...(height ? { height: `${height}px` } : {}),
  };

  if (block.kind === "sensors") {
    const activeMetric: DockLoadMetricId | null =
      activeFlyout && activeFlyout.startsWith("sensors:")
        ? (activeFlyout.slice("sensors:".length) as DockLoadMetricId)
        : null;
    return (
      <DockSensorsBar
        barRef={barRef}
        prefs={dockPrefs}
        metrics={loadMetrics}
        history={loadHistory}
        settings={block.settings}
        interactive={interactive}
        isOpen={Boolean(activeMetric) || activeFlyout === "sensors"}
        activeMetric={activeMetric}
        onOpenMetric={onOpenSensors}
        width={width}
        height={height}
        notchJoin={notchJoin}
        style={sizeStyle}
      />
    );
  }

  if (block.kind === "phone") {
    const customSm: StartMenuPrefs = {
      ...startMenuPrefs,
      height: height ?? startMenuPrefs.height,
    };
    return (
      <div
        ref={barRef}
        style={{
          ...sizeStyle,
          pointerEvents: interactive ? "auto" : "none",
          overflow: "hidden",
        }}
      >
        <StartMenuPhoneSidebar
          prefs={customSm}
          dockPrefs={dockPrefs}
          open={open}
          width={width}
          height={height}
          showActions={block.settings.showActions !== false}
          showMedia={block.settings.showMedia !== false}
        />
      </div>
    );
  }

  if (block.kind === "media") {
    const customSm: StartMenuPrefs = {
      ...startMenuPrefs,
      height: height ?? startMenuPrefs.height,
    };
    return (
      <div
        ref={barRef}
        style={{
          ...sizeStyle,
          pointerEvents: interactive ? "auto" : "none",
          overflow: "hidden",
        }}
      >
        <StartMenuMediaSidebar
          prefs={customSm}
          dockPrefs={dockPrefs}
          open={open}
          width={width}
          height={height}
          showCover={block.settings.showCover !== false}
          showProgress={block.settings.showProgress !== false}
          showVolume={block.settings.showVolume !== false}
        />
      </div>
    );
  }

  if (block.kind === "calendar") {
    const customSm: StartMenuPrefs = {
      ...startMenuPrefs,
      height: height ?? startMenuPrefs.height,
    };
    return (
      <div
        ref={barRef}
        style={{
          ...sizeStyle,
          pointerEvents: interactive ? "auto" : "none",
          overflow: "hidden",
        }}
      >
        <StartMenuCalendarSidebar
          prefs={customSm}
          dockPrefs={dockPrefs}
          open={open}
          width={width}
          height={height}
          showClock={block.settings.showClock !== false}
          hour24={block.settings.hour24 !== false}
          seconds={Boolean(block.settings.seconds)}
          showTodayButton={block.settings.showTodayButton !== false}
          compact={Boolean(block.settings.compact)}
        />
      </div>
    );
  }

  if (block.kind === "weather" && (block.whenVisible === "start-menu" || (height ?? 0) >= 120)) {
    const customSm: StartMenuPrefs = {
      ...startMenuPrefs,
      height: height ?? startMenuPrefs.height,
    };
    return (
      <div
        ref={barRef}
        style={{
          ...sizeStyle,
          pointerEvents: interactive ? "auto" : "none",
          overflow: "hidden",
        }}
      >
        <StartMenuWeatherSidebar
          prefs={customSm}
          dockPrefs={dockPrefs}
          open={open}
          width={width}
          height={height}
          showUv={block.settings.showUv !== false}
          showHourly={block.settings.showHourly !== false}
          showWeekly={block.settings.showWeekly !== false}
          weather={weather}
        />
      </div>
    );
  }

  // All other block kinds (prayer, ups, clock, lang, mic, quick, tray, start-btn, search-btn)
  // render via a single-block DockBar shell so they inherit exact dock theme, glass blur, radius, and flyouts.
  const singleLayout = {
    version: 1 as const,
    blocks: [
      {
        ...block,
        enabled: true,
        whenVisible: "toolbar" as const,
        placement: { mode: "inline" as const, container: "tools" as const, order: 0 },
      },
    ],
  };

  return (
    <div style={sizeStyle} className="dock-standalone-fill flex h-full w-full items-center justify-center">
      <DockBar
        barRef={barRef}
        prefs={height ? { ...dockPrefs, height } : dockPrefs}
        snapshot={snapshot}
        interactive={interactive}
        showHidden={false}
        role="tools"
        activeFlyout={activeFlyout}
        shellLayout={singleLayout}
        showAllBlocks
        ups={ups}
        prayer={prayer}
        weather={weather}
        loadMetrics={loadMetrics}
        notchJoin={notchJoin}
        onStart={onStart}
        onSearch={onSearch}
        onOpenTray={onOpenTray}
        onTray={onTray}
        onTrayContext={onTrayContext}
        onOpenLang={onOpenLang}
        onToggleMic={onToggleMic}
        onOpenQuick={onOpenQuick}
        onOpenCalendar={onOpenCalendar}
        onOpenUps={onOpenUps}
        onOpenPrayer={onOpenPrayer}
        onOpenWeather={onOpenWeather}
        onOpenSensors={onOpenSensors ? (m) => onOpenSensors(m ?? "cpu") : undefined}
      />
    </div>
  );
}
