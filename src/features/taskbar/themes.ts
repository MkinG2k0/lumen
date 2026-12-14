import type { DockPrefs, DockThemeColors, DockThemeId } from "@shared/model/types";

export const DOCK_THEMES: readonly {
  id: DockThemeId;
  label: string;
  hint: string;
  colors: DockThemeColors;
}[] = [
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

export type CustomDockTheme = DockThemeColors & {
  id: string;
  name: string;
  opacity?: number;
};

const CUSTOM_DOCK_THEMES_KEY = "lumen.dockCustomThemes";

export function isDockThemeId(value: string): value is DockThemeId {
  return DOCK_THEMES.some((item) => item.id === value);
}

export function isValidHex6(value: string): boolean {
  return /^#[0-9a-f]{6}$/i.test(value.trim());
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

export function sanitizeDockThemeColors(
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

export function readStoredDockThemes(): CustomDockTheme[] {
  try {
    const raw = window.localStorage.getItem(CUSTOM_DOCK_THEMES_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown[];
    if (!Array.isArray(parsed)) return [];
    const out: CustomDockTheme[] = [];
    for (const item of parsed) {
      if (!item || typeof item !== "object") continue;
      const row = item as Record<string, unknown>;
      const id = typeof row.id === "string" ? row.id : "";
      const name = typeof row.name === "string" ? row.name.trim() : "";
      const colors = sanitizeDockThemeColors({
        bg: String(row.bg ?? ""),
        ink: String(row.ink ?? ""),
        surface: String(row.surface ?? ""),
        accent: String(row.accent ?? ""),
      });
      if (!id.startsWith("dock-custom-") || !name || !colors) continue;
      const opacity =
        typeof row.opacity === "number" && Number.isFinite(row.opacity)
          ? Math.min(100, Math.max(0, Math.round(row.opacity)))
          : undefined;
      out.push(opacity !== undefined ? { id, name, ...colors, opacity } : { id, name, ...colors });
    }
    return out;
  } catch {
    return [];
  }
}

export function writeStoredDockThemes(themes: CustomDockTheme[]) {
  try {
    window.localStorage.setItem(CUSTOM_DOCK_THEMES_KEY, JSON.stringify(themes));
  } catch {
    /* ignore */
  }
}

export function upsertDockTheme(
  name: string,
  colors: DockThemeColors,
  id?: string,
  opacity?: number,
): CustomDockTheme | null {
  const clean = sanitizeDockThemeColors(colors);
  const label = name.trim();
  if (!clean || !label) return null;
  const cleanOpacity =
    typeof opacity === "number" && Number.isFinite(opacity)
      ? Math.min(100, Math.max(0, Math.round(opacity)))
      : undefined;
  const next: CustomDockTheme = {
    id: id ?? `dock-custom-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
    name: label,
    ...clean,
    ...(cleanOpacity !== undefined ? { opacity: cleanOpacity } : {}),
  };
  const list = readStoredDockThemes();
  const idx = list.findIndex((item) => item.id === next.id);
  const merged = idx >= 0 ? list.map((item, i) => (i === idx ? next : item)) : [...list, next];
  writeStoredDockThemes(merged);
  return next;
}

export function deleteDockTheme(id: string): CustomDockTheme[] {
  const list = readStoredDockThemes().filter((item) => item.id !== id);
  writeStoredDockThemes(list);
  return list;
}

export function resolveDockThemeColors(
  prefs: Pick<DockPrefs, "theme" | "customTheme">,
): DockThemeColors {
  const custom = sanitizeDockThemeColors(prefs.customTheme);
  if (custom) return custom;
  const preset = DOCK_THEMES.find((item) => item.id === prefs.theme);
  return preset ? preset.colors : DOCK_THEMES[0].colors;
}

type Rgb = { r: number; g: number; b: number };

function parseRgb(hex: string): Rgb {
  const clean = normalizeHex6(hex) ?? "#202020";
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

export function resolveShellBg(
  prefs: Pick<DockPrefs, "theme" | "customTheme"> & Partial<Pick<DockPrefs, "opacity">>,
): { bgRgb: string; alpha: number; shellBg: string } {
  const { bg } = resolveDockThemeColors(prefs);
  const c = parseRgb(bg);
  const rawOpacity =
    typeof prefs.opacity === "number" && Number.isFinite(prefs.opacity) ? prefs.opacity : 92;
  const alpha = Math.max(0, Math.min(1, rawOpacity / 100));
  const bgRgb = `${c.r}, ${c.g}, ${c.b}`;
  return {
    bgRgb,
    alpha,
    shellBg: `rgba(${bgRgb}, ${alpha})`,
  };
}

export function deriveDockThemeVars(
  prefs: Pick<DockPrefs, "theme" | "customTheme"> & Partial<Pick<DockPrefs, "opacity">>,
): Record<string, string> {
  const { bg, ink, surface, accent } = resolveDockThemeColors(prefs);
  const light = relativeLuminance(bg) > 0.42;
  const shell = resolveShellBg(prefs);

  const footerBase = light ? mixHex(bg, surface, 0.45) : mixHex(bg, "#000000", 0.28);
  const tileHover = light ? mixHex(surface, "#000000", 0.06) : mixHex(surface, "#ffffff", 0.08);
  const accentHover = light ? mixHex(accent, "#ffffff", 0.1) : mixHex(accent, "#ffffff", 0.14);
  const accentInk = relativeLuminance(accent) > 0.42 ? "#161616" : "#ffffff";

  return {
    "--shell-bg": shell.shellBg,
    "--dock-bg-rgb": shell.bgRgb,
    "--dock-alpha": String(shell.alpha),
    "--dock-flyout-bg": shell.shellBg,
    "--dock-footer-bg": rgba(footerBase, 0.96),
    "--dock-ink": ink,
    "--dock-muted": rgba(ink, light ? 0.72 : 0.78),
    "--dock-faint": rgba(ink, light ? 0.48 : 0.5),
    "--dock-border": rgba(ink, light ? 0.12 : 0.1),
    "--dock-sep": rgba(ink, light ? 0.12 : 0.12),
    "--dock-hover": rgba(ink, light ? 0.06 : 0.08),
    "--dock-active-bg": rgba(ink, light ? 0.1 : 0.11),
    "--dock-press-bg": rgba(ink, light ? 0.04 : 0.05),
    "--dock-tile": surface,
    "--dock-tile-hover": tileHover,
    "--dock-tile-border": rgba(ink, light ? 0.09 : 0.08),
    "--dock-accent": accent,
    "--dock-accent-hover": accentHover,
    "--dock-accent-ink": accentInk,
    "--dock-dot-idle": rgba(ink, light ? 0.42 : 0.46),
    "--dock-shadow": light
      ? "0 8px 28px rgba(0, 0, 0, 0.18), 0 1px 4px rgba(0, 0, 0, 0.08)"
      : "0 10px 32px rgba(0, 0, 0, 0.55), 0 2px 6px rgba(0, 0, 0, 0.32)",
  };
}
