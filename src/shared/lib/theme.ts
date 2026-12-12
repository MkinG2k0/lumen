import { emit, listen } from "@tauri-apps/api/event";

import { defaultUiTheme, isUiTheme, type UiTheme } from "@shared/model/types";

const THEME_KEY = "lumen.theme";
const CUSTOM_THEMES_KEY = "lumen.customThemes";
const CUSTOM_ACTIVE_KEY = "lumen.customThemeActive";
export const THEME_SYNC_EVENT = "lumen-theme-sync";

const CUSTOM_VAR_KEYS = [
  "--color-panel",
  "--color-surface",
  "--color-ink",
  "--color-muted",
  "--color-faint",
  "--color-line",
  "--color-signal",
  "--color-signal-2",
  "--color-signal-3",
  "--color-signal-4",
  "--color-signal-5",
  "--color-mid",
  "--color-warn",
  "--color-raised",
  "--color-void",
  "--color-hover",
  "--color-hover-strong",
  "--color-sheen",
  "--color-glyph",
  "--color-glyph-edge",
  "--color-soft-btn",
  "--color-selection",
  "--color-meter",
  "--color-meter-fill",
] as const;

export type CustomThemeColors = {
  panel: string;
  ink: string;
  line: string;
  signal: string;
  signal2?: string;
  signal3?: string;
  signal4?: string;
  signal5?: string;
  mid?: string;
  warn?: string;
};

export type CustomTheme = CustomThemeColors & {
  id: string;
  name: string;
};

export const CUSTOM_THEME_STORAGE_KEY = CUSTOM_THEMES_KEY;
export const CUSTOM_THEME_ACTIVE_KEY = CUSTOM_ACTIVE_KEY;

export function readStoredTheme(): UiTheme {
  try {
    const raw = window.localStorage.getItem(THEME_KEY);
    if (raw && isUiTheme(raw)) return raw;
  } catch {
    /* ignore */
  }
  return defaultUiTheme();
}

export function writeStoredTheme(theme: UiTheme) {
  try {
    window.localStorage.setItem(THEME_KEY, theme);
  } catch {
    /* ignore */
  }
}

function readJson<T>(key: string, fallback: T): T {
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

function writeJson(key: string, value: unknown) {
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* ignore */
  }
}

function isHexColor(value: string): boolean {
  return /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i.test(value.trim());
}

function normalizeHex(hex: string): string {
  const t = hex.trim();
  if (/^#[0-9a-f]{3}$/i.test(t)) {
    const h = t.slice(1);
    return `#${h[0]}${h[0]}${h[1]}${h[1]}${h[2]}${h[2]}`.toLowerCase();
  }
  return t.toLowerCase();
}

type Rgb = { r: number; g: number; b: number };

function parseHex(hex: string): Rgb | null {
  if (!isHexColor(hex)) return null;
  const n = normalizeHex(hex).slice(1);
  return {
    r: Number.parseInt(n.slice(0, 2), 16),
    g: Number.parseInt(n.slice(2, 4), 16),
    b: Number.parseInt(n.slice(4, 6), 16),
  };
}

function toHex(rgb: Rgb): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  const h = (v: number) => clamp(v).toString(16).padStart(2, "0");
  return `#${h(rgb.r)}${h(rgb.g)}${h(rgb.b)}`;
}

function mixHex(a: string, b: string, t: number): string {
  const c1 = parseHex(a);
  const c2 = parseHex(b);
  if (!c1 || !c2) return a;
  const w = Math.max(0, Math.min(1, t));
  return toHex({
    r: c1.r + (c2.r - c1.r) * w,
    g: c1.g + (c2.g - c1.g) * w,
    b: c1.b + (c2.b - c1.b) * w,
  });
}

function relativeLuminance(hex: string): number {
  const c = parseHex(hex);
  if (!c) return 0;
  const channel = (v: number) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
}

function isLightPanel(panel: string): boolean {
  return relativeLuminance(panel) > 0.42;
}

function contrastRatio(a: string, b: string): number {
  const left = relativeLuminance(a);
  const right = relativeLuminance(b);
  const hi = Math.max(left, right);
  const lo = Math.min(left, right);
  return (hi + 0.05) / (lo + 0.05);
}

/** How far cards step from the page toward the line color, without losing the text. */
function lineStep(panel: string, line: string, ink: string): number {
  const apart = contrastRatio(panel, line) >= 1.55;
  let amount = apart ? 0.62 : 0.3;
  while (amount > 0.18 && contrastRatio(ink, mixHex(panel, line, amount)) < 4.5) {
    amount -= 0.08;
  }
  return amount;
}

function rgbaFromHex(hex: string, alpha: number): string {
  const c = parseHex(hex);
  if (!c) return `rgba(128,128,128,${alpha})`;
  return `rgba(${c.r},${c.g},${c.b},${alpha})`;
}

function sanitizeOptionalHex(value: unknown): string | undefined {
  if (typeof value !== "string") return undefined;
  const trimmed = value.trim();
  if (!trimmed || !isHexColor(trimmed)) return undefined;
  return normalizeHex(trimmed);
}

function sanitizeColors(colors: CustomThemeColors): CustomThemeColors | null {
  const panel = normalizeHex(colors.panel);
  const ink = normalizeHex(colors.ink);
  const line = normalizeHex(colors.line);
  const signal = normalizeHex(colors.signal);
  if (![panel, ink, line, signal].every(isHexColor)) return null;
  const signal2 = sanitizeOptionalHex(colors.signal2);
  const signal3 = sanitizeOptionalHex(colors.signal3);
  const signal4 = sanitizeOptionalHex(colors.signal4);
  const signal5 = sanitizeOptionalHex(colors.signal5);
  const mid = sanitizeOptionalHex(colors.mid);
  const warn = sanitizeOptionalHex(colors.warn);
  return {
    panel,
    ink,
    line,
    signal,
    ...(signal2 ? { signal2 } : {}),
    ...(signal3 ? { signal3 } : {}),
    ...(signal4 ? { signal4 } : {}),
    ...(signal5 ? { signal5 } : {}),
    ...(mid ? { mid } : {}),
    ...(warn ? { warn } : {}),
  };
}

export function deriveThemeVariables(colors: CustomThemeColors): Record<string, string> {
  const base = sanitizeColors(colors);
  if (!base) return {};
  const { panel, ink, line, signal } = base;
  const signal2 = base.signal2 ?? signal;
  const signal3 = base.signal3 ?? signal;
  const signal4 = base.signal4 ?? signal;
  const signal5 = base.signal5 ?? signal;
  const light = isLightPanel(panel);
  const mid = base.mid ?? (light ? "#ca8a04" : "#fbbf24");
  const warn = base.warn ?? (light ? "#dc2626" : "#f87171");
  const step = lineStep(panel, line, ink);
  const surface = mixHex(panel, line, step);
  const raised = mixHex(panel, line, step * 0.42);
  const voidColor = mixHex(panel, line, Math.min(0.88, step + 0.16));
  const muted = mixHex(ink, surface, light ? 0.38 : 0.42);
  const faint = mixHex(ink, surface, light ? 0.55 : 0.62);
  const glyph = mixHex(panel, line, Math.min(0.75, step * 0.8));
  const softBtn = mixHex(panel, line, step * 0.5);

  return {
    "--color-panel": panel,
    "--color-surface": surface,
    "--color-ink": ink,
    "--color-muted": muted,
    "--color-faint": faint,
    "--color-line": line,
    "--color-signal": signal,
    "--color-signal-2": signal2,
    "--color-signal-3": signal3,
    "--color-signal-4": signal4,
    "--color-signal-5": signal5,
    "--color-mid": mid,
    "--color-warn": warn,
    "--color-raised": raised,
    "--color-void": voidColor,
    "--color-hover": rgbaFromHex(signal, light ? 0.12 : 0.16),
    "--color-hover-strong": rgbaFromHex(signal, light ? 0.2 : 0.26),
    "--color-sheen": rgbaFromHex(ink, light ? 0.04 : 0.05),
    "--color-glyph": glyph,
    "--color-glyph-edge": line,
    "--color-soft-btn": softBtn,
    "--color-selection": rgbaFromHex(signal, light ? 0.28 : 0.36),
    "--color-meter": line,
    "--color-meter-fill": signal,
  };
}

export function clearCustomThemeOverride() {
  const root = document.documentElement;
  for (const key of CUSTOM_VAR_KEYS) {
    root.style.removeProperty(key);
  }
  root.style.removeProperty("color-scheme");
}

export function readStoredCustomThemes(): CustomTheme[] {
  const raw = readJson<unknown[]>(CUSTOM_THEMES_KEY, []);
  if (!Array.isArray(raw)) return [];
  const out: CustomTheme[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const row = item as Record<string, unknown>;
    const id = typeof row.id === "string" ? row.id : "";
    const name = typeof row.name === "string" ? row.name.trim() : "";
    const colors = sanitizeColors({
      panel: String(row.panel ?? ""),
      ink: String(row.ink ?? ""),
      line: String(row.line ?? ""),
      signal: String(row.signal ?? ""),
      signal2: typeof row.signal2 === "string" ? row.signal2 : undefined,
      signal3: typeof row.signal3 === "string" ? row.signal3 : undefined,
      signal4: typeof row.signal4 === "string" ? row.signal4 : undefined,
      signal5: typeof row.signal5 === "string" ? row.signal5 : undefined,
      mid: typeof row.mid === "string" ? row.mid : undefined,
      warn: typeof row.warn === "string" ? row.warn : undefined,
    });
    if (!id.startsWith("custom-") || !name || !colors) continue;
    out.push({ id, name, ...colors });
  }
  return out;
}

export function writeStoredCustomThemes(themes: CustomTheme[]) {
  writeJson(CUSTOM_THEMES_KEY, themes);
}

export function readActiveCustomId(): string | null {
  try {
    const raw = window.localStorage.getItem(CUSTOM_ACTIVE_KEY);
    if (!raw) return null;
    return raw.startsWith("custom-") ? raw : null;
  } catch {
    return null;
  }
}

export function writeActiveCustomId(id: string | null) {
  try {
    if (!id) window.localStorage.removeItem(CUSTOM_ACTIVE_KEY);
    else window.localStorage.setItem(CUSTOM_ACTIVE_KEY, id);
  } catch {
    /* ignore */
  }
}

export function createCustomThemeId(): string {
  const tail = Math.random().toString(36).slice(2, 8);
  return `custom-${Date.now().toString(36)}-${tail}`;
}

function applyCustomVariables(colors: CustomThemeColors, id: string) {
  const root = document.documentElement;
  const vars = deriveThemeVariables(colors);
  for (const [key, value] of Object.entries(vars)) {
    root.style.setProperty(key, value);
  }
  root.style.colorScheme = isLightPanel(colors.panel) ? "light" : "dark";
  root.dataset.theme = id;
}

export type ThemeSyncPayload =
  | { kind: "preset"; theme: UiTheme }
  | { kind: "custom"; theme: CustomTheme }
  | { kind: "preview"; colors: CustomThemeColors };

function isTauriDesktop(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function emitThemeSync(payload: ThemeSyncPayload) {
  if (!isTauriDesktop()) return;
  void emit(THEME_SYNC_EVENT, payload).catch(() => undefined);
}

export function previewCustomTheme(colors: CustomThemeColors) {
  const clean = sanitizeColors(colors);
  if (!clean) return;
  applyCustomVariables(clean, "custom-preview");
  emitThemeSync({ kind: "preview", colors: clean });
}

export function applyCustomTheme(theme: CustomTheme, broadcast = true) {
  const colors = sanitizeColors(theme);
  if (!colors) return;
  applyCustomVariables(colors, theme.id);
  writeActiveCustomId(theme.id);
  if (broadcast) {
    emitThemeSync({ kind: "custom", theme: { id: theme.id, name: theme.name, ...colors } });
  }
}

export function applyPresetTheme(theme: UiTheme, broadcast = true) {
  clearCustomThemeOverride();
  writeActiveCustomId(null);
  document.documentElement.dataset.theme = theme;
  if (broadcast) {
    writeStoredTheme(theme);
    emitThemeSync({ kind: "preset", theme });
  }
}

/** Preset apply from App — skips while a custom theme is active (see settings `applyPresetTheme`). */
export function applyTheme(theme: UiTheme) {
  if (readActiveCustomId()) return;
  clearCustomThemeOverride();
  document.documentElement.dataset.theme = theme;
}

export function restoreThemeOnStartup(broadcast = false) {
  const activeId = readActiveCustomId();
  if (activeId) {
    const found = readStoredCustomThemes().find((item) => item.id === activeId);
    if (found) {
      applyCustomTheme(found, broadcast);
      return;
    }
    writeActiveCustomId(null);
  }
  applyPresetTheme(readStoredTheme(), broadcast);
}

function applyThemeSyncPayload(payload: ThemeSyncPayload | null | undefined) {
  if (!payload || typeof payload !== "object") return;
  if (payload.kind === "preset" && isUiTheme(payload.theme)) {
    writeStoredTheme(payload.theme);
    applyPresetTheme(payload.theme, false);
  } else if (payload.kind === "custom" && payload.theme) {
    applyCustomTheme(payload.theme, false);
  } else if (payload.kind === "preview" && payload.colors) {
    const clean = sanitizeColors(payload.colors);
    if (clean) applyCustomVariables(clean, "custom-preview");
  }
}

/** Syncs preset, custom, and preview themes across secondary Tauri windows. */
export function subscribeThemeSync(): () => void {
  const onStorage = (event: StorageEvent) => {
    if (
      event.key !== null &&
      event.key !== THEME_KEY &&
      event.key !== CUSTOM_THEMES_KEY &&
      event.key !== CUSTOM_ACTIVE_KEY
    ) {
      return;
    }
    restoreThemeOnStartup(false);
  };
  window.addEventListener("storage", onStorage);

  let disposed = false;
  const stops: Array<() => void> = [];
  const keep = (unlisten: () => void) => {
    if (disposed) unlisten();
    else stops.push(unlisten);
  };

  if (isTauriDesktop()) {
    void listen<ThemeSyncPayload>(THEME_SYNC_EVENT, (event) => {
      applyThemeSyncPayload(event.payload);
    })
      .then(keep)
      .catch(() => undefined);

    void listen<string>("theme-changed", (event) => {
      if (typeof event.payload === "string" && isUiTheme(event.payload)) {
        writeStoredTheme(event.payload);
        applyTheme(event.payload);
      } else {
        restoreThemeOnStartup(false);
      }
    })
      .then(keep)
      .catch(() => undefined);
  }

  return () => {
    disposed = true;
    window.removeEventListener("storage", onStorage);
    for (const stop of stops) stop();
  };
}

export function upsertCustomTheme(
  name: string,
  colors: CustomThemeColors,
  id?: string,
): CustomTheme | null {
  const clean = sanitizeColors(colors);
  const label = name.trim();
  if (!clean || !label) return null;
  const next: CustomTheme = {
    id: id ?? createCustomThemeId(),
    name: label,
    ...clean,
  };
  const list = readStoredCustomThemes();
  const index = list.findIndex((item) => item.id === next.id);
  const merged = index >= 0 ? list.map((item, i) => (i === index ? next : item)) : [...list, next];
  writeStoredCustomThemes(merged);
  return next;
}

export function deleteCustomTheme(id: string): CustomTheme[] {
  const list = readStoredCustomThemes().filter((item) => item.id !== id);
  writeStoredCustomThemes(list);
  if (readActiveCustomId() === id) {
    writeActiveCustomId(null);
    clearCustomThemeOverride();
    applyPresetTheme(readStoredTheme(), true);
  }
  return list;
}
