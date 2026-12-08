import type { FeatureId } from "@shared/model/types";
import type { ExtensionSlotContribution, ExtensionSlotName } from "./types";

const contributions = new Map<string, ExtensionSlotContribution<never>>();

export function registerSlotContribution<K extends ExtensionSlotName>(
  contribution: ExtensionSlotContribution<K>,
): void {
  contributions.set(contribution.id, contribution as unknown as ExtensionSlotContribution<never>);
}

export function unregisterSlotContribution(id: string): void {
  contributions.delete(id);
}

export function getActiveSlotContributions<K extends ExtensionSlotName>(
  slot: K,
  isActive: (extId: FeatureId) => boolean,
): ExtensionSlotContribution<K>[] {
  const list: ExtensionSlotContribution<K>[] = [];
  for (const raw of contributions.values()) {
    const item = raw as unknown as ExtensionSlotContribution<K>;
    if (item.slot === slot && isActive(item.extensionId)) {
      list.push(item);
    }
  }
  list.sort((a, b) => (a.order ?? 100) - (b.order ?? 100));
  return list;
}
