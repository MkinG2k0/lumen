import { createContext, useContext, useMemo, type ReactNode } from "react";

import type { FeatureId } from "@shared/model/types";
import { getActiveSlotContributions } from "./registry";
import {
  isExtensionActive,
  readExtensionSettingSnapshot,
  readPublicExtensionSetting,
} from "./settings-bridge";
import type {
  ExtensionHostContext,
  ExtensionServiceMap,
  ExtensionServiceName,
  ExtensionSettingsSnapshot,
  ExtensionSlotMap,
  ExtensionSlotName,
} from "./types";

const ExtensionHostCtx = createContext<ExtensionHostContext | null>(null);

export function ExtensionHostProvider({
  settingsSnapshot,
  services = {},
  onSetSetting,
  children,
}: {
  settingsSnapshot: ExtensionSettingsSnapshot;
  services?: Partial<ExtensionServiceMap>;
  onSetSetting: (extId: FeatureId, key: string, value: unknown) => Promise<void>;
  children: ReactNode;
}) {
  const value = useMemo<ExtensionHostContext>(() => {
    const isInstalled = (id: FeatureId) => Boolean(settingsSnapshot.installedFeatures[id]);
    const isActive = (id: FeatureId) => isExtensionActive(settingsSnapshot, id);
    return {
      isInstalled,
      isActive,
      getSetting: <T = unknown>(extId: FeatureId, key: string) =>
        readPublicExtensionSetting(settingsSnapshot, extId, key) as T | undefined,
      getOwnSetting: <T = unknown>(extId: FeatureId, key: string) =>
        readExtensionSettingSnapshot(settingsSnapshot, extId, key) as T | undefined,
      setSetting: onSetSetting,
      hasService: <K extends ExtensionServiceName>(capability: K) => Boolean(services[capability]),
      getService: <K extends ExtensionServiceName>(capability: K) => services[capability],
      getSlotContributions: <K extends ExtensionSlotName>(slot: K) =>
        getActiveSlotContributions(slot, isActive),
    };
  }, [onSetSetting, services, settingsSnapshot]);

  return <ExtensionHostCtx.Provider value={value}>{children}</ExtensionHostCtx.Provider>;
}

export function useExtensionHost(): ExtensionHostContext {
  const ctx = useContext(ExtensionHostCtx);
  if (!ctx) throw new Error("useExtensionHost должен использоваться внутри ExtensionHostProvider");
  return ctx;
}

export function useExtActive(id: FeatureId): boolean {
  return useExtensionHost().isActive(id);
}

export function useExtSetting<T = unknown>(extId: FeatureId, key: string): T | undefined {
  return useExtensionHost().getSetting<T>(extId, key);
}

export function useExtOwnSetting<T = unknown>(extId: FeatureId, key: string): T | undefined {
  return useExtensionHost().getOwnSetting<T>(extId, key);
}

export function useExtensionService<K extends ExtensionServiceName>(
  capability: K,
): ExtensionServiceMap[K] | undefined {
  return useExtensionHost().getService(capability);
}

export function ExtensionSlot<K extends ExtensionSlotName>({
  name,
  payload,
}: {
  name: K;
  payload: ExtensionSlotMap[K];
}) {
  const host = useExtensionHost();
  const items = host.getSlotContributions(name);
  if (items.length === 0) return null;
  return (
    <>
      {items.map((item) => (
        <span key={item.id} className="contents">
          {item.render(payload, host)}
        </span>
      ))}
    </>
  );
}
