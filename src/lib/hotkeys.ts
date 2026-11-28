import { FEATURES, type FeatureId } from "../types";

export type HotkeyActionId =
  | "panel.toggle"
  | "clipboard.open"
  | "load.open"
  | "devices.open"
  | "dispatcher.open"
  | "translate.open"
  | "translate.overlay"
  | "translate.copy"
  | "translate.repeat"
  | "translate.watch"
  | "capture.open"
  | "notes.open"
  | "obsidian.open"
  | "timer.open"
  | "dropper.open"
  | "units.open"
  | "cursor.open"
  | "chat.open"
  | "debug.open";

export type HotkeySlot = {
  id: HotkeyActionId;
  label: string;
};

export type Hotkeys = Partial<Record<HotkeyActionId, string>>;

export const DEFAULT_HOTKEYS: Record<HotkeyActionId, string> = {
  "panel.toggle": "alt+x",
  "clipboard.open": "alt+v",
  "load.open": "",
  "devices.open": "",
  "dispatcher.open": "",
  "translate.open": "",
  "translate.overlay": "ctrl+shift+t",
  "translate.copy": "ctrl+shift+e",
  "translate.repeat": "ctrl+shift+y",
  "translate.watch": "ctrl+shift+w",
  "capture.open": "",
  "notes.open": "",
  "obsidian.open": "",
  "timer.open": "",
  "dropper.open": "",
  "units.open": "",
  "cursor.open": "",
  "chat.open": "",
  "debug.open": "",
};

const FEATURE_SLOTS: Record<FeatureId, HotkeySlot[]> = {
  clipboard: [{ id: "clipboard.open", label: "Быстрый вызов (попап)" }],
  load: [{ id: "load.open", label: "Быстрый вызов" }],
  devices: [{ id: "devices.open", label: "Быстрый вызов" }],
  dispatcher: [{ id: "dispatcher.open", label: "Быстрый вызов" }],
  translate: [
    { id: "translate.open", label: "Открыть перевод" },
    { id: "translate.overlay", label: "Область на экране" },
    { id: "translate.copy", label: "Копия OCR" },
    { id: "translate.repeat", label: "Повтор последней" },
    { id: "translate.watch", label: "Наблюдение" },
  ],
  capture: [{ id: "capture.open", label: "Быстрый вызов" }],
  notes: [{ id: "notes.open", label: "Быстрый вызов" }],
  obsidian: [{ id: "obsidian.open", label: "Быстрый вызов" }],
  timer: [{ id: "timer.open", label: "Быстрый вызов" }],
  dropper: [{ id: "dropper.open", label: "Быстрый вызов" }],
  units: [{ id: "units.open", label: "Быстрый вызов" }],
  cursor: [{ id: "cursor.open", label: "Быстрый вызов" }],
  chat: [{ id: "chat.open", label: "Быстрый вызов" }],
  debug: [{ id: "debug.open", label: "Быстрый вызов" }],
  taskbar: [],
};

const ACTION_LABELS: Record<HotkeyActionId, string> = {
  "panel.toggle": "Панель (скрыть/показать)",
  "clipboard.open": "Буфер",
  "load.open": "Нагрузка",
  "devices.open": "Устройства",
  "dispatcher.open": "Диспетчер",
  "translate.open": "Перевод",
  "translate.overlay": "Перевод · область",
  "translate.copy": "Перевод · OCR",
  "translate.repeat": "Перевод · повтор",
  "translate.watch": "Перевод · наблюдение",
  "capture.open": "Снимок",
  "notes.open": "Заметки",
  "obsidian.open": "Obsidian",
  "timer.open": "Таймер",
  "dropper.open": "Пипетка",
  "units.open": "Единицы",
  "cursor.open": "Cursor",
  "chat.open": "Чат",
  "debug.open": "Debug",
};

export function featureHotkeys(id: FeatureId): HotkeySlot[] {
  return FEATURE_SLOTS[id] ?? [];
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
    else if (part === "command" || part === "cmd" || part === "super" || part === "meta" || part === "win") {
      mods.add("super");
    } else if (!key) {
      key = part.replace(/^key/, "");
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
    };
    token = map[event.code] ?? "";
  }

  if (!token) return null;
  if (mods.length === 0 && !/^f\d{1,2}$/i.test(token)) return null;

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
  return FEATURES.find((item) => item.id === id)?.label ?? id;
}
