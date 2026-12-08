import { isPublicSetting, type FeatureId } from "@entities/feature";
import type { ExtensionSettingsSnapshot } from "./types";

export function isExtensionActive(
  snapshot: Pick<ExtensionSettingsSnapshot, "features" | "installedFeatures">,
  extId: FeatureId,
): boolean {
  return Boolean(snapshot.installedFeatures[extId] && snapshot.features[extId]);
}

export function readExtensionSettingSnapshot(
  snapshot: ExtensionSettingsSnapshot,
  extId: FeatureId,
  key: string,
): unknown {
  if (extId === "obsidian" && key === "appendLast") return snapshot.obsidianAppendLast;
  if (extId === "obsidian" && key === "vaultPath") return snapshot.obsidianPath;
  if (extId === "clipboard" && key === "layout") return snapshot.clipboardLayout;
  if (extId === "clipboard" && key === "closeOnPaste") return snapshot.clipboardCloseOnPaste;
  if (extId === "audio" && key === "followPlug") return snapshot.audioFollowPlug;
  if (extId === "load" && key === "colorApps") return snapshot.loadColorApps;
  if (extId === "ups" && key === "showTemperature") return snapshot.upsShowTemperature;
  if (extId === "zones" && key === "enabled") return snapshot.zonesEnabled;
  if (extId === "zones" && key === "layout") return snapshot.zonesLayout;
  return snapshot.extensionSettings[extId]?.[key];
}

export function readPublicExtensionSetting(
  snapshot: ExtensionSettingsSnapshot,
  extId: FeatureId,
  key: string,
): unknown {
  if (!isExtensionActive(snapshot, extId)) return undefined;
  if (!isPublicSetting(extId, key)) return undefined;
  return readExtensionSettingSnapshot(snapshot, extId, key);
}
