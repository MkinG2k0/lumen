import { isMode, type Features, type Mode } from "@shared/model/types";
import { modeAllowed } from "./catalog";

const ORDER_KEY = "lumen.navOrder";
const PINNED_END: Mode[] = ["settings"];

export const NAV: { id: Mode; label: string }[] = [
  { id: "chat", label: "Чат" },
  { id: "clipboard", label: "Буфер" },
  { id: "load", label: "Нагрузка" },
  { id: "devices", label: "Устройства" },
  { id: "ups", label: "ИБП" },
  { id: "climate", label: "Климат" },
  { id: "phone", label: "Телефон" },
  { id: "audio", label: "Аудио" },
  { id: "dispatcher", label: "Диспетчер" },
  { id: "translate", label: "Перевод" },
  { id: "capture", label: "Снимок" },
  { id: "notes", label: "Заметки" },
  { id: "obsidian", label: "Obsidian" },
  { id: "tools", label: "Ещё" },
  { id: "cursor", label: "Cursor" },
  { id: "debug", label: "Debug" },
  { id: "taskbar", label: "Тулбар" },
  { id: "panel", label: "Панель" },
  { id: "zones", label: "Зоны" },
  { id: "settings", label: "Настройки" },
];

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
): { id: Mode; label: string }[] {
  const rank = new Map(order.map((id, index) => [id, index]));
  const items = NAV.filter((item) => modeAllowed(item.id, features) && !PINNED_END.includes(item.id));
  items.sort((left, right) => (rank.get(left.id) ?? 1000) - (rank.get(right.id) ?? 1000));
  const pinned = NAV.filter((item) => PINNED_END.includes(item.id) && modeAllowed(item.id, features));
  return [...items, ...pinned];
}
