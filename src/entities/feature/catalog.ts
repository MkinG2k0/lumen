import catalog from "../../../features.json";
import type {
  FeatureCategory,
  FeatureId,
  FeatureRuntime,
  FeatureTier,
  Features,
} from "@shared/model/types";

export type { FeatureCategory, FeatureId, FeatureRuntime, FeatureTier, Features };

export type HotkeyKind = "mode" | "popup" | "action";

export type FeatureEntry = {
  id: FeatureId;
  label: string;
  summary: string;
  category: FeatureCategory;
  tier: FeatureTier;
  runtime: FeatureRuntime;
  default: boolean;
  startupPriority?: number;
  mode: string;
  background: "none" | "poll";
  hotkeys: { id: string; kind: HotkeyKind }[];
  requires: FeatureId[];
  optionalRequires: FeatureId[];
  provides: string[];
  contributes: string[];
  requirements: string[];
  publicSettings: string[];
};

export const CATALOG = catalog as FeatureEntry[];

export const FEATURES = CATALOG.map((entry) => ({
  id: entry.id,
  label: entry.label,
}));

export const FEATURE_CATEGORY_LABELS: Record<FeatureCategory, string> = {
  system: "Система",
  workspace: "Рабочий стол",
  productivity: "Продуктивность",
  notes: "Заметки",
  ai: "ИИ",
  hardware: "Устройства",
  dev: "Разработка",
  wip: "В разработке",
};

export function isDevOnlyCategory(category: FeatureCategory): boolean {
  return category === "wip";
}

export function isFeatureVisible(
  entry: Pick<FeatureEntry, "category">,
  isDev: boolean = import.meta.env.DEV,
): boolean {
  return isDev || !isDevOnlyCategory(entry.category);
}

export function visibleCatalog(isDev: boolean = import.meta.env.DEV): FeatureEntry[] {
  return CATALOG.filter((entry) => isFeatureVisible(entry, isDev));
}

export function visibleFeatures(
  isDev: boolean = import.meta.env.DEV,
): { id: FeatureId; label: string }[] {
  return visibleCatalog(isDev).map((entry) => ({ id: entry.id, label: entry.label }));
}

export function featureEntry(id: FeatureId): FeatureEntry | undefined {
  return CATALOG.find((entry) => entry.id === id);
}

export function defaultFeatures(): Features {
  const features = {} as Features;
  for (const entry of CATALOG) {
    features[entry.id] = entry.default;
  }
  return features;
}

export function defaultInstalled(): Features {
  const installed = {} as Features;
  for (const entry of CATALOG) {
    installed[entry.id] = entry.tier === "default" || entry.default;
  }
  return installed;
}

export function resolveInstalledFeatures(
  rawInstalled: Partial<Features> | undefined,
  rawFeatures: Partial<Features> | undefined,
): Features {
  const base = defaultInstalled();
  const hasExplicitInstalled = rawInstalled && typeof rawInstalled === "object";
  for (const entry of CATALOG) {
    if (entry.tier === "default") {
      base[entry.id] = true;
      continue;
    }
    if (hasExplicitInstalled && typeof rawInstalled[entry.id] === "boolean") {
      base[entry.id] = Boolean(rawInstalled[entry.id]);
    } else if (!hasExplicitInstalled && rawFeatures && rawFeatures[entry.id] === true) {
      base[entry.id] = true;
    }
  }
  return base;
}

export function effectiveFeatures(
  features: Features,
  installed: Features,
  isDev: boolean = import.meta.env.DEV,
): Features {
  const next = {} as Features;
  for (const entry of CATALOG) {
    next[entry.id] =
      isFeatureVisible(entry, isDev) && Boolean(installed[entry.id] && features[entry.id]);
  }
  return next;
}

export function dependentsOf(id: FeatureId): FeatureEntry[] {
  return CATALOG.filter((entry) => entry.requires.includes(id));
}

export function integratesWith(
  id: FeatureId,
  isDev: boolean = import.meta.env.DEV,
): FeatureEntry[] {
  const entry = featureEntry(id);
  if (!entry) return [];
  const related = new Set<FeatureId>(entry.optionalRequires);
  for (const candidate of CATALOG) {
    if (candidate.id !== id && candidate.optionalRequires.includes(id)) {
      related.add(candidate.id);
    }
  }
  return CATALOG.filter(
    (candidate) => related.has(candidate.id) && isFeatureVisible(candidate, isDev),
  );
}

export function isPublicSetting(extId: FeatureId, key: string): boolean {
  return featureEntry(extId)?.publicSettings.includes(key) ?? false;
}

const SHELL_MODES = new Set(["home", "store", "settings"]);

export function modeAllowed(
  mode: string,
  features: Features,
  isDev: boolean = import.meta.env.DEV,
): boolean {
  if (SHELL_MODES.has(mode)) return true;
  const owners = CATALOG.filter((entry) => entry.mode === mode && isFeatureVisible(entry, isDev));
  if (owners.length === 0) return false;
  return owners.some((entry) => features[entry.id]);
}
