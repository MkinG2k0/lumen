import catalog from "../../features.json";

export type HotkeyKind = "mode" | "popup" | "action";

export type FeatureEntry = {
  id: string;
  label: string;
  default: boolean;
  mode: string;
  background: "none" | "poll";
  hotkeys: { id: string; kind: HotkeyKind }[];
};

export const CATALOG = catalog as FeatureEntry[];

export type FeatureId = (typeof catalog)[number]["id"];

export const FEATURES = CATALOG.map((entry) => ({
  id: entry.id as FeatureId,
  label: entry.label,
}));

export type Features = Record<FeatureId, boolean>;

export function defaultFeatures(): Features {
  const features = {} as Features;
  for (const entry of CATALOG) {
    features[entry.id as FeatureId] = entry.default;
  }
  return features;
}

const SHELL_MODES = new Set(["home", "settings"]);

export function modeAllowed(mode: string, features: Features): boolean {
  if (SHELL_MODES.has(mode)) return true;
  const owners = CATALOG.filter((entry) => entry.mode === mode);
  if (owners.length === 0) return false;
  return owners.some((entry) => features[entry.id as FeatureId]);
}
