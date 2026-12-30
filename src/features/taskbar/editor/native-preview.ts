import type {
  DockPrefs,
  EditorPreviewItemRequest,
  EditorPreviewRequest,
  FeatureId,
  ShellBlock,
  ShellBlockKind,
  ShellInlineContainer,
  ShellLayout,
  StartMenuPrefs,
} from "@shared/model/types";
import {
  inlineBlocksFor,
  syncLegacyFromShellLayout,
  type ShellRect,
} from "../shell-layout";

export function nativePreviewSpecForBlock(
  block: ShellBlock,
  width: number,
  height: number,
): EditorPreviewItemRequest | null {
  if (block.kind === "sensors") {
    if (block.whenVisible === "start-menu") {
      return {
        id: block.id,
        kind: "start-sidebar",
        sidebarKind: "sensors",
        width,
        height,
        settings: block.settings,
      };
    }
    return {
      id: block.id,
      kind: "bar-sensors",
      width,
      height,
      settings: block.settings,
    };
  }
  if (block.kind === "phone") {
    return {
      id: block.id,
      kind: "start-sidebar",
      sidebarKind: "phone",
      width,
      height,
      settings: block.settings,
    };
  }
  if (block.kind === "calendar") {
    return {
      id: block.id,
      kind: "start-sidebar",
      sidebarKind: "calendar",
      width,
      height,
      settings: block.settings,
    };
  }
  if (block.kind === "weather" && (block.whenVisible === "start-menu" || height >= 120)) {
    return {
      id: block.id,
      kind: "start-sidebar",
      sidebarKind: "weather",
      width,
      height,
      settings: block.settings,
    };
  }
  return null;
}

export function buildEditorNativePreviewRequest(params: {
  dock: DockPrefs;
  startMenu: StartMenuPrefs;
  layout: ShellLayout;
  features: Partial<Record<FeatureId, boolean>>;
  scale: number;
  showStartMenu: boolean;
  visibleStandalone: ShellBlock[];
  rects: Record<string, ShellRect>;
  resize: { target: string; curW: number; curH: number } | null;
}): EditorPreviewRequest {
  const {
    dock,
    startMenu,
    layout,
    features,
    scale,
    showStartMenu,
    visibleStandalone,
    rects,
    resize,
  } = params;

  const synced = syncLegacyFromShellLayout(layout, dock, startMenu);
  const items: EditorPreviewItemRequest[] = [
    { id: "apps", kind: "bar-apps" },
    { id: "tools", kind: "bar-tools" },
  ];

  if (showStartMenu) {
    const smW = resize?.target === "start-menu" ? resize.curW : synced.startMenu.width;
    const smH = resize?.target === "start-menu" ? resize.curH : synced.startMenu.height;
    items.push({
      id: "start-menu",
      kind: "start-main",
      width: smW,
      height: smH,
    });
  }

  for (const block of visibleStandalone) {
    if (block.placement.mode !== "standalone") continue;
    const baseRect = rects[block.id];
    const w =
      resize?.target === block.id
        ? resize.curW
        : Math.round(baseRect?.w ?? block.placement.width);
    const h =
      resize?.target === block.id
        ? resize.curH
        : Math.round(baseRect?.h ?? block.placement.height);
    const spec = nativePreviewSpecForBlock(block, w, h);
    if (spec) {
      items.push(spec);
    }
  }

  return {
    dock: synced.dock,
    startMenu: synced.startMenu,
    shellLayout: layout,
    features,
    scale: Number.isFinite(scale) && scale >= 0.5 ? scale : 1,
    startOpen: showStartMenu,
    items,
  };
}

/**
 * Стабильный ключ визуальных параметров запроса.
 * Игнорирует x/y-координаты перетаскивания, чтобы драг по сцене не дёргал IPC.
 */
export function nativePreviewRequestKey(
  req: EditorPreviewRequest,
  sourcesVersion: number,
): string {
  const toolbarVisualBlocks = (req.shellLayout?.blocks ?? [])
    .filter((b) => b.whenVisible === "toolbar")
    .map((b) => ({
      id: b.id,
      kind: b.kind,
      enabled: b.enabled,
      mode: b.placement.mode,
      container: b.placement.mode === "inline" ? b.placement.container : null,
      order: b.placement.mode === "inline" ? b.placement.order : null,
      settings: b.settings,
    }));

  return JSON.stringify({
    v: sourcesVersion,
    scale: req.scale,
    startOpen: req.startOpen,
    dock: req.dock,
    startMenu: req.startMenu,
    features: req.features ?? {},
    toolbarVisualBlocks,
    items: req.items,
  });
}

export function resolveInlineBlockIdForHit(
  layout: ShellLayout,
  container: ShellInlineContainer,
  kind: ShellBlockKind,
): string | null {
  const inline = inlineBlocksFor(layout, container, { showAll: true });
  return inline.find((b) => b.kind === kind)?.id ?? null;
}

export function nativeStartMenuRadius(startMenu: StartMenuPrefs): number {
  return Math.max(10, Math.min(26, startMenu.radius));
}

export function nativeSidebarRadius(startMenu: StartMenuPrefs): number {
  return Math.max(10, Math.min(20, startMenu.radius));
}

export function nativeBarRadius(dock: DockPrefs, height?: number): number {
  if (dock.style === "notch") {
    return Math.max(8, Math.min(18, dock.radius));
  }
  const h = height ?? dock.height;
  return Math.max(6, Math.min(h / 2, dock.radius));
}
