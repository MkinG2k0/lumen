import catalog from "../../../features.json";
import type { FeatureId } from "@shared/model/types";

export type HotkeyActionId =
  | "panel.toggle"
  | "hub.open"
  | "clipboard.open"
  | "audio.open"
  | "audio.mic_mute"
  | "load.open"
  | "sensors.open"
  | "fans.open"
  | "rgb.open"
  | "ambilight.open"
  | "hud.open"
  | "hud.toggle"
  | "hud.cycle_scene"
  | "hud.reset_stats"
  | "devices.open"
  | "ups.open"
  | "climate.open"
  | "prayer.open"
  | "weather.open"
  | "phone.open"
  | "phone_panel.open"
  | "dispatcher.open"
  | "translate.open"
  | "translate.overlay"
  | "translate.copy"
  | "translate.repeat"
  | "translate.watch"
  | "dictation.hold"
  | "dictation.open"
  | "capture.open"
  | "capture.region"
  | "notes.open"
  | "obsidian.open"
  | "timer.open"
  | "units.open"
  | "chat.open"
  | "debug.open"
  | "zones.prev"
  | "zones.next"
  | "zones.cycle_prev"
  | "zones.cycle_next";

export type HotkeySlot = {
  id: HotkeyActionId;
  label: string;
};

export type Hotkeys = Partial<Record<HotkeyActionId, string>>;

export const DEFAULT_HOTKEYS: Record<HotkeyActionId, string> = {
  "panel.toggle": "alt+x",
  "hub.open": "",
  "clipboard.open": "alt+v",
  "audio.open": "alt+a",
  "audio.mic_mute": "",
  "load.open": "",
  "sensors.open": "",
  "fans.open": "",
  "rgb.open": "",
  "ambilight.open": "",
  "hud.open": "",
  "hud.toggle": "ctrl+shift+f10",
  "hud.cycle_scene": "ctrl+shift+f11",
  "hud.reset_stats": "ctrl+shift+f12",
  "devices.open": "",
  "ups.open": "",
  "climate.open": "",
  "prayer.open": "",
  "weather.open": "",
  "phone.open": "",
  "phone_panel.open": "",
  "dispatcher.open": "",
  "translate.open": "",
  "translate.overlay": "ctrl+shift+t",
  "translate.copy": "ctrl+shift+e",
  "translate.repeat": "ctrl+shift+y",
  "translate.watch": "ctrl+shift+w",
  "dictation.hold": "alt+space",
  "dictation.open": "",
  "capture.open": "",
  "capture.region": "printscreen",
  "notes.open": "",
  "obsidian.open": "",
  "timer.open": "",
  "units.open": "",
  "chat.open": "",
  "debug.open": "",
  "zones.prev": "super+arrowleft",
  "zones.next": "super+arrowright",
  "zones.cycle_prev": "super+pageup",
  "zones.cycle_next": "super+pagedown",
};

const SLOT_LABEL: Record<string, string> = {
  "clipboard.open": "Быстрый вызов (попап)",
  "audio.mic_mute": "Микрофон (вкл / выкл)",
  "translate.open": "Открыть перевод",
  "translate.overlay": "Область на экране",
  "translate.copy": "Копия OCR",
  "translate.repeat": "Повтор последней",
  "translate.watch": "Наблюдение",
  "dictation.hold": "Удерживать для диктовки",
  "dictation.open": "Открыть настройки диктовки",
  "capture.open": "Открыть историю",
  "capture.region": "Снимок области / окна",
  "hud.open": "Открыть конструктор",
  "hud.toggle": "Показать / скрыть оверлей",
  "hud.cycle_scene": "Переключить сцену",
  "hud.reset_stats": "Сбросить статистику FPS",
  "zones.prev": "Зона влево",
  "zones.next": "Зона вправо",
  "zones.cycle_prev": "Предыдущее окно (в зоне)",
  "zones.cycle_next": "Следующее окно (в зоне)",
};

const ACTION_LABELS: Record<HotkeyActionId, string> = {
  "panel.toggle": "Панель (скрыть/показать)",
  "hub.open": "Панель фич",
  "clipboard.open": "Буфер",
  "audio.open": "Аудио",
  "audio.mic_mute": "Аудио · микрофон",
  "load.open": "Нагрузка",
  "sensors.open": "Датчики",
  "fans.open": "Вентиляторы",
  "rgb.open": "Подсветка",
  "ambilight.open": "Амбилайт",
  "hud.open": "Оверлей",
  "hud.toggle": "Оверлей · показать / скрыть",
  "hud.cycle_scene": "Оверлей · следующая сцена",
  "hud.reset_stats": "Оверлей · сбросить FPS",
  "devices.open": "Устройства",
  "ups.open": "ИБП",
  "climate.open": "Климат",
  "prayer.open": "Время намаза",
  "weather.open": "Погода",
  "phone.open": "Телефон",
  "phone_panel.open": "Экран телефона",
  "dispatcher.open": "Диспетчер",
  "translate.open": "Перевод",
  "translate.overlay": "Перевод · область",
  "translate.copy": "Перевод · OCR",
  "translate.repeat": "Перевод · повтор",
  "translate.watch": "Перевод · наблюдение",
  "dictation.hold": "Диктовка · удерживать для записи",
  "dictation.open": "Диктовка · настройки",
  "capture.open": "Снимок",
  "capture.region": "Снимок · область / окно",
  "notes.open": "Заметки",
  "obsidian.open": "Obsidian",
  "timer.open": "Таймер",
  "units.open": "Единицы",
  "chat.open": "Чат",
  "debug.open": "Debug",
  "zones.prev": "Зоны · влево",
  "zones.next": "Зоны · вправо",
  "zones.cycle_prev": "Зоны · предыдущее окно",
  "zones.cycle_next": "Зоны · следующее окно",
};

export function featureHotkeys(id: FeatureId): HotkeySlot[] {
  const entry = catalog.find((row) => row.id === id);
  if (!entry) return [];
  return entry.hotkeys.map((hotkey) => ({
    id: hotkey.id as HotkeyActionId,
    label:
      SLOT_LABEL[hotkey.id] ??
      (hotkey.kind === "popup" ? "Быстрый вызов (попап)" : "Быстрый вызов"),
  }));
}

export function actionLabel(id: HotkeyActionId): string {
  return ACTION_LABELS[id] ?? id;
}

export function resolveHotkey(hotkeys: Hotkeys | null | undefined, id: HotkeyActionId): string {
  if (hotkeys && Object.prototype.hasOwnProperty.call(hotkeys, id)) {
    return normalizeHotkey(hotkeys[id] ?? "");
  }
  return DEFAULT_HOTKEYS[id] ?? "";
}

export function normalizeHotkey(raw: string): string {
  const parts = raw
    .trim()
    .toLowerCase()
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean);
  if (parts.length === 0) return "";

  const mods = new Set<string>();
  let key = "";
  for (const part of parts) {
    if (part === "control" || part === "ctrl") mods.add("ctrl");
    else if (part === "option" || part === "alt") mods.add("alt");
    else if (part === "shift") mods.add("shift");
    else if (
      part === "command" ||
      part === "cmd" ||
      part === "super" ||
      part === "meta" ||
      part === "win"
    ) {
      mods.add("super");
    } else if (!key) {
      const stripped = part.replace(/^key/, "");
      key =
        stripped === "pgup"
          ? "pageup"
          : stripped === "pgdn"
            ? "pagedown"
            : stripped === "prtsc" ||
                stripped === "prtscr" ||
                stripped === "prntscrn" ||
                stripped === "snapshot" ||
                stripped === "printscreen"
              ? "printscreen"
              : stripped;
    }
  }
  if (!key) return "";

  const ordered: string[] = [];
  if (mods.has("ctrl")) ordered.push("ctrl");
  if (mods.has("alt")) ordered.push("alt");
  if (mods.has("shift")) ordered.push("shift");
  if (mods.has("super")) ordered.push("super");
  ordered.push(key);
  return ordered.join("+");
}

export function formatHotkey(raw: string): string {
  const value = normalizeHotkey(raw);
  if (!value) return "";
  return value
    .split("+")
    .map((part) => {
      if (part === "ctrl") return "Ctrl";
      if (part === "alt") return "Alt";
      if (part === "shift") return "Shift";
      if (part === "super") return "Win";
      if (part === "arrowleft") return "←";
      if (part === "arrowright") return "→";
      if (part === "arrowup") return "↑";
      if (part === "arrowdown") return "↓";
      if (part === "pageup") return "PgUp";
      if (part === "pagedown") return "PgDn";
      if (part === "printscreen") return "PrtScr";
      if (part.length === 1) return part.toUpperCase();
      return part.charAt(0).toUpperCase() + part.slice(1);
    })
    .join("+");
}

export function hotkeyFromKeyboardEvent(event: KeyboardEvent): string | null {
  const key = event.key;
  if (!key || key === "Shift" || key === "Control" || key === "Alt" || key === "Meta") {
    return null;
  }

  const mods: string[] = [];
  if (event.ctrlKey) mods.push("ctrl");
  if (event.altKey) mods.push("alt");
  if (event.shiftKey) mods.push("shift");
  if (event.metaKey) mods.push("super");

  let token = "";
  if (event.code.startsWith("Key") && event.code.length === 4) {
    token = event.code.slice(3).toLowerCase();
  } else if (event.code.startsWith("Digit")) {
    token = event.code.slice(5);
  } else if (event.code.startsWith("Numpad")) {
    token = event.code.toLowerCase();
  } else if (/^F\d{1,2}$/i.test(event.code)) {
    token = event.code.toLowerCase();
  } else {
    const map: Record<string, string> = {
      Space: "space",
      Enter: "enter",
      Escape: "escape",
      Tab: "tab",
      Backspace: "backspace",
      Minus: "-",
      Equal: "=",
      BracketLeft: "[",
      BracketRight: "]",
      Semicolon: ";",
      Quote: "'",
      Backquote: "`",
      Backslash: "\\",
      Comma: ",",
      Period: ".",
      Slash: "/",
      ArrowUp: "arrowup",
      ArrowDown: "arrowdown",
      ArrowLeft: "arrowleft",
      ArrowRight: "arrowright",
      PageUp: "pageup",
      PageDown: "pagedown",
      PrintScreen: "printscreen",
      Home: "home",
      End: "end",
    };
    token = map[event.code] ?? (event.key === "PrintScreen" ? "printscreen" : "");
  }

  if (!token) return null;
  if (mods.length === 0 && token !== "printscreen" && !/^f\d{1,2}$/i.test(token)) return null;

  return normalizeHotkey([...mods, token].join("+"));
}

export function findHotkeyConflict(
  hotkeys: Hotkeys,
  action: HotkeyActionId,
  value: string,
): HotkeyActionId | null {
  const normalized = normalizeHotkey(value);
  if (!normalized) return null;

  for (const id of Object.keys(DEFAULT_HOTKEYS) as HotkeyActionId[]) {
    if (id === action) continue;
    if (resolveHotkey(hotkeys, id) === normalized) return id;
  }
  return null;
}

export function translateHotkeyHint(hotkeys: Hotkeys): string {
  const parts = [
    ["translate.overlay", "область"],
    ["translate.copy", "копия OCR"],
    ["translate.repeat", "повтор"],
    ["translate.watch", "наблюдение"],
  ] as const;
  return parts
    .map(([id, label]) => {
      const value = resolveHotkey(hotkeys, id);
      return value ? `${formatHotkey(value)} ${label}` : null;
    })
    .filter(Boolean)
    .join(" · ");
}

export function featureLabel(id: FeatureId): string {
  return catalog.find((item) => item.id === id)?.label ?? id;
}
