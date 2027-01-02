import { isMode, type FeatureId, type Features, type Mode } from "@shared/model/types";
import { CATALOG, modeAllowed } from "./catalog";

const ORDER_KEY = "lumen.navOrder";
const HIDDEN_KEY = "lumen.navHidden";
const HUB_HIDDEN_KEY = "lumen.hubHidden";
const HUB_HIDE_TOOLBAR_KEY = "lumen.hubHideToolbar";
const PINNED_END: Mode[] = ["settings"];

export const NAV: { id: Mode; label: string }[] = [
  { id: "hub", label: "Панель" },
  { id: "chat", label: "Чат" },
  { id: "clipboard", label: "Буфер" },
  { id: "load", label: "Нагрузка" },
  { id: "sensors", label: "Датчики" },
  { id: "fans", label: "Вентиляторы" },
  { id: "rgb", label: "Подсветка" },
  { id: "ambilight", label: "Амбилайт" },
  { id: "hud", label: "Оверлей" },
  { id: "devices", label: "Устройства" },
  { id: "ups", label: "ИБП" },
  { id: "climate", label: "Климат" },
  { id: "prayer", label: "Намаз" },
  { id: "weather", label: "Погода" },
  { id: "phone", label: "Телефон" },
  { id: "phone_panel", label: "Экран" },
  { id: "audio", label: "Аудио" },
  { id: "media", label: "Медиа" },
  { id: "dispatcher", label: "Диспетчер" },
  { id: "translate", label: "Перевод" },
  { id: "dictation", label: "Диктовка" },
  { id: "capture", label: "Снимок" },
  { id: "notes", label: "Заметки" },
  { id: "obsidian", label: "Obsidian" },
  { id: "tools", label: "Ещё" },
  { id: "debug", label: "Debug" },
  { id: "taskbar", label: "Тулбар" },
  { id: "panel", label: "Панель" },
  { id: "zones", label: "Зоны" },
  { id: "settings", label: "Настройки" },
];

const NAV_HIDEABLE = new Set<Mode>(
  NAV.map((item) => item.id).filter((id) => !PINNED_END.includes(id)),
);

export function isHideableNavMode(mode: string): mode is Mode {
  return isMode(mode) && NAV_HIDEABLE.has(mode);
}

export function sanitizeNavHidden(raw: unknown): Mode[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<Mode>();
  const out: Mode[] = [];
  for (const item of raw) {
    if (typeof item === "string" && isHideableNavMode(item) && !seen.has(item)) {
      seen.add(item);
      out.push(item);
    }
  }
  return out;
}

export function readNavHidden(): Mode[] {
  try {
    const raw = window.localStorage.getItem(HIDDEN_KEY);
    if (!raw) return [];
    return sanitizeNavHidden(JSON.parse(raw));
  } catch {
    return [];
  }
}

export function writeNavHidden(hidden: readonly Mode[]) {
  try {
    window.localStorage.setItem(HIDDEN_KEY, JSON.stringify(hidden));
  } catch {
    /* ignore */
  }
}

export function toggleNavHidden(hidden: readonly Mode[], id: Mode): Mode[] {
  if (!isHideableNavMode(id)) return [...hidden];
  return hidden.includes(id) ? hidden.filter((item) => item !== id) : [...hidden, id];
}

export function readHubHideToolbar(): boolean {
  try {
    return window.localStorage.getItem(HUB_HIDE_TOOLBAR_KEY) === "1";
  } catch {
    return false;
  }
}

export function writeHubHideToolbar(value: boolean) {
  try {
    window.localStorage.setItem(HUB_HIDE_TOOLBAR_KEY, value ? "1" : "0");
  } catch {
    /* ignore */
  }
}

const HUB_HIDEABLE = new Set<FeatureId>(
  CATALOG.map((entry) => entry.id).filter((id) => id !== "hub"),
);

export function isHideableHubFeature(id: string): id is FeatureId {
  return HUB_HIDEABLE.has(id as FeatureId);
}

export function sanitizeHubHidden(raw: unknown): FeatureId[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<FeatureId>();
  const out: FeatureId[] = [];
  for (const item of raw) {
    if (typeof item === "string" && isHideableHubFeature(item) && !seen.has(item)) {
      seen.add(item);
      out.push(item);
    }
  }
  return out;
}

export function readHubHidden(): FeatureId[] {
  try {
    const raw = window.localStorage.getItem(HUB_HIDDEN_KEY);
    if (!raw) return [];
    return sanitizeHubHidden(JSON.parse(raw));
  } catch {
    return [];
  }
}

export function writeHubHidden(hidden: readonly FeatureId[]) {
  try {
    window.localStorage.setItem(HUB_HIDDEN_KEY, JSON.stringify(hidden));
  } catch {
    /* ignore */
  }
}

export function toggleHubHidden(hidden: readonly FeatureId[], id: FeatureId): FeatureId[] {
  if (!isHideableHubFeature(id)) return [...hidden];
  return hidden.includes(id) ? hidden.filter((item) => item !== id) : [...hidden, id];
}

export function defaultNavOrder(): Mode[] {
  return NAV.map((item) => item.id).filter((id) => !PINNED_END.includes(id));
}

export function readNavOrder(): Mode[] {
  const base = defaultNavOrder();
  try {
    const raw = window.localStorage.getItem(ORDER_KEY);
    if (!raw) return base;
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return base;
    const picked = parsed.filter(
      (item): item is Mode => typeof item === "string" && isMode(item) && !PINNED_END.includes(item),
    );
    return [...picked, ...base.filter((id) => !picked.includes(id))];
  } catch {
    return base;
  }
}

export function writeNavOrder(order: Mode[]) {
  try {
    window.localStorage.setItem(ORDER_KEY, JSON.stringify(order));
  } catch {
    /* ignore */
  }
}

export function moveNav(order: Mode[], id: Mode, dir: -1 | 1, features: Features): Mode[] {
  const visible = order.filter((item) => modeAllowed(item, features));
  const index = visible.indexOf(id);
  const target = index + dir;
  const from = visible[index];
  const to = visible[target];
  if (index < 0 || !from || !to) return order;
  const swapped = [...visible];
  swapped[index] = to;
  swapped[target] = from;
  const pending = new Set(swapped);
  let cursor = 0;
  return order.map((item) => {
    if (!pending.has(item)) return item;
    const next = swapped[cursor];
    cursor += 1;
    return next ?? item;
  });
}

export function reorderNav(
  order: Mode[],
  nextVisible: readonly Mode[],
  features: Features,
): Mode[] {
  const visible = order.filter((item) => modeAllowed(item, features) && !PINNED_END.includes(item));
  const visibleSet = new Set(visible);
  const ordered: Mode[] = [];
  const used = new Set<Mode>();

  for (const id of nextVisible) {
    if (visibleSet.has(id) && !used.has(id)) {
      used.add(id);
      ordered.push(id);
    }
  }
  for (const id of visible) {
    if (!used.has(id)) {
      used.add(id);
      ordered.push(id);
    }
  }

  if (
    ordered.length === visible.length &&
    ordered.every((id, index) => id === visible[index])
  ) {
    return order;
  }

  let cursor = 0;
  return order.map((item) => {
    if (!visibleSet.has(item)) return item;
    const next = ordered[cursor];
    cursor += 1;
    return next ?? item;
  });
}

export function visibleNav(
  features: Features,
  order: Mode[] = defaultNavOrder(),
  hidden: readonly Mode[] = [],
): { id: Mode; label: string }[] {
  const rank = new Map(order.map((id, index) => [id, index]));
  const hiddenSet = new Set(hidden);
  const items = NAV.filter(
    (item) =>
      modeAllowed(item.id, features) &&
      !PINNED_END.includes(item.id) &&
      !hiddenSet.has(item.id),
  );
  items.sort((left, right) => (rank.get(left.id) ?? 1000) - (rank.get(right.id) ?? 1000));
  const pinned = NAV.filter((item) => PINNED_END.includes(item.id) && modeAllowed(item.id, features));
  return [...items, ...pinned];
}
