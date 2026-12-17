export { DockBar } from "./bar";
export {
  SAMPLE_DOCK,
  clampDock,
  clampEdge,
  clampToolsPlace,
  defaultDock,
  dockFace,
  dockParts,
  dockPrefsKey,
  edgeIsSide,
  formatDockDate,
  formatDockTime,
  shortTitle,
  type DockApp,
  type DockEdge,
  type DockLive,
  type DockPart,
  type DockPrefs,
  type DockSnapshot,
  type DockThemeColors,
  type DockTray,
  type ToolsPlace,
} from "./model";
export {
  deriveDockThemeVars,
  DOCK_THEMES,
  readStoredDockThemes,
  writeStoredDockThemes,
} from "./themes";
export { DockFlyoutScreen } from "./flyout/screen";
export { DockEditorScreen } from "./editor/editor-window";
export { DockModuleScreen } from "./module-window";
export {
  appendDockLoadHistory,
  EMPTY_DOCK_LOAD_HISTORY,
  extractDockLoadSummary,
  type DockLoadHistory,
  type DockLoadMetric,
  type DockLoadMetricId,
} from "./sensors-summary";
export { StandaloneBlockView } from "./standalone-block";
export {
  ALL_LOAD_METRICS,
  SHELL_BLOCK_CATALOG,
  SHELL_BLOCK_KINDS,
  buildLegacyShellLayout,
  clampShellLayout,
  computeBaseShellRects,
  computeSnapAnchor,
  computeStartMenuBoundingBox,
  describeAnchor,
  inlineBlocksFor,
  resolveShellLayout,
  standaloneBlocksFor,
  syncLegacyFromShellLayout,
  type ShellRect,
  type SnapGuide,
} from "./shell-layout";
export { TaskbarView } from "./view";
export { DockScreen } from "./window";
