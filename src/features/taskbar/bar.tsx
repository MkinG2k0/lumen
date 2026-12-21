import {
  Fragment,
  useCallback,
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type Ref,
  type RefObject,
} from "react";
import { Reorder } from "motion/react";

import { formatRemaining, PRAYER_LABELS } from "@features/prayer";
import { formatRainChance, formatTemp, WeatherIcon, wmoMeta } from "@features/weather";
import type {
  DockApp,
  DockFlyoutKind,
  DockPrefs,
  DockSnapshot,
  PrayerStatus,
  ShellBlock,
  ShellLayout,
  UpsStatus,
  WeatherStatus,
} from "@shared/model/types";
import { APP_REORDER_SPRING, appOrderKey } from "./apps-dnd";
import { DockNotchBody, type DockNotchJoin } from "./dock-notch";
import { dockParts, formatDockDate, formatDockTime } from "./model";
import {
  SAMPLE_DOCK_LOAD_METRICS,
  type DockLoadMetric,
  type DockLoadMetricId,
} from "./sensors-summary";
import { inlineBlocksFor } from "./shell-layout";
import { deriveDockThemeVars } from "./themes";
import { beginTrayPointerDrag } from "./tray-dnd";
import "./dock.css";

export type DockTrayDragState = {
  dragId: string;
  insertIndex: number | null;
  chevronDrop: boolean;
};

type Props = {
  prefs: DockPrefs;
  snapshot: DockSnapshot;
  interactive: boolean;
  showHidden: boolean;
  role?: "apps" | "tools";
  side?: boolean;
  activeFlyout?: DockFlyoutKind | null;
  barRef?: Ref<HTMLDivElement>;
  appsRef?: RefObject<HTMLDivElement | null>;
  trayRef?: Ref<HTMLDivElement>;
  chevronRef?: Ref<HTMLButtonElement>;
  trayDrag?: DockTrayDragState | null;
  draggingAppKey?: string | null;
  onActivate?: (hwnd: string, active: boolean) => void;
  onAppGroupClick?: (app: DockApp, anchorX: number, anchorY: number) => void;
  onLaunch?: (path: string) => void;
  onClose?: (hwnd: string) => void;
  onAppHover?: (app: DockApp, anchorX: number, anchorY: number) => void;
  onAppLeave?: () => void;
  onAppContextMenu?: (app: DockApp, anchorX: number, anchorY: number) => void;
  onAppReorder?: (nextKeys: string[]) => void;
  onAppDragStart?: (key: string) => void;
  onAppDragEnd?: (key: string, offset?: { x: number; y: number }) => void;
  onStart?: () => void;
  onSearch?: () => void;
  onTray?: (id: string) => void;
  onTrayContext?: (id: string) => void;
  onTrayDragStart?: (id: string, icon: string) => void;
  onTraySuppressClick?: () => void;
  onToggleHidden?: () => void;
  onOpenTray?: () => void;
  onOpenLang?: () => void;
  onOpenQuick?: () => void;
  onOpenCalendar?: () => void;
  onToggleMic?: () => void;
  ups?: UpsStatus | null;
  onOpenUps?: () => void;
  prayer?: PrayerStatus | null;
  onOpenPrayer?: () => void;
  weather?: WeatherStatus | null;
  onOpenWeather?: () => void;
  shellLayout?: ShellLayout | null;
  startMenuOpen?: boolean;
  showAllBlocks?: boolean;
  loadMetrics?: DockLoadMetric[];
  onOpenSensors?: (metricId?: DockLoadMetricId) => void;
  selectedBlockId?: string | null;
  onSelectBlock?: (blockId: string) => void;
  notchJoin?: DockNotchJoin;
};

export function DockBar({
  prefs,
  snapshot,
  interactive,
  showHidden,
  role = "apps",
  side = false,
  activeFlyout = null,
  barRef,
  appsRef,
  trayRef,
  chevronRef,
  trayDrag = null,
  draggingAppKey = null,
  onActivate,
  onAppGroupClick,
  onLaunch,
  onClose,
  onAppHover,
  onAppLeave,
  onAppContextMenu,
  onAppReorder,
  onAppDragStart,
  onAppDragEnd,
  onStart,
  onSearch,
  onTray,
  onTrayContext,
  onTrayDragStart,
  onTraySuppressClick,
  onToggleHidden,
  onOpenTray,
  onOpenLang,
  onOpenQuick,
  onOpenCalendar,
  onToggleMic,
  ups = null,
  onOpenUps,
  prayer = null,
  onOpenPrayer,
  weather = null,
  onOpenWeather,
  shellLayout = null,
  startMenuOpen = false,
  showAllBlocks = false,
  loadMetrics = SAMPLE_DOCK_LOAD_METRICS,
  onOpenSensors,
  selectedBlockId = null,
  onSelectBlock,
  notchJoin,
}: Props) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);

  const tray = snapshot.tray.filter((icon) => showHidden || prefs.trayHidden || !icon.hidden);
  const parts = dockParts(prefs, snapshot.apps.length).filter((part) =>
    role === "apps" ? part === "start" || part === "apps" : part === "tray" || part === "clock",
  );
  if (role === "apps" && prefs.search && !parts.includes("start")) parts.unshift("start");

  const themeVars = deriveDockThemeVars(prefs);
  const trayExpanded = activeFlyout === "tray" || showHidden;
  const dockStyle = {
    ...themeVars,
    "--dock-h": `${prefs.height}px`,
    "--dock-icon": `${prefs.icon}px`,
    "--dock-radius": `${prefs.radius}px`,
    "--dock-gap": `${prefs.gap}px`,
    "--dock-alpha": String(prefs.opacity / 100),
  } as CSSProperties;

  const inlineBlocks = shellLayout
    ? inlineBlocksFor(shellLayout, role, { startMenuOpen, showAll: showAllBlocks })
    : null;

  const renderInlineBlock = (block: ShellBlock) => {
    const isSelected = selectedBlockId === block.id;
    const wrap = (node: React.ReactNode) =>
      onSelectBlock ? (
        <span
          key={block.id}
          data-shell-block={block.id}
          onClick={(event) => {
            event.stopPropagation();
            onSelectBlock(block.id);
          }}
          className={`inline-flex items-center rounded-md transition-shadow ${
            isSelected
              ? "ring-2 ring-[var(--color-signal)] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)]"
              : "hover:ring-1 hover:ring-white/45"
          }`}
        >
          {node}
        </span>
      ) : (
        <Fragment key={block.id}>{node}</Fragment>
      );

    switch (block.kind) {
      case "start-btn":
        return wrap(
          <button
            type="button"
            className="dock-start"
            title="Пуск"
            aria-label="Пуск"
            onClick={interactive ? onStart : undefined}
          >
            <WinMark />
          </button>,
        );
      case "search-btn":
        return wrap(
          <button
            type="button"
            className="dock-start"
            title="Поиск"
            aria-label="Поиск"
            onClick={interactive ? onSearch : undefined}
          >
            <SearchMark />
          </button>,
        );
      case "apps":
        return wrap(
          interactive && onAppReorder && snapshot.apps.length > 1 ? (
            <Reorder.Group
              ref={appsRef}
              as="div"
              axis={side ? "y" : "x"}
              values={snapshot.apps.map(appOrderKey)}
              onReorder={onAppReorder}
              className="dock-apps"
            >
              {snapshot.apps.map((app) => {
                const pinnedOnly = app.hwnd.startsWith("pin:");
                const running = !pinnedOnly;
                const winCount = app.windows?.length ?? (running ? 1 : 0);
                const grouped = running && winCount > 1;
                const key = appOrderKey(app);
                const isDragged = draggingAppKey === key;
                const dragIconStyle = isDragged ? { transform: "scale(1.06)" } : undefined;
                return (
                  <Reorder.Item
                    as="button"
                    key={key}
                    value={key}
                    type="button"
                    data-app-key={key}
                    dragConstraints={appsRef}
                    dragElastic={0.08}
                    layout="position"
                    transition={APP_REORDER_SPRING}
                    whileDrag={{ scale: 1.04, zIndex: 20, cursor: "grabbing" }}
                    onDragStart={() => onAppDragStart?.(key)}
                    onDragEnd={(_, info) => onAppDragEnd?.(key, info.offset)}
                    className={`dock-app select-none${running ? " is-running" : ""}${grouped ? " is-grouped" : ""}${app.active ? " is-active" : ""}`}
                    style={isDragged ? { zIndex: 20 } : undefined}
                    title={
                      draggingAppKey || (running && prefs.preview && interactive)
                        ? undefined
                        : app.title
                    }
                    aria-label={app.title}
                    onMouseEnter={(event) => {
                      if (draggingAppKey || !running || !prefs.preview || !onAppHover) return;
                      const rect = event.currentTarget.getBoundingClientRect();
                      onAppHover(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                    }}
                    onMouseLeave={() => {
                      if (running) onAppLeave?.();
                    }}
                    onClick={(event) => {
                      if (pinnedOnly) onLaunch?.(app.launch ?? "");
                      else if (grouped && onAppGroupClick) {
                        const rect = event.currentTarget.getBoundingClientRect();
                        onAppGroupClick(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                      } else onActivate?.(app.hwnd, app.active);
                    }}
                    onAuxClick={(event) => {
                      if (event.button === 1 && !pinnedOnly) onClose?.(app.hwnd);
                    }}
                    onContextMenu={(event) => {
                      event.preventDefault();
                      event.stopPropagation();
                      if (draggingAppKey || !onAppContextMenu) return;
                      const rect = event.currentTarget.getBoundingClientRect();
                      onAppContextMenu(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                    }}
                  >
                    {app.icon ? (
                      <img src={app.icon} alt="" draggable={false} style={dragIconStyle} />
                    ) : (
                      <span className="dock-fallback" style={dragIconStyle}>
                        {app.title.slice(0, 1)}
                      </span>
                    )}
                    {running ? <span className="dock-indicator" aria-hidden="true" /> : null}
                  </Reorder.Item>
                );
              })}
            </Reorder.Group>
          ) : (
            <div ref={appsRef} className="dock-apps">
              {snapshot.apps.map((app) => {
                const pinnedOnly = app.hwnd.startsWith("pin:");
                const running = !pinnedOnly;
                const winCount = app.windows?.length ?? (running ? 1 : 0);
                const grouped = running && winCount > 1;
                const key = appOrderKey(app);
                return (
                  <button
                    key={key}
                    data-app-key={key}
                    type="button"
                    className={`dock-app select-none${running ? " is-running" : ""}${grouped ? " is-grouped" : ""}${app.active ? " is-active" : ""}`}
                    title={running && prefs.preview && interactive ? undefined : app.title}
                    aria-label={app.title}
                    onClick={
                      interactive
                        ? (event) => {
                            if (pinnedOnly) onLaunch?.(app.launch ?? "");
                            else if (grouped && onAppGroupClick) {
                              const rect = event.currentTarget.getBoundingClientRect();
                              onAppGroupClick(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                            } else onActivate?.(app.hwnd, app.active);
                          }
                        : undefined
                    }
                  >
                    {app.icon ? (
                      <img src={app.icon} alt="" draggable={false} />
                    ) : (
                      <span className="dock-fallback">{app.title.slice(0, 1)}</span>
                    )}
                    {running ? <span className="dock-indicator" aria-hidden="true" /> : null}
                  </button>
                );
              })}
            </div>
          ),
        );
      case "tray": {
        const showInlineHidden = Boolean(block.settings.showHiddenInline) || prefs.trayHidden;
        const visibleTray = snapshot.tray.filter((icon) => showHidden || showInlineHidden || !icon.hidden);
        return wrap(
          <div
            ref={trayRef}
            className={`dock-tray${trayDrag && trayDrag.insertIndex !== null ? " is-drop-target" : ""}`}
          >
            <button
              ref={chevronRef}
              type="button"
              className={`dock-sys dock-chevron${trayExpanded ? " is-open" : ""}${trayDrag?.chevronDrop ? " is-drop-target" : ""}`}
              title="Скрытые значки"
              aria-label="Скрытые значки"
              aria-pressed={trayExpanded}
              onClick={interactive ? () => (onOpenTray ? onOpenTray() : onToggleHidden?.()) : undefined}
            >
              <Chevron flipped={trayExpanded} />
            </button>
            {visibleTray.map((icon, idx) => (
              <Fragment key={icon.id}>
                {trayDrag?.insertIndex === idx ? (
                  <span className="dock-tray-drop-line" aria-hidden="true" />
                ) : null}
                <button
                  data-tray-id={icon.id}
                  type="button"
                  className={`dock-tray-btn${trayDrag?.dragId === icon.id ? " is-dragging" : ""}`}
                  title={icon.tip || "Значок"}
                  aria-label={icon.tip || "Значок"}
                  onPointerDown={
                    interactive && onTrayDragStart
                      ? (event) =>
                          beginTrayPointerDrag(
                            event,
                            () => onTrayDragStart(icon.id, icon.icon),
                            () => onTraySuppressClick?.(),
                          )
                      : undefined
                  }
                  onClick={interactive ? () => onTray?.(icon.id) : undefined}
                  onContextMenu={
                    interactive && onTrayContext
                      ? (event) => {
                          event.preventDefault();
                          onTrayContext(icon.id);
                        }
                      : undefined
                  }
                >
                  {icon.icon ? <img src={icon.icon} alt="" draggable={false} /> : <span className="dock-dot" />}
                </button>
              </Fragment>
            ))}
            {trayDrag?.insertIndex === visibleTray.length ? (
              <span className="dock-tray-drop-line" aria-hidden="true" />
            ) : null}
          </div>,
        );
      }
      case "lang":
        return wrap(
          <button
            type="button"
            className={`dock-lang${activeFlyout === "lang" ? " is-open" : ""}`}
            title="Раскладка клавиатуры"
            aria-label="Раскладка клавиатуры"
            aria-pressed={activeFlyout === "lang"}
            onClick={interactive ? onOpenLang : undefined}
          >
            {snapshot.lang || "РУС"}
          </button>,
        );
      case "mic":
        if (interactive && !snapshot.micAvailable) return null;
        return wrap(
          <button
            type="button"
            className={`dock-sys dock-mic${snapshot.micMuted ? " is-muted" : ""}`}
            title={snapshot.micMuted ? "Микрофон выключен" : "Микрофон включён"}
            aria-label="Микрофон"
            aria-pressed={snapshot.micMuted}
            onClick={interactive ? onToggleMic : undefined}
          >
            <DockMic muted={Boolean(snapshot.micMuted)} />
          </button>,
        );
      case "quick": {
        const showNet = block.settings.showNetwork !== false;
        const showVol = block.settings.showVolume !== false;
        if (!showNet && !showVol) return null;
        return wrap(
          <button
            type="button"
            className={`dock-quick${activeFlyout === "quick" ? " is-open" : ""}`}
            title="Сеть и звук"
            aria-label="Сеть и звук"
            aria-pressed={activeFlyout === "quick"}
            onClick={interactive ? onOpenQuick : undefined}
          >
            {showNet ? (
              <span className="dock-quick-glyph">
                <Wifi on={snapshot.online} />
              </span>
            ) : null}
            {showVol ? (
              <span className="dock-quick-glyph">
                <Speaker level={snapshot.volume} muted={snapshot.muted} />
              </span>
            ) : null}
          </button>,
        );
      }
      case "prayer": {
        const showIcon = block.settings.showIcon !== false;
        const showName = Boolean(block.settings.showName);
        const showRem = Boolean(block.settings.showRemaining);
        const nextTime = prayer?.nextTime ?? "17:41";
        const nextName = prayer?.nextPrayer ? PRAYER_LABELS[prayer.nextPrayer] : "Магриб";
        const remText = prayer ? formatRemaining(prayer.remainingSeconds) : "25м";
        if (interactive && (!prayer || !prayer.nextPrayer)) return null;
        return wrap(
          <button
            type="button"
            className={`dock-prayer${activeFlyout === "prayer" ? " is-open" : ""}`}
            title={`${nextName} в ${nextTime}`}
            aria-label={`Следующий намаз: ${nextName} в ${nextTime}`}
            aria-pressed={activeFlyout === "prayer"}
            onClick={interactive ? onOpenPrayer : undefined}
          >
            {showIcon ? <PrayerMark /> : null}
            {showName ? <span className="text-[11px] opacity-80">{nextName}</span> : null}
            <b>{showRem ? remText : nextTime}</b>
          </button>,
        );
      }
      case "weather": {
        const showIcon = block.settings.showIcon !== false;
        const showRain = Boolean(block.settings.showRainChance);
        const showCity = Boolean(block.settings.showCity);
        if (interactive && !weather) return null;
        const unit = weather?.unit === "f" ? "f" : "c";
        const tempText = weather ? formatTemp(weather.current.temp, unit) : "14°";
        const rainText = weather ? formatRainChance(weather.current.rainChance) : "45%";
        const cityText = weather?.place || "Москва";
        const meta = weather
          ? wmoMeta(weather.current.weatherCode, weather.current.isDay)
          : wmoMeta(2, true);
        return wrap(
          <button
            type="button"
            className={`dock-prayer${activeFlyout === "weather" ? " is-open" : ""}`}
            title={`${cityText}: ${tempText} · ${meta.label} · Дождь ${rainText}`}
            aria-label={`Погода в ${cityText}: ${tempText}, ${meta.label}`}
            aria-pressed={activeFlyout === "weather"}
            onClick={interactive ? onOpenWeather : undefined}
          >
            {showIcon ? <WeatherIcon kind={meta.icon} className="h-4 w-4 shrink-0" /> : null}
            {showCity ? <span className="max-w-[72px] truncate text-[11px] opacity-80">{cityText}</span> : null}
            <b>{tempText}</b>
            {showRain ? <span className="text-[10.5px] opacity-75">{rainText}</span> : null}
          </button>,
        );
      }
      case "ups": {
        if (interactive && !ups) return null;
        const charge = ups?.charge ?? 100;
        const onBat = Boolean(ups?.onBattery);
        const lowBat = Boolean(ups?.lowBattery);
        const showIcon = block.settings.showIcon !== false;
        const showPct = block.settings.showPercent !== false;
        const showLoad = Boolean(block.settings.showLoad) && ups?.load != null;
        return wrap(
          <button
            type="button"
            className={`dock-ups${onBat ? " is-battery" : ""}${lowBat ? " is-low" : ""}${activeFlyout === "ups" ? " is-open" : ""}`}
            title={`ИБП ${charge}%`}
            aria-label={`ИБП ${charge}%`}
            aria-pressed={activeFlyout === "ups"}
            onClick={interactive ? onOpenUps : undefined}
          >
            {showIcon ? <BatteryMark charge={charge} onBattery={onBat} /> : null}
            {showPct ? <b>{charge}%</b> : null}
            {showLoad ? <small className="text-[10px] opacity-75">{Math.round(ups!.load!)}%</small> : null}
          </button>,
        );
      }
      case "clock": {
        const hour24 = block.settings.hour24 ?? prefs.hour24;
        const seconds = block.settings.seconds ?? prefs.seconds;
        const showDate = block.settings.date ?? prefs.date;
        return wrap(
          <button
            type="button"
            className={`dock-clock${activeFlyout === "calendar" ? " is-open" : ""}`}
            title="Дата, время и уведомления"
            aria-label="Дата, время и уведомления"
            aria-pressed={activeFlyout === "calendar"}
            onClick={interactive ? onOpenCalendar : undefined}
          >
            <b>{formatDockTime(now, hour24, seconds)}</b>
            {showDate ? <small>{formatDockDate(now)}</small> : null}
          </button>,
        );
      }
      case "sensors": {
        const allowed = block.settings.metrics;
        const visible =
          allowed && allowed.length > 0
            ? allowed
                .map((id) => loadMetrics.find((m) => m.id === id))
                .filter((m): m is DockLoadMetric => Boolean(m))
            : loadMetrics.slice(0, 3);
        return wrap(
          <button
            type="button"
            className="dock-prayer gap-2 px-2"
            title="Нагрузка ПК"
            onClick={interactive ? () => onOpenSensors?.(visible[0]?.id ?? "cpu") : undefined}
          >
            {visible.map((m) => (
              <span key={m.id} className="inline-flex items-center gap-1 text-[11px]">
                <i
                  className="inline-block size-1.5 rounded-full"
                  style={{ background: m.accent }}
                  aria-hidden="true"
                />
                <span className="opacity-70">{m.label}</span>
                <b>
                  {m.primary}
                  {m.unit ?? ""}
                </b>
              </span>
            ))}
          </button>,
        );
      }
      case "media":
        return wrap(
          <button
            type="button"
            className="dock-prayer gap-1.5 px-2"
            title="Медиа"
            onClick={interactive ? onStart : undefined}
          >
            <span className="text-[11px]">♫</span>
            <b className="text-[11px]">Медиа</b>
          </button>,
        );
      case "phone":
        return wrap(
          <button
            type="button"
            className="dock-prayer gap-1.5 px-2"
            title="Телефон"
            onClick={interactive ? onStart : undefined}
          >
            <span className="text-[11px]">📱</span>
            <b className="text-[11px]">Телефон</b>
          </button>,
        );
      case "calendar":
        return null;
      default:
        return null;
    }
  };

  const hostRef = useRef<HTMLDivElement | null>(null);
  const attachRef = useCallback(
    (node: HTMLDivElement | null) => {
      hostRef.current = node;
      if (typeof barRef === "function") barRef(node);
      else if (barRef && "current" in barRef) (barRef as { current: HTMLDivElement | null }).current = node;
    },
    [barRef],
  );
  const isNotch = prefs.style === "notch";

  const body = inlineBlocks ? (
    inlineBlocks.map((block) => renderInlineBlock(block))
  ) : (
    parts.map((part, index) => (
        <Fragment key={part}>
          {index > 0 && part !== "clock" ? <i className="dock-sep" /> : null}
          {part === "start" ? (
            <span className="dock-apps">
              {prefs.start ? (
                <button
                  type="button"
                  className="dock-start"
                  title="Пуск"
                  aria-label="Пуск"
                  onClick={onStart}
                >
                  <WinMark />
                </button>
              ) : null}
              {prefs.search ? (
                <button
                  type="button"
                  className="dock-start"
                  title="Поиск"
                  aria-label="Поиск"
                  onClick={onSearch}
                >
                  <SearchMark />
                </button>
              ) : null}
            </span>
          ) : null}
          {part === "apps" ? (
            interactive && onAppReorder && snapshot.apps.length > 1 ? (
              <Reorder.Group
                ref={appsRef}
                as="div"
                axis={side ? "y" : "x"}
                values={snapshot.apps.map(appOrderKey)}
                onReorder={onAppReorder}
                className="dock-apps"
              >
                {snapshot.apps.map((app) => {
                  const pinnedOnly = app.hwnd.startsWith("pin:");
                  const running = !pinnedOnly;
                  const winCount = app.windows?.length ?? (running ? 1 : 0);
                  const grouped = running && winCount > 1;
                  const key = appOrderKey(app);
                  const isDragged = draggingAppKey === key;
                  const dragIconStyle = isDragged ? { transform: "scale(1.06)" } : undefined;
                  return (
                    <Reorder.Item
                      as="button"
                      key={key}
                      value={key}
                      type="button"
                      data-app-key={key}
                      dragConstraints={appsRef}
                      dragElastic={0.08}
                      layout="position"
                      transition={APP_REORDER_SPRING}
                      whileDrag={{ scale: 1.04, zIndex: 20, cursor: "grabbing" }}
                      onDragStart={() => onAppDragStart?.(key)}
                      onDragEnd={(_, info) => onAppDragEnd?.(key, info.offset)}
                      className={`dock-app select-none${running ? " is-running" : ""}${grouped ? " is-grouped" : ""}${app.active ? " is-active" : ""}`}
                      style={isDragged ? { zIndex: 20 } : undefined}
                      title={
                        draggingAppKey || (running && prefs.preview && interactive)
                          ? undefined
                          : app.title
                      }
                      aria-label={app.title}
                      onMouseEnter={(event) => {
                        if (draggingAppKey || !running || !prefs.preview || !onAppHover) return;
                        const rect = event.currentTarget.getBoundingClientRect();
                        onAppHover(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                      }}
                      onMouseLeave={() => {
                        if (running) onAppLeave?.();
                      }}
                      onClick={(event) => {
                        if (pinnedOnly) onLaunch?.(app.launch ?? "");
                        else if (grouped && onAppGroupClick) {
                          const rect = event.currentTarget.getBoundingClientRect();
                          onAppGroupClick(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                        } else onActivate?.(app.hwnd, app.active);
                      }}
                      onAuxClick={(event) => {
                        if (event.button === 1 && !pinnedOnly) onClose?.(app.hwnd);
                      }}
                      onContextMenu={(event) => {
                        event.preventDefault();
                        event.stopPropagation();
                        if (draggingAppKey || !onAppContextMenu) return;
                        const rect = event.currentTarget.getBoundingClientRect();
                        onAppContextMenu(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                      }}
                    >
                      {app.icon ? (
                        <img src={app.icon} alt="" draggable={false} style={dragIconStyle} />
                      ) : (
                        <span className="dock-fallback" style={dragIconStyle}>
                          {app.title.slice(0, 1)}
                        </span>
                      )}
                      {running ? <span className="dock-indicator" aria-hidden="true" /> : null}
                    </Reorder.Item>
                  );
                })}
              </Reorder.Group>
            ) : (
              <div ref={appsRef} className="dock-apps">
                {snapshot.apps.map((app) => {
                  const pinnedOnly = app.hwnd.startsWith("pin:");
                  const running = !pinnedOnly;
                  const winCount = app.windows?.length ?? (running ? 1 : 0);
                  const grouped = running && winCount > 1;
                  const key = appOrderKey(app);
                  return (
                    <button
                      key={key}
                      data-app-key={key}
                      type="button"
                      className={`dock-app select-none${running ? " is-running" : ""}${grouped ? " is-grouped" : ""}${app.active ? " is-active" : ""}`}
                      title={running && prefs.preview && interactive ? undefined : app.title}
                      aria-label={app.title}
                      onMouseEnter={(event) => {
                        if (!running || !prefs.preview || !onAppHover) return;
                        const rect = event.currentTarget.getBoundingClientRect();
                        onAppHover(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                      }}
                      onMouseLeave={() => {
                        if (running) onAppLeave?.();
                      }}
                      onClick={(event) => {
                        if (pinnedOnly) onLaunch?.(app.launch ?? "");
                        else if (grouped && onAppGroupClick) {
                          const rect = event.currentTarget.getBoundingClientRect();
                          onAppGroupClick(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                        } else onActivate?.(app.hwnd, app.active);
                      }}
                      onAuxClick={(event) => {
                        if (event.button === 1 && !pinnedOnly) onClose?.(app.hwnd);
                      }}
                      onContextMenu={(event) => {
                        event.preventDefault();
                        event.stopPropagation();
                        if (!onAppContextMenu) return;
                        const rect = event.currentTarget.getBoundingClientRect();
                        onAppContextMenu(app, rect.left + rect.width / 2, rect.top + rect.height / 2);
                      }}
                    >
                      {app.icon ? (
                        <img src={app.icon} alt="" draggable={false} />
                      ) : (
                        <span className="dock-fallback">{app.title.slice(0, 1)}</span>
                      )}
                      {running ? <span className="dock-indicator" aria-hidden="true" /> : null}
                    </button>
                  );
                })}
              </div>
            )
          ) : null}
          {part === "tray" ? (
            <div
              ref={trayRef}
              className={`dock-tray${trayDrag && trayDrag.insertIndex !== null ? " is-drop-target" : ""}`}
            >
              {prefs.tray ? (
                <button
                  ref={chevronRef}
                  type="button"
                  className={`dock-sys dock-chevron${trayExpanded ? " is-open" : ""}${trayDrag?.chevronDrop ? " is-drop-target" : ""}`}
                  title="Скрытые значки"
                  aria-label="Скрытые значки"
                  aria-pressed={trayExpanded}
                  onClick={() => (onOpenTray ? onOpenTray() : onToggleHidden?.())}
                >
                  <Chevron flipped={trayExpanded} />
                </button>
              ) : null}
              {prefs.tray
                ? tray.map((icon, idx) => (
                    <Fragment key={icon.id}>
                      {trayDrag?.insertIndex === idx ? (
                        <span className="dock-tray-drop-line" aria-hidden="true" />
                      ) : null}
                      <button
                        data-tray-id={icon.id}
                        type="button"
                        className={`dock-tray-btn${trayDrag?.dragId === icon.id ? " is-dragging" : ""}`}
                        title={icon.tip || "Значок"}
                        aria-label={icon.tip || "Значок"}
                        onPointerDown={
                          interactive && onTrayDragStart
                            ? (event) =>
                                beginTrayPointerDrag(
                                  event,
                                  () => onTrayDragStart(icon.id, icon.icon),
                                  () => onTraySuppressClick?.(),
                                )
                            : undefined
                        }
                        onClick={() => onTray?.(icon.id)}
                        onContextMenu={(event) => {
                          if (!onTrayContext) return;
                          event.preventDefault();
                          onTrayContext(icon.id);
                        }}
                      >
                        {icon.icon ? (
                          <img src={icon.icon} alt="" draggable={false} />
                        ) : (
                          <span className="dock-dot" />
                        )}
                      </button>
                    </Fragment>
                  ))
                : null}
              {prefs.tray && trayDrag?.insertIndex === tray.length ? (
                <span className="dock-tray-drop-line" aria-hidden="true" />
              ) : null}
              {prefs.lang ? (
                <button
                  type="button"
                  className={`dock-lang${activeFlyout === "lang" ? " is-open" : ""}`}
                  title="Раскладка клавиатуры"
                  aria-label="Раскладка клавиатуры"
                  aria-pressed={activeFlyout === "lang"}
                  onClick={onOpenLang}
                >
                  {snapshot.lang || "—"}
                </button>
              ) : null}
              {prefs.volume && snapshot.micAvailable ? (
                <button
                  type="button"
                  className={`dock-sys dock-mic${snapshot.micMuted ? " is-muted" : ""}`}
                  title={snapshot.micMuted ? "Микрофон выключен (нажми чтобы включить)" : "Микрофон включён (нажми чтобы выключить)"}
                  aria-label={snapshot.micMuted ? "Включить микрофон" : "Выключить микрофон"}
                  aria-pressed={snapshot.micMuted}
                  onClick={onToggleMic}
                >
                  <DockMic muted={Boolean(snapshot.micMuted)} />
                </button>
              ) : null}
              {prefs.network || prefs.volume ? (
                <button
                  type="button"
                  className={`dock-quick${activeFlyout === "quick" ? " is-open" : ""}`}
                  title="Сеть и звук"
                  aria-label="Сеть и звук"
                  aria-pressed={activeFlyout === "quick"}
                  onClick={onOpenQuick}
                >
                  {prefs.network ? (
                    <span className="dock-quick-glyph" title={snapshot.online ? "Сеть есть" : "Сеть нет"}>
                      <Wifi on={snapshot.online} />
                    </span>
                  ) : null}
                  {prefs.volume ? (
                    <span
                      className="dock-quick-glyph"
                      title={snapshot.muted ? "Звук выключен" : `Звук ${snapshot.volume}%`}
                    >
                      <Speaker level={snapshot.volume} muted={snapshot.muted} />
                    </span>
                  ) : null}
                </button>
              ) : null}
            </div>
          ) : null}
          {part === "clock" ? (
            <>
            {prayer && prayer.showInToolbar && prayer.nextPrayer ? (
              <button
                type="button"
                className={`dock-prayer${activeFlyout === "prayer" ? " is-open" : ""}`}
                title={`${PRAYER_LABELS[prayer.nextPrayer]} в ${prayer.nextTime} (через ${formatRemaining(prayer.remainingSeconds)})`}
                aria-label={`Следующий намаз: ${PRAYER_LABELS[prayer.nextPrayer]} в ${prayer.nextTime}`}
                aria-pressed={activeFlyout === "prayer"}
                onClick={onOpenPrayer}
              >
                <PrayerMark />
                <b>{prayer.nextTime}</b>
              </button>
            ) : null}
            {weather && weather.showInToolbar ? (
              <button
                type="button"
                className={`dock-prayer${activeFlyout === "weather" ? " is-open" : ""}`}
                title={`${weather.place || "Погода"}: ${formatTemp(weather.current.temp, weather.unit)} · ${wmoMeta(weather.current.weatherCode, weather.current.isDay).label}`}
                aria-label={`Погода: ${formatTemp(weather.current.temp, weather.unit)}`}
                aria-pressed={activeFlyout === "weather"}
                onClick={onOpenWeather}
              >
                <WeatherIcon
                  kind={wmoMeta(weather.current.weatherCode, weather.current.isDay).icon}
                  className="h-4 w-4 shrink-0"
                />
                <b>{formatTemp(weather.current.temp, weather.unit)}</b>
              </button>
            ) : null}
            {ups ? (
              <button
                type="button"
                className={`dock-ups${ups.onBattery ? " is-battery" : ""}${ups.lowBattery ? " is-low" : ""}${activeFlyout === "ups" ? " is-open" : ""}`}
                title={ups.onBattery ? `ИБП от батареи, ${ups.charge}%` : `ИБП от сети, ${ups.charge}%`}
                aria-label={ups.onBattery ? `ИБП от батареи, ${ups.charge}%` : `ИБП от сети, ${ups.charge}%`}
                aria-pressed={activeFlyout === "ups"}
                onClick={onOpenUps}
              >
                <BatteryMark charge={ups.charge} onBattery={ups.onBattery} />
                <b>{ups.charge}%</b>
              </button>
            ) : null}
            <button
              type="button"
              className={`dock-clock${activeFlyout === "calendar" ? " is-open" : ""}`}
              title="Дата, время и уведомления"
              aria-label="Дата, время и уведомления"
              aria-pressed={activeFlyout === "calendar"}
              onClick={onOpenCalendar}
            >
              <b>{formatDockTime(now, prefs.hour24, prefs.seconds)}</b>
              {prefs.date ? <small>{formatDockDate(now)}</small> : null}
            </button>
            </>
          ) : null}
        </Fragment>
      ))
  );

  return (
    <div
      ref={attachRef}
      className={`dock${prefs.blur ? " is-blur" : ""}${interactive ? "" : " is-preview"}${side ? " is-side" : ""}${role === "tools" ? " is-tools" : ""}${isNotch ? " is-notch" : ""}`}
      style={dockStyle}
      onContextMenu={(event) => event.preventDefault()}
    >
      {isNotch ? (
        <DockNotchBody
          hostRef={hostRef}
          edge={prefs.appsEdge}
          radius={prefs.radius}
          interactive={interactive}
          join={notchJoin}
        >
          {body}
        </DockNotchBody>
      ) : (
        body
      )}
    </div>
  );
}

function WinMark() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <rect x="0" y="0" width="7" height="7" rx="0.6" fill="#0682E4" />
      <rect x="9" y="0" width="7" height="7" rx="0.6" fill="#0682E4" />
      <rect x="0" y="9" width="7" height="7" rx="0.6" fill="#0682E4" />
      <rect x="9" y="9" width="7" height="7" rx="0.6" fill="#0682E4" />
    </svg>
  );
}

function SearchMark() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="7" cy="7" r="4.2" fill="none" stroke="currentColor" strokeWidth="1.6" />
      <path d="M10.2 10.2 13.4 13.4" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
    </svg>
  );
}

function Chevron({ flipped }: { flipped: boolean }) {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 16 16"
      aria-hidden="true"
      className="dock-chevron-svg"
      style={{ transform: flipped ? "rotate(180deg)" : "rotate(0deg)" }}
    >
      <path
        d="M3.4 9.6 8 5l4.6 4.6"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function Wifi({ on }: { on: boolean }) {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true" opacity={on ? 1 : 0.45}>
      <path d="M1.15 6.15a10.2 10.2 0 0 1 13.7 0" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <path d="M3.15 8.45a7 7 0 0 1 9.7 0" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <path d="M5.15 10.7a3.9 3.9 0 0 1 5.7 0" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <circle cx="8" cy="13.15" r="1.05" fill="currentColor" />
    </svg>
  );
}

function BatteryMark({ charge, onBattery }: { charge: number; onBattery: boolean }) {
  const level = Math.max(0, Math.min(100, charge));
  const fill = 1.6 + (12.2 * level) / 100;
  return (
    <svg width="18" height="14" viewBox="0 0 22 14" aria-hidden="true">
      <rect x="0.8" y="1.2" width="17.2" height="11.6" rx="1.6" fill="none" stroke="currentColor" strokeWidth="1.4" />
      <rect x="18.6" y="4.4" width="2.2" height="5.2" rx="0.6" fill="currentColor" />
      <rect x="2.2" y="2.6" width={fill} height="8.8" rx="0.6" fill="currentColor" opacity={onBattery ? 1 : 0.9} />
    </svg>
  );
}

function Speaker({ level, muted }: { level: number; muted: boolean }) {
  const waves = muted || level <= 0 ? 0 : level < 34 ? 1 : level < 67 ? 2 : 3;
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.1 6.15h2.15L7.7 3.35v9.3L4.25 9.85H2.1Z" fill="currentColor" />
      {waves > 0 ? <path d="M9.35 6.35a2.7 2.7 0 0 1 0 3.3" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
      {waves > 1 ? <path d="M10.85 4.85a5 5 0 0 1 0 6.3" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
      {waves > 2 ? <path d="M12.35 3.4a7.2 7.2 0 0 1 0 9.2" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
      {muted ? <path d="M9.4 5.3 14 10.7M14 5.3 9.4 10.7" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
    </svg>
  );
}

function DockMic({ muted }: { muted: boolean }) {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="5.75" y="2" width="4.5" height="7.2" rx="2.25" />
      <path d="M3.3 7.5a4.7 4.7 0 0 0 9.4 0" />
      <path d="M8 12.2v2" />
      <path d="M5.75 14.2h4.5" />
      {muted ? <path d="M2.5 2.5 13.5 13.5" strokeWidth="1.45" /> : null}
    </svg>
  );
}

function PrayerMark() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M14.5 3.5a8.5 8.5 0 1 0 6 14.5 7 7 0 0 1-6-14.5z" />
      <path d="M17.5 6.5v2" />
      <path d="M16.5 7.5h2" />
    </svg>
  );
}
