import { describe, expect, it } from "vitest";

import { defaultStartMenu } from "@features/start-menu";
import type { ShellBlock } from "@shared/model/types";
import { defaultDock } from "../model";
import { buildLegacyShellLayout, resolveShellLayout } from "../shell-layout";
import {
  buildEditorNativePreviewRequest,
  nativeBarRadius,
  nativePreviewRequestKey,
  nativePreviewSpecForBlock,
  nativeSidebarRadius,
  nativeStartMenuRadius,
  resolveInlineBlockIdForHit,
} from "./native-preview";

function makeStandalone(
  id: string,
  kind: ShellBlock["kind"],
  whenVisible: ShellBlock["whenVisible"],
  width = 300,
  height = 240,
): ShellBlock {
  return {
    id,
    kind,
    enabled: true,
    whenVisible,
    placement: {
      mode: "standalone",
      anchor: { target: "screen", edge: "free", x: 100, y: 100 },
      width,
      height,
      autoSize: false,
    },
    settings: {},
  };
}

describe("editor native preview helpers", () => {
  it("maps native-rendered standalone blocks and leaves webview-only blocks as null", () => {
    expect(
      nativePreviewSpecForBlock(makeStandalone("s1", "sensors", "toolbar", 410, 52), 410, 52),
    ).toMatchObject({ id: "s1", kind: "bar-sensors", width: 410, height: 52 });

    expect(
      nativePreviewSpecForBlock(makeStandalone("s2", "sensors", "start-menu", 290, 520), 290, 520),
    ).toMatchObject({ id: "s2", kind: "start-sidebar", sidebarKind: "sensors", width: 290, height: 520 });

    expect(
      nativePreviewSpecForBlock(makeStandalone("p1", "phone", "start-menu", 310, 520), 310, 520),
    ).toMatchObject({ id: "p1", kind: "start-sidebar", sidebarKind: "phone" });

    expect(
      nativePreviewSpecForBlock(makeStandalone("c1", "calendar", "start-menu", 270, 290), 270, 290),
    ).toMatchObject({ id: "c1", kind: "start-sidebar", sidebarKind: "calendar" });

    expect(
      nativePreviewSpecForBlock(makeStandalone("w1", "weather", "start-menu", 280, 280), 280, 280),
    ).toMatchObject({ id: "w1", kind: "start-sidebar", sidebarKind: "weather" });

    expect(
      nativePreviewSpecForBlock(makeStandalone("w2", "weather", "toolbar", 96, 52), 96, 52),
    ).toBeNull();

    expect(
      nativePreviewSpecForBlock(makeStandalone("m1", "media", "start-menu", 310, 260), 310, 260),
    ).toBeNull();
  });

  it("builds batched native request with synced legacy flags and live resize size", () => {
    const dock = defaultDock();
    const startMenu = defaultStartMenu();
    const baseLayout = buildLegacyShellLayout(dock, startMenu);
    const layout = {
      ...baseLayout,
      blocks: baseLayout.blocks.map((b) =>
        b.kind === "start-btn" ? { ...b, enabled: false } : b,
      ),
    };
    const rects = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu,
      layout,
    });
    const standalone = [
      makeStandalone("sens-tb", "sensors", "toolbar", 400, 52),
      makeStandalone("cal-sm", "calendar", "start-menu", 280, 300),
      makeStandalone("media-sm", "media", "start-menu", 310, 260),
    ];

    const req = buildEditorNativePreviewRequest({
      dock,
      startMenu,
      layout,
      features: { sensors: true, weather: true, phone: true },
      scale: 1.5,
      showStartMenu: true,
      visibleStandalone: standalone,
      rects,
      resize: { target: "start-menu", curW: 812, curH: 644 },
    });

    expect(req.dock.start).toBe(false);
    expect(req.scale).toBe(1.5);
    expect(req.startOpen).toBe(true);
    expect(req.items.map((i) => `${i.id}:${i.kind}`)).toEqual([
      "apps:bar-apps",
      "tools:bar-tools",
      "start-menu:start-main",
      "sens-tb:bar-sensors",
      "cal-sm:start-sidebar",
    ]);
    expect(req.items.find((i) => i.id === "start-menu")).toMatchObject({
      width: 812,
      height: 644,
    });
  });

  it("ignores standalone position-only drag changes in preview request key", () => {
    const dock = defaultDock();
    const startMenu = defaultStartMenu();
    const layoutA = buildLegacyShellLayout(dock, startMenu);
    const calA = makeStandalone("cal-1", "calendar", "start-menu", 280, 300);
    const calB: ShellBlock = {
      ...calA,
      placement: {
        mode: "standalone",
        anchor: { target: "screen", edge: "free", x: 540, y: 310 },
        width: 280,
        height: 300,
        autoSize: false,
      },
    };
    const rects = resolveShellLayout({
      screenW: 1920,
      screenH: 1080,
      dock,
      startMenu,
      layout: { ...layoutA, blocks: [...layoutA.blocks, calA] },
    });

    const reqA = buildEditorNativePreviewRequest({
      dock,
      startMenu,
      layout: { ...layoutA, blocks: [...layoutA.blocks, calA] },
      features: {},
      scale: 1,
      showStartMenu: true,
      visibleStandalone: [calA],
      rects,
      resize: null,
    });
    const reqB = buildEditorNativePreviewRequest({
      dock,
      startMenu,
      layout: { ...layoutA, blocks: [...layoutA.blocks, calB] },
      features: {},
      scale: 1,
      showStartMenu: true,
      visibleStandalone: [calB],
      rects,
      resize: null,
    });

    expect(nativePreviewRequestKey(reqA, 1)).toBe(nativePreviewRequestKey(reqB, 1));
    expect(nativePreviewRequestKey(reqA, 1)).not.toBe(nativePreviewRequestKey(reqA, 2));
  });

  it("resolves inline block ids from native bar hits and matches native corner radii", () => {
    const dock = defaultDock();
    const startMenu = defaultStartMenu();
    const layout = buildLegacyShellLayout(dock, startMenu);

    expect(resolveInlineBlockIdForHit(layout, "apps", "start-btn")).toBe("start-btn");
    expect(resolveInlineBlockIdForHit(layout, "tools", "clock")).toBe("clock");
    expect(resolveInlineBlockIdForHit(layout, "tools", "tray")).toBe("tray");
    expect(resolveInlineBlockIdForHit(layout, "apps", "clock")).toBeNull();

    expect(nativeStartMenuRadius({ ...startMenu, radius: 40 })).toBe(26);
    expect(nativeSidebarRadius({ ...startMenu, radius: 40 })).toBe(20);
    expect(nativeBarRadius({ ...dock, style: "floating", height: 52, radius: 40 })).toBe(26);
    expect(nativeBarRadius({ ...dock, style: "notch", height: 52, radius: 40 })).toBe(18);
  });
});
