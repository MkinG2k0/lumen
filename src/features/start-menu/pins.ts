import type {
  StartMenuApp,
  StartMenuCatalogSnapshot,
  StartMenuPin,
  StartMenuRecent,
} from "@shared/model/types";
import { ALL_APPS_FLAT, APP_CATEGORIES, PINNED_ITEMS, RECOMMENDED_ITEMS } from "./mock-data";

export type StartMenuCategoryGroup = {
  id: string;
  name: string;
  items: StartMenuApp[];
};

const CATEGORY_ORDER: readonly { id: string; name: string }[] = [
  { id: "dev", name: "Разработка" },
  { id: "internet", name: "Интернет" },
  { id: "social", name: "Социальные сети" },
  { id: "productivity", name: "Производительность" },
  { id: "creative", name: "Творчество" },
  { id: "media", name: "Медиа" },
  { id: "games", name: "Игры" },
  { id: "utilities", name: "Утилиты" },
  { id: "system", name: "Система" },
  { id: "other", name: "Другое" },
];

function makeFolderId(pins: readonly StartMenuPin[]): string {
  const used = new Set(pins.filter((p) => p.kind === "folder").map((p) => p.id));
  let idx = 1;
  while (used.has(`folder-${idx}`)) idx += 1;
  return `folder-${idx}-${Date.now().toString(36)}`;
}

function normalizePins(pins: readonly StartMenuPin[]): StartMenuPin[] {
  const seen = new Set<string>();
  const out: StartMenuPin[] = [];
  for (const pin of pins) {
    if (!pin || typeof pin !== "object") continue;
    if (pin.kind === "app") {
      if (!pin.appId || seen.has(pin.appId)) continue;
      seen.add(pin.appId);
      out.push({ kind: "app", appId: pin.appId });
      continue;
    }
    const appIds: string[] = [];
    for (const id of pin.appIds) {
      if (!id || seen.has(id)) continue;
      seen.add(id);
      appIds.push(id);
    }
    if (appIds.length === 0) continue;
    const cleanName = pin.name.trim().slice(0, 40) || "Папка";
    out.push({ kind: "folder", id: pin.id, name: cleanName, appIds });
  }
  return out;
}

export function isAppPinned(pins: readonly StartMenuPin[], appId: string): boolean {
  return pins.some((pin) =>
    pin.kind === "app" ? pin.appId === appId : pin.appIds.includes(appId),
  );
}

export function pinApp(pins: readonly StartMenuPin[], appId: string): StartMenuPin[] {
  if (!appId || isAppPinned(pins, appId)) return [...pins];
  return [...pins, { kind: "app", appId }];
}

export function unpinApp(pins: readonly StartMenuPin[], appId: string): StartMenuPin[] {
  const next: StartMenuPin[] = [];
  for (const pin of pins) {
    if (!pin || typeof pin !== "object") continue;
    if (pin.kind === "app") {
      if (pin.appId !== appId) next.push(pin);
      continue;
    }
    const filtered = pin.appIds.filter((id) => id !== appId);
    if (filtered.length > 0) {
      next.push({ ...pin, appIds: filtered });
    }
  }
  return next;
}

export function movePin(
  pins: readonly StartMenuPin[],
  fromIndex: number,
  toIndex: number,
): StartMenuPin[] {
  if (
    fromIndex < 0 ||
    toIndex < 0 ||
    fromIndex >= pins.length ||
    toIndex >= pins.length ||
    fromIndex === toIndex
  ) {
    return [...pins];
  }
  const next = [...pins];
  const [moved] = next.splice(fromIndex, 1);
  next.splice(toIndex, 0, moved);
  return next;
}

export function combineIntoFolder(
  pins: readonly StartMenuPin[],
  draggedIndex: number,
  targetIndex: number,
  defaultName = "Новая папка",
): StartMenuPin[] {
  if (
    draggedIndex < 0 ||
    targetIndex < 0 ||
    draggedIndex >= pins.length ||
    targetIndex >= pins.length ||
    draggedIndex === targetIndex
  ) {
    return [...pins];
  }
  const dragged = pins[draggedIndex];
  const target = pins[targetIndex];
  if (dragged.kind !== "app") return [...pins];

  const cleanName = defaultName.trim().slice(0, 40) || "Новая папка";
  const next = [...pins];
  if (target.kind === "folder") {
    if (!target.appIds.includes(dragged.appId)) {
      next[targetIndex] = { ...target, appIds: [...target.appIds, dragged.appId] };
    }
  } else {
    next[targetIndex] = {
      kind: "folder",
      id: makeFolderId(pins),
      name: cleanName,
      appIds: [target.appId, dragged.appId],
    };
  }
  next.splice(draggedIndex, 1);
  return normalizePins(next);
}

export function moveAppToFolder(
  pins: readonly StartMenuPin[],
  appId: string,
  folderId: string,
): StartMenuPin[] {
  const folder = pins.find((p) => p.kind === "folder" && p.id === folderId);
  if (!folder || folder.kind !== "folder") return [...pins];
  const stripped = unpinApp(pins, appId);
  return normalizePins(
    stripped.map((pin) =>
      pin.kind === "folder" && pin.id === folderId
        ? { ...pin, appIds: [...pin.appIds, appId] }
        : pin,
    ),
  );
}

export function createFolderWithApp(
  pins: readonly StartMenuPin[],
  appId: string,
  name = "Новая папка",
): StartMenuPin[] {
  if (!appId) return [...pins];
  const cleanName = name.trim().slice(0, 40) || "Новая папка";
  const idx = pins.findIndex((p) => p.kind === "app" && p.appId === appId);
  const folder: StartMenuPin = {
    kind: "folder",
    id: makeFolderId(pins),
    name: cleanName,
    appIds: [appId],
  };
  if (idx >= 0) {
    const next = [...pins];
    next[idx] = folder;
    return normalizePins(next);
  }
  return normalizePins([...unpinApp(pins, appId), folder]);
}

export function removeAppFromFolder(
  pins: readonly StartMenuPin[],
  folderId: string,
  appId: string,
): StartMenuPin[] {
  const folderIdx = pins.findIndex((p) => p.kind === "folder" && p.id === folderId);
  if (folderIdx < 0) return [...pins];
  const folder = pins[folderIdx];
  if (folder.kind !== "folder" || !folder.appIds.includes(appId)) return [...pins];

  const remaining = folder.appIds.filter((id) => id !== appId);
  const next = [...pins];
  if (remaining.length === 0) {
    next.splice(folderIdx, 1, { kind: "app", appId });
  } else {
    next[folderIdx] = { ...folder, appIds: remaining };
    next.splice(folderIdx + 1, 0, { kind: "app", appId });
  }
  return normalizePins(next);
}

export function renameFolder(
  pins: readonly StartMenuPin[],
  folderId: string,
  name: string,
): StartMenuPin[] {
  const clean = name.trim().slice(0, 40);
  if (!clean) return [...pins];
  return pins.map((pin) =>
    pin.kind === "folder" && pin.id === folderId ? { ...pin, name: clean } : pin,
  );
}

export function ungroupFolder(pins: readonly StartMenuPin[], folderId: string): StartMenuPin[] {
  const idx = pins.findIndex((p) => p.kind === "folder" && p.id === folderId);
  if (idx < 0) return [...pins];
  const folder = pins[idx];
  if (folder.kind !== "folder") return [...pins];
  const next = [...pins];
  next.splice(
    idx,
    1,
    ...folder.appIds.map((appId): StartMenuPin => ({ kind: "app", appId })),
  );
  return normalizePins(next);
}

export function deleteFolder(pins: readonly StartMenuPin[], folderId: string): StartMenuPin[] {
  return pins.filter((pin) => !(pin.kind === "folder" && pin.id === folderId));
}

export function groupAppsByCategory(apps: readonly StartMenuApp[]): StartMenuCategoryGroup[] {
  const buckets = new Map<string, StartMenuCategoryGroup>();
  for (const meta of CATEGORY_ORDER) {
    buckets.set(meta.id, { id: meta.id, name: meta.name, items: [] });
  }
  for (const app of apps) {
    const key = app.categoryId || "other";
    let group = buckets.get(key);
    if (!group) {
      group = { id: key, name: app.category || "Другое", items: [] };
      buckets.set(key, group);
    }
    group.items.push(app);
  }
  return Array.from(buckets.values()).filter((group) => group.items.length > 0);
}

export function mockCatalogSnapshot(): StartMenuCatalogSnapshot {
  const categoryByName = new Map<string, { id: string; name: string }>();
  for (const cat of APP_CATEGORIES) {
    for (const item of cat.items) {
      categoryByName.set(item.name.toLowerCase(), { id: cat.id, name: cat.name });
    }
  }

  const appMap = new Map<string, StartMenuApp>();
  const addMockApp = (id: string, name: string, icon: string, fallbackCat?: string) => {
    const cat = categoryByName.get(name.toLowerCase()) ?? {
      id: "other",
      name: fallbackCat ?? "Другое",
    };
    if (!appMap.has(id)) {
      appMap.set(id, {
        id,
        name,
        icon,
        categoryId: cat.id,
        category: cat.name,
        canRunAsAdmin: true,
        canOpenLocation: true,
      });
    }
  };

  const pins: StartMenuPin[] = [];
  for (const item of PINNED_ITEMS) {
    if (item.folderChildren && item.folderChildren.length > 0) {
      const childIds: string[] = [];
      for (const child of item.folderChildren) {
        addMockApp(child.id, child.name, child.icon, item.name);
        childIds.push(child.id);
      }
      pins.push({
        kind: "folder",
        id: item.id,
        name: item.name,
        appIds: childIds,
      });
    } else {
      addMockApp(item.id, item.name, item.icon);
      pins.push({ kind: "app", appId: item.id });
    }
  }

  for (const item of ALL_APPS_FLAT) {
    addMockApp(item.id, item.name, item.icon, item.category);
  }

  const apps = Array.from(appMap.values()).sort((a, b) => a.name.localeCompare(b.name, "ru"));
  const recent: StartMenuRecent[] = RECOMMENDED_ITEMS.map((item, idx) => ({
    id: item.id,
    name: item.name,
    detail: item.detail,
    icon: item.icon,
    kind: "file",
    timestamp: 1_700_000_000 - idx * 600,
  }));

  return {
    apps,
    pins,
    recent,
    userName: "Камал Муталимов",
    userAvatar: "",
    userAvatarColor: "#0078D4",
    loaded: true,
  };
}
