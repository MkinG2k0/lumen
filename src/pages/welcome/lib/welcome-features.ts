import { FEATURES, defaultFeatures, type FeatureId, type Features } from "@entities/feature";

const WELCOME_ON = ["clipboard", "devices", "load", "translate", "notes"] as const satisfies readonly FeatureId[];

export function welcomeFeatures(): Features {
  const next = defaultFeatures();
  for (const feature of FEATURES) {
    next[feature.id] = WELCOME_ON.some((id) => id === feature.id);
  }
  return next;
}

export function isWelcomeEnabled(): boolean {
  return !import.meta.env.DEV;
}
