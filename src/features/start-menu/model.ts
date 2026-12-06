import type {
  DockThemeColors,
  StartMenuAlign,
  StartMenuAllView,
  StartMenuBoot,
  StartMenuEvent,
  StartMenuPrefs,
  StartMenuThemeId,
} from "@shared/model/types";
import { isStartMenuThemeId, sanitizeStartMenuThemeColors } from "./themes";

export type {
  DockThemeColors,
  StartMenuAlign,
  StartMenuAllView,
  StartMenuBoot,
  StartMenuEvent,
  StartMenuPrefs,
  StartMenuThemeId,
};

export function defaultStartMenu(): StartMenuPrefs {
  return {
    width: 680,
    height: 526,
    radius: 26,
    opacity: 88,
    blur: true,
    margin: 12,
    align: "center",
    pinnedCols: 6,
    collapsedRows: 3,
    iconSize: 38,
    allView: "categories",
    showRecommended: true,
    showViewSwitch: true,
    showAllSection: true,
    showSearch: false,
    profileName: "",
    avatarColor: "#D91B5C",
    quickDownloads: true,
    quickSettings: true,
    quickExplorer: false,
    quickDocuments: false,
    quickPictures: false,
    syncDockTheme: false,
    theme: "glass",
    customTheme: null,
  };
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function clampAlign(value: string | undefined): StartMenuAlign {
  return value === "start" ? "start" : "center";
}

export function clampAllView(value: string | undefined): StartMenuAllView {
  if (value === "grid" || value === "list") return value;
  return "categories";
}

export function clampStartMenu(value: Partial<StartMenuPrefs> | null | undefined): StartMenuPrefs {
  const next = { ...defaultStartMenu(), ...(value ?? {}) };
  next.width = clamp(Math.round(Number.isFinite(next.width) ? next.width : 680), 520, 960);
  next.height = clamp(Math.round(Number.isFinite(next.height) ? next.height : 526), 400, 820);
  next.radius = clamp(Math.round(Number.isFinite(next.radius) ? next.radius : 26), 0, 40);
  next.opacity = clamp(Math.round(Number.isFinite(next.opacity) ? next.opacity : 88), 30, 100);
  next.blur = Boolean(next.blur);
  next.margin = clamp(Math.round(Number.isFinite(next.margin) ? next.margin : 12), 0, 48);
  next.align = clampAlign(next.align);
  next.pinnedCols = clamp(Math.round(Number.isFinite(next.pinnedCols) ? next.pinnedCols : 6), 4, 8);
  next.collapsedRows = clamp(
    Math.round(Number.isFinite(next.collapsedRows) ? next.collapsedRows : 3),
    1,
    5,
  );
  next.iconSize = clamp(Math.round(Number.isFinite(next.iconSize) ? next.iconSize : 38), 26, 52);
  next.allView = clampAllView(next.allView);
  next.showRecommended = Boolean(next.showRecommended);
  next.showViewSwitch = Boolean(next.showViewSwitch);
  next.showAllSection = Boolean(next.showAllSection);
  next.showSearch = Boolean(next.showSearch);
  next.profileName = String(next.profileName ?? "").trim().slice(0, 64);
  next.avatarColor = /^#[0-9a-fA-F]{6}$/.test(String(next.avatarColor ?? "").trim())
    ? String(next.avatarColor).trim().toUpperCase()
    : "#D91B5C";
  next.quickDownloads = Boolean(next.quickDownloads);
  next.quickSettings = Boolean(next.quickSettings);
  next.quickExplorer = Boolean(next.quickExplorer);
  next.quickDocuments = Boolean(next.quickDocuments);
  next.quickPictures = Boolean(next.quickPictures);
  next.syncDockTheme = Boolean(next.syncDockTheme);
  next.theme = isStartMenuThemeId(next.theme) ? next.theme : "glass";
  next.customTheme = sanitizeStartMenuThemeColors(next.customTheme);
  return next;
}

export function startMenuPrefsKey(prefs: StartMenuPrefs): string {
  return (Object.keys(defaultStartMenu()) as (keyof StartMenuPrefs)[])
    .sort()
    .map((key) =>
      key === "customTheme"
        ? `${key}:${JSON.stringify(prefs[key] ?? null)}`
        : `${key}:${String(prefs[key])}`,
    )
    .join("|");
}
