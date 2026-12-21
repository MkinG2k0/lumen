import { describe, expect, it } from "vitest";

import { defaultStartMenu } from "@features/start-menu";
import { isScreenAnchor } from "@shared/model/types";
import { defaultDock } from "./model";
import {
  blockDisplayLabel,
  buildLegacyShellLayout,
  clampShellLayout,
  computeExplicitNotchJoins,
  computeSnapAnchor,
  computeStartMenuBoundingBox,
  describeAnchor,
  duplicateShellBlock,
  inlineBlocksFor,
  mergeToolsPanelWithNearestContainer,
  removeShellBlock,
  resolveShellLayout,
  SHELL_BLOCK_CATALOG,
  SHELL_BLOCK_KINDS,
  syncLegacyFromShellLayout,
} from "./shell-layout";

describe("shell-layout", () => {
  it("migrates legacy DockPrefs + StartMenuPrefs + PrayerPrefs into complete ShellLayout", () => {
    const dock = { ...defaultDock(), sensors: true, ups: false, search: true };
    const startMenu = { ...defaultStartMenu(), showPhone: true, showMedia: false };
    const layout = buildLegacyShellLayout(dock, startMenu, {
      showInToolbar: true,
      toolbarShowCountdown: true,
    });

    expect(layout.version).toBe(1);
    expect(layout.blocks.length).toBe(SHELL_BLOCK_KINDS.length);

    const sensors = layout.blocks.find((b) => b.kind === "sensors")!;
    expect(sensors.enabled).toBe(true);
    expect(sensors.whenVisible).toBe("toolbar");
    expect(sensors.placement.mode).toBe("standalone");
    if (sensors.placement.mode === "standalone") {
      expect(sensors.placement.anchor.target).toBe("apps");
    }

    const phone = layout.blocks.find((b) => b.kind === "phone")!;
    expect(phone.enabled).toBe(true);
    expect(phone.whenVisible).toBe("start-menu");
    expect(phone.placement.mode).toBe("standalone");

    const prayer = layout.blocks.find((b) => b.kind === "prayer")!;
    expect(prayer.enabled).toBe(true);
    expect(prayer.placement.mode).toBe("inline");
    expect(prayer.settings.showRemaining).toBe(true);

    const ups = layout.blocks.find((b) => b.kind === "ups")!;
    expect(ups.enabled).toBe(false);
  });

  it("clamps invalid layout input and restores missing built-in blocks", () => {
    const dock = defaultDock();
    const sm = defaultStartMenu();
    const clamped = clampShellLayout(
      {
        version: 1,
        blocks: [
          {
            id: "sensors",
            kind: "sensors",
            enabled: true,
            whenVisible: "toolbar",
            placement: {
              mode: "standalone",
              anchor: { target: "apps", side: "left", align: "center", gap: 999, offset: 0 },
              width: 99999,
              height: 5,
              autoSize: false,
            },
            settings: { metrics: [] },
          },
        ],
      },
      dock,
      sm,
    );

    expect(clamped.blocks.length).toBe(SHELL_BLOCK_KINDS.length);
    const sensors = clamped.blocks.find((b) => b.kind === "sensors")!;
    expect(sensors.settings.metrics).toEqual(["cpu", "ram", "disk", "net", "gpu"]);
    if (sensors.placement.mode === "standalone") {
      expect(sensors.placement.width).toBe(2400);
      expect(sensors.placement.height).toBe(36);
      if (!isScreenAnchor(sensors.placement.anchor)) {
        expect(sensors.placement.anchor.gap).toBe(120);
      }
    }
  });

  it("resolves anchored standalone blocks relative to apps and start-menu without crashing on cycles", () => {
    const dock = { ...defaultDock(), sensors: true };
    const sm = { ...defaultStartMenu(), showPhone: true, showMedia: true };
    const layout = buildLegacyShellLayout(dock, sm);

    const rects = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu: sm,
      layout,
      measured: {
        apps: { w: 400, h: 52 },
        tools: { w: 280, h: 52 },
      },
    });

    expect(rects.apps.x).toBe(760);
    expect(rects.apps.y).toBe(1080 - 8 - 52);
    // sensors is anchored left of apps with gap 10
    expect(rects.sensors.x).toBe(rects.apps.x - 10 - rects.sensors.w);
    expect(rects.sensors.y).toBe(rects.apps.y);
    // phone is anchored right of start-menu with gap 12
    expect(rects.phone.x).toBe(rects["start-menu"].x + rects["start-menu"].w + 12);
    // media is anchored left of start-menu with gap 12
    expect(rects.media.x).toBe(rects["start-menu"].x - 12 - rects.media.w);

    // Cycle protection
    const cyclic = {
      ...layout,
      blocks: layout.blocks.map((b) =>
        b.id === "sensors"
          ? {
              ...b,
              placement: {
                mode: "standalone" as const,
                anchor: { target: "phone", side: "left" as const, align: "center" as const, gap: 8, offset: 0 },
                width: 300,
                height: 52,
                autoSize: false,
              },
            }
          : b.id === "phone"
            ? {
                ...b,
                placement: {
                  mode: "standalone" as const,
                  anchor: { target: "sensors", side: "right" as const, align: "center" as const, gap: 8, offset: 0 },
                  width: 310,
                  height: 526,
                  autoSize: false,
                },
              }
            : b,
      ),
    };
    const cyclicRects = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu: sm,
      layout: cyclic,
    });
    expect(Number.isFinite(cyclicRects.sensors.x)).toBe(true);
    expect(Number.isFinite(cyclicRects.phone.x)).toBe(true);
  });

  it("snaps dragged standalone blocks to nearby sides of apps/start-menu", () => {
    const appsRect = { x: 760, y: 1020, w: 400, h: 52 };
    const snap = computeSnapAnchor({
      blockId: "sensors",
      dragRect: { x: 344, y: 1024, w: 400, h: 52 }, // 6px away from 760 - 10 - 400 = 350
      targets: { apps: appsRect },
      screenW: 1920,
      screenH: 1080,
      margin: 8,
    });

    expect(snap.anchor.target).toBe("apps");
    if (!isScreenAnchor(snap.anchor)) {
      expect(snap.anchor.side).toBe("left");
      expect(snap.anchor.align).toBe("center");
    }
    expect(snap.x).toBe(350);
    expect(snap.y).toBe(1020);
    expect(snap.guides.length).toBeGreaterThan(0);
  });

  it("filters inline blocks by container and whenVisible", () => {
    const dock = defaultDock();
    const sm = defaultStartMenu();
    const layout = buildLegacyShellLayout(dock, sm);
    // Mark ups as start-menu only while staying inline in tools
    const modified = {
      ...layout,
      blocks: layout.blocks.map((b) =>
        b.kind === "ups" ? { ...b, enabled: true, whenVisible: "start-menu" as const } : b,
      ),
    };

    const toolbarOnly = inlineBlocksFor(modified, "tools", { startMenuOpen: false });
    expect(toolbarOnly.some((b) => b.kind === "ups")).toBe(false);

    const withStartOpen = inlineBlocksFor(modified, "tools", { startMenuOpen: true });
    expect(withStartOpen.some((b) => b.kind === "ups")).toBe(true);
  });

  it("syncs legacy flags from ShellLayout and computes Start Menu bounding box", () => {
    const dock = defaultDock();
    const sm = defaultStartMenu();
    const layout = buildLegacyShellLayout(dock, sm);
    const updated = {
      ...layout,
      blocks: layout.blocks.map((b) =>
        b.kind === "sensors" ? { ...b, enabled: true } : b.kind === "phone" ? { ...b, enabled: true } : b,
      ),
    };
    const synced = syncLegacyFromShellLayout(updated, dock, sm);
    expect(synced.dock.sensors).toBe(true);
    expect(synced.startMenu.showPhone).toBe(true);

    const bbox = computeStartMenuBoundingBox(
      { x: 600, y: 400, w: 680, h: 526 },
      [
        { x: 278, y: 666, w: 310, h: 260 },
        { x: 1292, y: 400, w: 310, h: 526 },
      ],
      16,
    );
    expect(bbox.x).toBe(278 - 16);
    expect(bbox.w).toBe(1292 + 310 - 278 + 32);
  });

  it("duplicates blocks with unique ids, places them on screen, preserves them on clamp, and removes copies safely", () => {
    const dock = { ...defaultDock(), sensors: true };
    const sm = defaultStartMenu();
    const layout = buildLegacyShellLayout(dock, sm);
    const rects = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu: sm,
      layout,
    });

    // Cannot duplicate apps
    expect(duplicateShellBlock(layout, "apps", { rects })).toBeNull();

    // Duplicate standalone sensors block
    const firstDup = duplicateShellBlock(layout, "sensors", {
      rects,
      screenW: 1920,
      screenH: 1080,
      margin: dock.margin,
      dockHeight: dock.height,
    });
    expect(firstDup).not.toBeNull();
    expect(firstDup!.created.id).toBe("sensors-2");
    expect(firstDup!.created.kind).toBe("sensors");
    expect(firstDup!.created.enabled).toBe(true);
    expect(firstDup!.created.placement.mode).toBe("standalone");

    // Duplicate a second time -> sensors-3
    const rects2 = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu: sm,
      layout: firstDup!.layout,
    });
    const secondDup = duplicateShellBlock(firstDup!.layout, "sensors", {
      rects: rects2,
      screenW: 1920,
      screenH: 1080,
      margin: dock.margin,
      dockHeight: dock.height,
    });
    expect(secondDup!.created.id).toBe("sensors-3");

    // Duplicate inline block (prayer) -> spawns standalone block on screen
    const prayerDup = duplicateShellBlock(secondDup!.layout, "prayer", {
      rects: rects2,
      screenW: 1920,
      screenH: 1080,
      margin: dock.margin,
      dockHeight: dock.height,
    });
    expect(prayerDup!.created.id).toBe("prayer-2");
    expect(prayerDup!.created.placement.mode).toBe("standalone");

    // Labels disambiguate duplicates
    const s1 = prayerDup!.layout.blocks.find((b) => b.id === "sensors")!;
    const s2 = prayerDup!.layout.blocks.find((b) => b.id === "sensors-2")!;
    expect(blockDisplayLabel(s1, prayerDup!.layout.blocks)).toBe("Нагрузка ПК #1");
    expect(blockDisplayLabel(s2, prayerDup!.layout.blocks)).toBe("Нагрузка ПК #2");
    expect(
      describeAnchor(
        { target: "sensors-2", side: "right", align: "center", gap: 10, offset: 0 },
        prayerDup!.layout.blocks,
      ),
    ).toBe("справа от «Нагрузка #2»");

    // clampShellLayout preserves duplicate blocks
    const clamped = clampShellLayout(prayerDup!.layout, dock, sm);
    expect(clamped.blocks.filter((b) => b.kind === "sensors").length).toBe(3);
    expect(clamped.blocks.filter((b) => b.kind === "prayer").length).toBe(2);

    // syncLegacyFromShellLayout stays true if any instance is enabled
    const withFirstDisabled = {
      ...clamped,
      blocks: clamped.blocks.map((b) => (b.id === "sensors" ? { ...b, enabled: false } : b)),
    };
    expect(syncLegacyFromShellLayout(withFirstDisabled, dock, sm).dock.sensors).toBe(true);

    // removeShellBlock removes duplicate and detaches blocks anchored to it
    const anchoredToDup = {
      ...firstDup!.layout,
      blocks: firstDup!.layout.blocks.map((b) =>
        b.id === "sensors" && b.placement.mode === "standalone"
          ? {
              ...b,
              placement: {
                ...b.placement,
                anchor: { target: "sensors-2", side: "left" as const, align: "center" as const, gap: 8, offset: 0 },
              },
            }
          : b,
      ),
    };
    const afterRemove = removeShellBlock(anchoredToDup, "sensors-2", rects2);
    expect(afterRemove.blocks.filter((b) => b.kind === "sensors").length).toBe(1);
    const remainingSensors = afterRemove.blocks.find((b) => b.id === "sensors")!;
    expect(remainingSensors.placement.mode).toBe("standalone");
    if (remainingSensors.placement.mode === "standalone") {
      expect(isScreenAnchor(remainingSensors.placement.anchor)).toBe(true);
    }

    // Cannot remove the last remaining instance of a kind
    expect(removeShellBlock(afterRemove, "sensors")).toBe(afterRemove);
  });

  it("moves and merges the right tools panel with the main toolbar in notch mode", () => {
    const dock = { ...defaultDock(), style: "notch" as const, sensors: true };
    const sm = defaultStartMenu();
    const baseLayout = buildLegacyShellLayout(dock, sm);

    // Move toolsPanel to free screen coordinates
    const movedLayout = clampShellLayout(
      {
        ...baseLayout,
        toolsPanel: {
          anchor: { target: "screen", edge: "free", x: 1400, y: 120 },
        },
      },
      dock,
      sm,
    );
    expect(movedLayout.toolsPanel?.anchor).toEqual({
      target: "screen",
      edge: "free",
      x: 1400,
      y: 120,
    });
    const movedRects = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu: sm,
      layout: movedLayout,
    });
    expect(movedRects.tools.x).toBe(1400);
    expect(movedRects.tools.y).toBe(120);

    // Merge default right-side tools panel with apps in notch mode (alongside merged sensors on left)
    const sensorsMerged = {
      ...baseLayout,
      blocks: baseLayout.blocks.map((b) =>
        b.id === "sensors" ? { ...b, settings: { ...b.settings, mergeNotch: true } } : b,
      ),
    };
    const initialRects = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu: sm,
      layout: sensorsMerged,
    });
    const mergedToolsPanel = mergeToolsPanelWithNearestContainer(
      sensorsMerged,
      dock,
      initialRects,
    );
    expect(mergedToolsPanel.mergeNotch).toBe(true);
    expect(mergedToolsPanel.anchor).toEqual({
      target: "apps",
      side: "right",
      align: "center",
      gap: 0,
      offset: 0,
    });

    const mergedLayout = clampShellLayout(
      { ...sensorsMerged, toolsPanel: mergedToolsPanel },
      dock,
      sm,
    );
    const mergedRects = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu: sm,
      layout: mergedLayout,
    });
    // Zero gap between apps and tools when merged
    expect(mergedRects.tools.x).toBe(mergedRects.apps.x + mergedRects.apps.w);

    // Notch joins cover sensors (end), apps (both start and end), and tools (start)
    const joins = computeExplicitNotchJoins(mergedLayout, dock);
    expect(joins.sensors).toEqual({ joinStart: false, joinEnd: true });
    expect(joins.apps).toEqual({ joinStart: true, joinEnd: true });
    expect(joins.tools).toEqual({ joinStart: true, joinEnd: false });

    // Toggling merge again unmerges and restores gap
    const unmergedToolsPanel = mergeToolsPanelWithNearestContainer(
      mergedLayout,
      dock,
      mergedRects,
    );
    expect(unmergedToolsPanel.mergeNotch).toBe(false);
    expect(isScreenAnchor(unmergedToolsPanel.anchor)).toBe(false);
    if (!isScreenAnchor(unmergedToolsPanel.anchor)) {
      expect(unmergedToolsPanel.anchor.gap).toBe(8);
    }
  });

  it("registers weather block in catalog and syncs legacy weatherShowInToolbar", () => {
    const dock = defaultDock();
    const sm = defaultStartMenu();
    const layout = buildLegacyShellLayout(dock, sm);
    const weather = layout.blocks.find((b) => b.kind === "weather");
    expect(weather).toBeDefined();
    expect(weather?.whenVisible).toBe("toolbar");
    expect(weather?.placement.mode).toBe("inline");
    expect(SHELL_BLOCK_CATALOG.weather.featureId).toBe("weather");
    expect(SHELL_BLOCK_CATALOG.weather.allowInline).toBe(true);
    expect(SHELL_BLOCK_CATALOG.weather.allowStartMenuVisibility).toBe(true);

    const visibleTools = inlineBlocksFor(layout, "tools");
    expect(visibleTools.some((b) => b.kind === "weather")).toBe(true);

    const disabledLayout = {
      ...layout,
      blocks: layout.blocks.map((b) => (b.kind === "weather" ? { ...b, enabled: false } : b)),
    };
    expect(inlineBlocksFor(disabledLayout, "tools").some((b) => b.kind === "weather")).toBe(false);
    expect(syncLegacyFromShellLayout(disabledLayout, dock, sm).weatherShowInToolbar).toBe(false);
  });

  it("registers calendar block in catalog, appends to legacy layouts, and syncs showCalendar", () => {
    const dock = defaultDock();
    const sm = { ...defaultStartMenu(), showCalendar: true };
    const layout = buildLegacyShellLayout(dock, sm);
    const calendar = layout.blocks.find((b) => b.kind === "calendar");
    expect(calendar).toBeDefined();
    expect(calendar?.enabled).toBe(true);
    expect(calendar?.whenVisible).toBe("start-menu");
    expect(calendar?.placement.mode).toBe("standalone");
    expect(SHELL_BLOCK_CATALOG.calendar.allowInline).toBe(false);
    expect(SHELL_BLOCK_CATALOG.calendar.allowStandalone).toBe(true);
    expect(SHELL_BLOCK_CATALOG.calendar.allowStartMenuVisibility).toBe(true);

    // Existing saved layout without calendar gets it appended disabled.
    const withoutCalendar = {
      ...layout,
      blocks: layout.blocks.filter((b) => b.kind !== "calendar"),
    };
    const clamped = clampShellLayout(withoutCalendar, dock, sm);
    const appended = clamped.blocks.find((b) => b.kind === "calendar");
    expect(appended).toBeDefined();
    expect(appended?.enabled).toBe(false);

    // Syncs back to startMenu.showCalendar.
    expect(syncLegacyFromShellLayout(layout, dock, defaultStartMenu()).startMenu.showCalendar).toBe(true);
    expect(syncLegacyFromShellLayout(clamped, dock, sm).startMenu.showCalendar).toBe(false);

    // Standalone rect resolves anchored to start-menu.
    const rects = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu: sm,
      layout,
    });
    expect(rects.calendar).toBeDefined();
    expect(rects.calendar.w).toBe(300);
    expect(rects.calendar.h).toBe(320);
    expect(rects.calendar.x).toBeGreaterThanOrEqual(rects["start-menu"].x + rects["start-menu"].w);
  });
});
