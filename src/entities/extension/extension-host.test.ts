import { describe, expect, it } from "vitest";

import { defaultFeatures, defaultInstalled } from "@entities/feature";
import {
  getActiveSlotContributions,
  registerSlotContribution,
  unregisterSlotContribution,
} from "./registry";
import {
  readExtensionSettingSnapshot,
  readPublicExtensionSetting,
} from "./settings-bridge";
import type { ExtensionSettingsSnapshot } from "./types";

function makeSnapshot(overrides: Partial<ExtensionSettingsSnapshot> = {}): ExtensionSettingsSnapshot {
  const installedFeatures = defaultInstalled();
  const features = defaultFeatures();
  return {
    features,
    installedFeatures,
    obsidianPath: String.raw`C:\Users\mk\Vault`,
    obsidianAppendLast: true,
    clipboardLayout: "grid",
    clipboardCloseOnPaste: true,
    audioFollowPlug: true,
    loadColorApps: false,
    upsShowTemperature: false,
    zonesEnabled: false,
    zonesLayout: "grid-no-space",
    extensionSettings: {
      notes: { compactView: true },
    },
    ...overrides,
  };
}

describe("extension host", () => {
  it("exposes publicSettings only when the target extension is installed and active", () => {
    const inactive = makeSnapshot();
    expect(readPublicExtensionSetting(inactive, "obsidian", "appendLast")).toBeUndefined();

    const installedOnly = makeSnapshot({
      installedFeatures: { ...defaultInstalled(), obsidian: true },
    });
    expect(readPublicExtensionSetting(installedOnly, "obsidian", "appendLast")).toBeUndefined();

    const active = makeSnapshot({
      installedFeatures: { ...defaultInstalled(), obsidian: true },
      features: { ...defaultFeatures(), obsidian: true },
    });
    expect(readPublicExtensionSetting(active, "obsidian", "appendLast")).toBe(true);
    expect(readPublicExtensionSetting(active, "obsidian", "vaultPath")).toBeUndefined();
  });

  it("reads own private settings and generic extensionSettings directly", () => {
    const snapshot = makeSnapshot();
    expect(readExtensionSettingSnapshot(snapshot, "obsidian", "vaultPath")).toBe(
      String.raw`C:\Users\mk\Vault`,
    );
    expect(readExtensionSettingSnapshot(snapshot, "notes", "compactView")).toBe(true);
  });

  it("filters slot contributions by active extension state", () => {
    const id = "test.clipboard.slot";
    registerSlotContribution({
      id,
      extensionId: "obsidian",
      slot: "clipboard.item.actions",
      render: () => null,
    });
    try {
      const inactive = getActiveSlotContributions("clipboard.item.actions", () => false);
      expect(inactive.some((item) => item.id === id)).toBe(false);

      const active = getActiveSlotContributions(
        "clipboard.item.actions",
        (extId) => extId === "obsidian",
      );
      expect(active.some((item) => item.id === id)).toBe(true);
    } finally {
      unregisterSlotContribution(id);
    }
  });
});
