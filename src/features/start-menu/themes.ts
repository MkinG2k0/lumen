import { resolveDockThemeColors, resolveShellBg } from "@features/taskbar/themes";
import type { DockPrefs, DockThemeColors, StartMenuPrefs, StartMenuThemeId } from "@shared/model/types";

export const START_MENU_THEMES: readonly {
  id: StartMenuThemeId;
  label: string;
  hint: string;
  colors: DockThemeColors;
}[] = [
  {
    id: "glass",
    label: "Стекло",
    hint: "как на скрине",
    colors: { bg: "#141716", ink: "#f3f4f4", surface: "#232827", accent: "#d5ddd0" },
  },
  {
    id: "windows",
    label: "Windows",
    hint: "как на Windows 11",
    colors: { bg: "#202020", ink: "#f3f3f3", surface: "#323232", accent: "#c6c6c6" },
  },
  {
    id: "windows-light",
    label: "Светлая",
    hint: "светлый Windows 11",
    colors: { bg: "#f3f3f3", ink: "#1a1a1a", surface: "#e2e2e2", accent: "#0067c0" },
  },
  {
    id: "lumen",
    label: "Lumen",
    hint: "в стиле приложения",
    colors: { bg: "#101012", ink: "#f4f4f5", surface: "#242428", accent: "#d5ddd0" },
  },
  {
    id: "midnight",
    label: "Полночь",
    hint: "холодный синий",
    colors: { bg: "#0f172a", ink: "#e8eefc", surface: "#1e293b", accent: "#7aa2f7" },
  },
  {
    id: "amoled",
    label: "AMOLED",
    hint: "чистый чёрный",
    colors: { bg: "#000000", ink: "#ffffff", surface: "#121212", accent: "#ffffff" },
  },
] as const;

export type CustomStartMenuTheme = DockThemeColors & {
  id: string;
  name: string;
  opacity?: number;
};

const CUSTOM_START_MENU_THEMES_KEY = "lumen.startMenuCustomThemes";

export function isStartMenuThemeId(value: string): value is StartMenuThemeId {
  return START_MENU_THEMES.some((item) => item.id === value);
}

export function normalizeHex6(value: string): string | null {
  const trimmed = value.trim();
  if (/^#[0-9a-f]{3}$/i.test(trimmed)) {
    const h = trimmed.slice(1);
    return `#${h[0]}${h[0]}${h[1]}${h[1]}${h[2]}${h[2]}`.toLowerCase();
  }
  if (/^#[0-9a-f]{6}$/i.test(trimmed)) return trimmed.toLowerCase();
  return null;
}

export function sanitizeStartMenuThemeColors(
  colors: Partial<DockThemeColors> | null | undefined,
): DockThemeColors | null {
  if (!colors) return null;
  const bg = normalizeHex6(String(colors.bg ?? ""));
  const ink = normalizeHex6(String(colors.ink ?? ""));
  const surface = normalizeHex6(String(colors.surface ?? ""));
  const accent = normalizeHex6(String(colors.accent ?? ""));
  if (!bg || !ink || !surface || !accent) return null;
  return { bg, ink, surface, accent };
}

export function readStoredStartMenuThemes(): CustomStartMenuTheme[] {
  try {
    const raw = window.localStorage.getItem(CUSTOM_START_MENU_THEMES_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown[];
    if (!Array.isArray(parsed)) return [];
    const out: CustomStartMenuTheme[] = [];
    for (const item of parsed) {
      if (!item || typeof item !== "object") continue;
      const row = item as Record<string, unknown>;
      const id = typeof row.id === "string" ? row.id : "";
      const name = typeof row.name === "string" ? row.name.trim() : "";
      const colors = sanitizeStartMenuThemeColors({
        bg: String(row.bg ?? ""),
        ink: String(row.ink ?? ""),
        surface: String(row.surface ?? ""),
        accent: String(row.accent ?? ""),
      });
      if (!id.startsWith("sm-custom-") || !name || !colors) continue;
      const opacity =
        typeof row.opacity === "number" && Number.isFinite(row.opacity)
          ? Math.min(100, Math.max(30, Math.round(row.opacity)))
          : undefined;
      out.push(opacity !== undefined ? { id, name, ...colors, opacity } : { id, name, ...colors });
    }
    return out;
  } catch {
    return [];
  }
}

export function writeStoredStartMenuThemes(themes: CustomStartMenuTheme[]) {
  try {
    window.localStorage.setItem(CUSTOM_START_MENU_THEMES_KEY, JSON.stringify(themes));
  } catch {
    /* ignore */
  }
}

export function upsertStartMenuTheme(
  name: string,
  colors: DockThemeColors,
  id?: string,
  opacity?: number,
): CustomStartMenuTheme | null {
  const clean = sanitizeStartMenuThemeColors(colors);
  const label = name.trim();
  if (!clean || !label) return null;
  const cleanOpacity =
    typeof opacity === "number" && Number.isFinite(opacity)
      ? Math.min(100, Math.max(30, Math.round(opacity)))
      : undefined;
  const next: CustomStartMenuTheme = {
    id: id ?? `sm-custom-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
    name: label,
    ...clean,
    ...(cleanOpacity !== undefined ? { opacity: cleanOpacity } : {}),
  };
  const list = readStoredStartMenuThemes();
  const idx = list.findIndex((item) => item.id === next.id);
  const merged = idx >= 0 ? list.map((item, i) => (i === idx ? next : item)) : [...list, next];
  writeStoredStartMenuThemes(merged);
  return next;
}

export function deleteStartMenuTheme(id: string): CustomStartMenuTheme[] {
  const list = readStoredStartMenuThemes().filter((item) => item.id !== id);
  writeStoredStartMenuThemes(list);
  return list;
}

export function resolveStartMenuThemeColors(
  prefs: Pick<StartMenuPrefs, "theme" | "customTheme" | "syncDockTheme">,
  dock?: Pick<DockPrefs, "theme" | "customTheme"> | null,
): DockThemeColors {
  if (prefs.syncDockTheme && dock) {
    return resolveDockThemeColors(dock);
  }
  const custom = sanitizeStartMenuThemeColors(prefs.customTheme);
  if (custom) return custom;
  const preset = START_MENU_THEMES.find((item) => item.id === prefs.theme);
  return preset ? preset.colors : START_MENU_THEMES[0].colors;
}

type Rgb = { r: number; g: number; b: number };

function parseRgb(hex: string): Rgb {
  const clean = normalizeHex6(hex) ?? "#141716";
  const raw = clean.slice(1);
  return {
    r: Number.parseInt(raw.slice(0, 2), 16),
    g: Number.parseInt(raw.slice(2, 4), 16),
    b: Number.parseInt(raw.slice(4, 6), 16),
  };
}

function toHex(rgb: Rgb): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  const h = (v: number) => clamp(v).toString(16).padStart(2, "0");
  return `#${h(rgb.r)}${h(rgb.g)}${h(rgb.b)}`;
}

function mixHex(a: string, b: string, t: number): string {
  const c1 = parseRgb(a);
  const c2 = parseRgb(b);
  const w = Math.max(0, Math.min(1, t));
  return toHex({
    r: c1.r + (c2.r - c1.r) * w,
    g: c1.g + (c2.g - c1.g) * w,
    b: c1.b + (c2.b - c1.b) * w,
  });
}

function rgba(hex: string, alpha: number): string {
  const c = parseRgb(hex);
  return `rgba(${c.r}, ${c.g}, ${c.b}, ${alpha})`;
}

function relativeLuminance(hex: string): number {
  const c = parseRgb(hex);
  const chan = (v: number) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * chan(c.r) + 0.7152 * chan(c.g) + 0.0722 * chan(c.b);
}

export function deriveStartMenuThemeVars(
  prefs: Pick<
    StartMenuPrefs,
    "theme" | "customTheme" | "syncDockTheme" | "opacity" | "radius" | "iconSize" | "pinnedCols"
  >,
  dock?: Pick<DockPrefs, "theme" | "customTheme" | "opacity"> | null,
  avatarColor?: string | null,
): Record<string, string> {
  const { bg, ink, surface, accent } = resolveStartMenuThemeColors(prefs, dock);
  const light = relativeLuminance(bg) > 0.42;
  const bgRgb = parseRgb(bg);
  const effectiveOpacity = prefs.syncDockTheme && dock ? dock.opacity : prefs.opacity;
  const alpha = Math.max(0.3, Math.min(1, effectiveOpacity / 100));
  const shell = dock
    ? resolveShellBg(dock)
    : {
        bgRgb: `${bgRgb.r}, ${bgRgb.g}, ${bgRgb.b}`,
        alpha,
        shellBg: `rgba(${bgRgb.r}, ${bgRgb.g}, ${bgRgb.b}, ${alpha})`,
      };

  const pillBg = light ? rgba("#000000", 0.06) : rgba("#ffffff", 0.06);
  const darkPillBg = light ? rgba("#ffffff", 0.85) : rgba("#050707", 0.42);
  const catBg = light ? rgba("#ffffff", 0.65) : rgba(surface, 0.52);
  const popoverBase = light ? mixHex(bg, "#ffffff", 0.4) : mixHex(bg, surface, 0.36);
  const accentInk = relativeLuminance(accent) > 0.42 ? "#161616" : "#ffffff";
  const rawAvatar = String(avatarColor ?? "").trim();
  const avatarBg = /^#[0-9a-fA-F]{6}$/.test(rawAvatar) ? rawAvatar.toUpperCase() : "#0078D4";
  const avatarInk = relativeLuminance(avatarBg) > 0.42 ? "#161616" : "#ffffff";

  return {
    "--shell-bg": shell.shellBg,
    "--sm-bg-rgb": shell.bgRgb,
    "--sm-alpha": String(shell.alpha),
    "--sm-upper-bg": "transparent",
    "--sm-footer-bg": "transparent",
    "--sm-pill-bg": pillBg,
    "--sm-dark-pill-bg": darkPillBg,
    "--sm-cat-bg": catBg,
    "--sm-popover-bg": rgba(popoverBase, 0.96),
    "--sm-ink": ink,
    "--sm-muted": rgba(ink, light ? 0.72 : 0.78),
    "--sm-faint": rgba(ink, light ? 0.48 : 0.5),
    "--sm-border": rgba(ink, light ? 0.12 : 0.085),
    "--sm-border-soft": rgba(ink, light ? 0.08 : 0.055),
    "--sm-hover": rgba(ink, light ? 0.06 : 0.075),
    "--sm-active": rgba(ink, light ? 0.11 : 0.12),
    "--sm-surface": rgba(ink, light ? 0.045 : 0.05),
    "--sm-surface-strong": rgba(ink, light ? 0.14 : 0.16),
    "--sm-accent": accent,
    "--sm-accent-ink": accentInk,
    "--sm-radius": `${prefs.radius}px`,
    "--sm-inner-radius": `${Math.max(8, prefs.radius - 4)}px`,
    "--sm-icon": `${prefs.iconSize}px`,
    "--sm-icon-sm": `${Math.max(16, Math.min(36, Math.round(prefs.iconSize * 0.72)))}px`,
    "--sm-cat-card": `${prefs.iconSize * 2 + 52}px`,
    "--sm-cols": String(prefs.pinnedCols),
    "--sm-avatar-bg": avatarBg,
    "--sm-avatar-ink": avatarInk,
    "--sm-shadow": light
      ? "0 18px 48px rgba(0, 0, 0, 0.22), 0 2px 8px rgba(0, 0, 0, 0.08)"
      : "0 20px 56px rgba(0, 0, 0, 0.62), 0 2px 10px rgba(0, 0, 0, 0.34)",
  };
}
