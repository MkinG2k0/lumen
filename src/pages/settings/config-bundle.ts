import {
  readHubHideToolbar,
  readHubHidden,
  readNavHidden,
  readNavOrder,
  sanitizeHubHidden,
  sanitizeNavHidden,
  writeHubHideToolbar,
  writeHubHidden,
  writeNavHidden,
  writeNavOrder,
} from "@entities/feature";
import { readStoredStartMenuThemes, writeStoredStartMenuThemes } from "@features/start-menu";
import { readStoredDockThemes, writeStoredDockThemes } from "@features/taskbar";
import {
  readActiveCustomId,
  readStoredCustomThemes,
  restoreThemeOnStartup,
  writeActiveCustomId,
  writeStoredCustomThemes,
  writeStoredTheme,
  type CustomTheme,
} from "@shared/lib/theme";
import { isMode, isUiTheme, type ImportConfigResult, type Mode } from "@shared/model/types";

const HOTKEY_HINTS_KEY = "lumen.hotkeyHints";

export type FrontendConfigSnapshot = {
  navOrder: Mode[];
  navHidden: Mode[];
  hubHidden?: string[];
  hubHideToolbar?: boolean;
  customThemes: CustomTheme[];
  activeCustomTheme: string | null;
  customDockThemes: unknown[];
  customStartMenuThemes: unknown[];
  hotkeyHints: boolean | null;
};

export function collectFrontendConfig(): FrontendConfigSnapshot {
  let hotkeyHints: boolean | null = null;
  try {
    const raw = window.localStorage.getItem(HOTKEY_HINTS_KEY);
    if (raw === "1") hotkeyHints = true;
    else if (raw === "0") hotkeyHints = false;
  } catch {
    /* ignore */
  }
  return {
    navOrder: readNavOrder(),
    navHidden: readNavHidden(),
    hubHidden: readHubHidden(),
    hubHideToolbar: readHubHideToolbar(),
    customThemes: readStoredCustomThemes(),
    activeCustomTheme: readActiveCustomId(),
    customDockThemes: readStoredDockThemes(),
    customStartMenuThemes: readStoredStartMenuThemes(),
    hotkeyHints,
  };
}

export function applyImportedConfig(result: ImportConfigResult): void {
  const frontend = result.frontend;
  if (frontend && typeof frontend === "object") {
    if (Array.isArray(frontend.navOrder)) {
      const cleanOrder = frontend.navOrder.filter(
        (id): id is Mode => typeof id === "string" && isMode(id) && id !== "settings",
      );
      if (cleanOrder.length > 0) writeNavOrder(cleanOrder);
    }
    if (Array.isArray(frontend.navHidden)) {
      writeNavHidden(sanitizeNavHidden(frontend.navHidden));
    }
    if (Array.isArray(frontend.hubHidden)) {
      writeHubHidden(sanitizeHubHidden(frontend.hubHidden));
    }
    if (typeof frontend.hubHideToolbar === "boolean") {
      writeHubHideToolbar(frontend.hubHideToolbar);
    }
    if (Array.isArray(frontend.customThemes)) {
      writeStoredCustomThemes(frontend.customThemes as CustomTheme[]);
    }
    if (typeof frontend.activeCustomTheme === "string" || frontend.activeCustomTheme === null) {
      writeActiveCustomId(frontend.activeCustomTheme);
    }
    if (Array.isArray(frontend.customDockThemes)) {
      writeStoredDockThemes(frontend.customDockThemes as ReturnType<typeof readStoredDockThemes>);
    }
    if (Array.isArray(frontend.customStartMenuThemes)) {
      writeStoredStartMenuThemes(
        frontend.customStartMenuThemes as ReturnType<typeof readStoredStartMenuThemes>,
      );
    }
    if (typeof frontend.hotkeyHints === "boolean") {
      try {
        window.localStorage.setItem(HOTKEY_HINTS_KEY, frontend.hotkeyHints ? "1" : "0");
      } catch {
        /* ignore */
      }
    }
  }

  const theme = result.prefs.theme;
  if (typeof theme === "string" && isUiTheme(theme)) {
    writeStoredTheme(theme);
  }
  restoreThemeOnStartup(true);
}

export function previewConfigSummary(rawJson: string): {
  sections: string[];
  appVersion: string;
  exportedAt: number | null;
} {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson);
  } catch {
    throw new Error("Файл не является корректным JSON");
  }
  if (!parsed || typeof parsed !== "object") {
    throw new Error("Некорректная структура профиля");
  }
  const obj = parsed as Record<string, unknown>;
  if (obj.format !== "lumen-config") {
    throw new Error("Этот файл не является профилем настроек Lumen");
  }
  if (obj.version !== 1) {
    throw new Error(`Неподдерживаемая версия профиля: ${String(obj.version ?? "?")}`);
  }
  if (!obj.prefs || typeof obj.prefs !== "object") {
    throw new Error("В профиле отсутствует раздел настроек");
  }

  const sections: string[] = ["Настройки, темы и хоткеи"];
  if (obj.peripherals) sections.push("Устройства и мышь");
  if (obj.panelLayout) sections.push("Раскладка настольной панели");
  if (obj.panelProfiles) sections.push("Профили панели");
  if (obj.startMenuPins) sections.push("Закрепления «Пуск»");
  if (obj.frontend) sections.push("Темы и порядок вкладок");

  return {
    sections,
    appVersion: typeof obj.appVersion === "string" ? obj.appVersion : "",
    exportedAt: typeof obj.exportedAt === "number" ? obj.exportedAt : null,
  };
}
