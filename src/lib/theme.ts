import { defaultUiTheme, isUiTheme, type UiTheme } from "../types";

const THEME_KEY = "lumen.theme";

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

export function applyTheme(theme: UiTheme) {
  document.documentElement.dataset.theme = theme;
}
