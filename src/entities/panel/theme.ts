import { isPanelFont, PALETTES } from "./catalog";
import type { PanelTheme } from "./types";

export function defaultTheme(): PanelTheme {
  const night = PALETTES[0];
  return { font: "consola", ink: night.ink, bg: night.bg, card: night.card, accent: night.accent };
}

export function hexOf(value: string, fallback: string) {
  const raw = value.trim().replace("#", "");
  if (/^[0-9a-fA-F]{6}$/.test(raw)) return raw.toUpperCase();
  return fallback;
}

export function cssHex(value: string) {
  return `#${hexOf(value, "000000")}`;
}

function channel(hex: string, index: number) {
  return Number.parseInt(hex.slice(index, index + 2), 16);
}

function mixHex(from: string, to: string, amount: number) {
  const mix = (index: number) =>
    Math.round(channel(from, index) + (channel(to, index) - channel(from, index)) * amount);
  return [0, 2, 4]
    .map((index) => mix(index).toString(16).padStart(2, "0"))
    .join("")
    .toUpperCase();
}

export function themeColors(theme: PanelTheme) {
  const ink = hexOf(theme.ink, "F4F4F5");
  const bg = hexOf(theme.bg, "09090B");
  const card = hexOf(theme.card, "101012");
  const accent = hexOf(theme.accent, "D5DDD0");
  return {
    ink: cssHex(ink),
    bg: cssHex(bg),
    card: cssHex(card),
    accent: cssHex(accent),
    muted: cssHex(mixHex(ink, bg, 0.38)),
    faint: cssHex(mixHex(ink, bg, 0.58)),
    line: cssHex(mixHex(bg, ink, 0.14)),
    raised: cssHex(mixHex(card, ink, 0.08)),
  };
}

export function themeVars(theme: PanelTheme): Record<string, string> {
  const colors = themeColors(theme);
  return {
    "--color-ink": colors.ink,
    "--color-void": colors.bg,
    "--color-panel": colors.card,
    "--color-muted": colors.muted,
    "--color-faint": colors.faint,
    "--color-line": colors.line,
    "--color-signal": colors.accent,
    "--color-raised": colors.raised,
  };
}

export function normalizeTheme(theme: Partial<PanelTheme> | undefined): PanelTheme {
  const base = defaultTheme();
  return {
    font: theme?.font && isPanelFont(theme.font) ? theme.font : base.font,
    ink: hexOf(theme?.ink ?? "", base.ink),
    bg: hexOf(theme?.bg ?? "", base.bg),
    card: hexOf(theme?.card ?? "", base.card),
    accent: hexOf(theme?.accent ?? "", base.accent),
  };
}
