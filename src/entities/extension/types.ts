import type { ReactNode } from "react";

import type { Clip, FeatureId, Features } from "@shared/model/types";

export type ExtensionSlotMap = {
  "clipboard.item.actions": {
    clip: Clip;
    onToast: (text: string) => void;
  };
};

export type ExtensionSlotName = keyof ExtensionSlotMap;

export type ExtensionServiceMap = {
  "text.translate@1": {
    openWithText: (text: string) => void;
    translate: (text: string, source: string, target: string) => Promise<string>;
  };
};

export type ExtensionServiceName = keyof ExtensionServiceMap;

export type ExtensionSlotContribution<K extends ExtensionSlotName = ExtensionSlotName> = {
  id: string;
  extensionId: FeatureId;
  slot: K;
  order?: number;
  render: (payload: ExtensionSlotMap[K], host: ExtensionHostContext) => ReactNode;
};

export type ExtensionSettingsSnapshot = {
  features: Features;
  installedFeatures: Features;
  obsidianPath: string;
  obsidianAppendLast: boolean;
  clipboardLayout: string;
  clipboardCloseOnPaste: boolean;
  audioFollowPlug: boolean;
  loadColorApps: boolean;
  upsShowTemperature: boolean;
  zonesEnabled: boolean;
  zonesLayout: string;
  extensionSettings: Record<string, Record<string, unknown>>;
};

export type ExtensionHostContext = {
  isInstalled: (id: FeatureId) => boolean;
  isActive: (id: FeatureId) => boolean;
  /** Межфичевое чтение настройки (работает только если цель активна и ключ в publicSettings). */
  getSetting: <T = unknown>(extId: FeatureId, key: string) => T | undefined;
  /** Чтение собственной настройки расширения (включая приватные поля). */
  getOwnSetting: <T = unknown>(extId: FeatureId, key: string) => T | undefined;
  setSetting: (extId: FeatureId, key: string, value: unknown) => Promise<void>;
  hasService: <K extends ExtensionServiceName>(capability: K) => boolean;
  getService: <K extends ExtensionServiceName>(capability: K) => ExtensionServiceMap[K] | undefined;
  getSlotContributions: <K extends ExtensionSlotName>(slot: K) => ExtensionSlotContribution<K>[];
};
