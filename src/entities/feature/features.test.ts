import { describe, expect, it } from "vitest";

import { isMode, type FeatureId, type Mode } from "@shared/model/types";
import {
  CATALOG,
  FEATURES,
  defaultFeatures,
  defaultInstalled,
  dependentsOf,
  effectiveFeatures,
  featureEntry,
  integratesWith,
  isPublicSetting,
  modeAllowed,
  resolveInstalledFeatures,
  visibleCatalog,
  visibleFeatures,
} from "./catalog";
import {
  defaultNavOrder,
  isHideableHubFeature,
  isHideableNavMode,
  reorderNav,
  sanitizeHubHidden,
  sanitizeNavHidden,
  toggleHubHidden,
  toggleNavHidden,
  visibleNav,
} from "./nav";

const modes: Mode[] = [
  "home",
  "hub",
  "clipboard",
  "audio",
  "media",
  "load",
  "sensors",
  "fans",
  "rgb",
  "ambilight",
  "hud",
  "devices",
  "ups",
  "bambu",
  "climate",
  "prayer",
  "weather",
  "phone",
  "dispatcher",
  "translate",
  "capture",
  "notes",
  "obsidian",
  "tools",
  "chat",
  "debug",
  "taskbar",
  "panel",
  "zones",
  "store",
  "settings",
];

describe("features", () => {
  it("defaults match the catalog flags and tiers", () => {
    const features = defaultFeatures();
    const installed = defaultInstalled();
    for (const feature of FEATURES) {
      expect(typeof features[feature.id]).toBe("boolean");
      expect(typeof installed[feature.id]).toBe("boolean");
    }
    expect(features.clipboard).toBe(true);
    expect(features.load).toBe(true);
    expect(features.devices).toBe(true);
    expect(features.taskbar).toBe(false);
    expect(features.zones).toBe(false);
    expect(features.rgb).toBe(false);
    expect(modeAllowed("rgb", features)).toBe(false);
    expect(features.capture).toBe(false);
    expect(features.panel).toBe(false);
    expect(features.ups).toBe(false);
    expect(installed.clipboard).toBe(true);
    expect(installed.rgb).toBe(true);
    expect(installed.panel).toBe(false);
    expect(installed.obsidian).toBe(false);
  });

  it("hides a mode when its flag is off and keeps shell modes including store", () => {
    const features = defaultFeatures();
    for (const mode of modes) {
      if (mode === "home" || mode === "store" || mode === "settings") {
        expect(modeAllowed(mode, features)).toBe(true);
      }
      if (mode === "clipboard") {
        expect(modeAllowed(mode, features)).toBe(true);
      }
      if (mode === "panel") {
        expect(modeAllowed(mode, features)).toBe(false);
      }
    }
    features.clipboard = false;
    expect(modeAllowed("clipboard", features)).toBe(false);
    features.timer = true;
    expect(modeAllowed("tools", features)).toBe(true);
    features.timer = false;
    features.units = false;
    expect(modeAllowed("tools", features)).toBe(false);
    features.panel = true;
    expect(modeAllowed("panel", features)).toBe(true);
  });

  it("Bambu is an independent optional feature", () => {
    const features = defaultFeatures();
    const installed = defaultInstalled();
    expect(installed.bambu).toBe(false);
    expect(modeAllowed("bambu", features)).toBe(false);
    installed.bambu = true;
    features.bambu = true;
    features.panel = false;
    expect(modeAllowed("bambu", effectiveFeatures(features, installed))).toBe(true);
    expect(visibleNav(effectiveFeatures(features, installed)).map((item) => item.id)).toContain("bambu");
    features.bambu = false;
    expect(modeAllowed("bambu", effectiveFeatures(features, installed))).toBe(false);
  });

  it("drops a disabled section from the nav and keeps settings", () => {
    const features = defaultFeatures();
    for (const feature of FEATURES) {
      features[feature.id as FeatureId] = false;
    }
    const ids = visibleNav(features).map((item) => item.id);
    expect(ids).not.toContain("panel");
    expect(ids).toContain("settings");
    expect(ids).not.toContain("clipboard");
    expect(ids).not.toContain("chat");
    expect(ids).not.toContain("tools");
  });

  it("reorders visible nav items while preserving disabled feature positions", () => {
    const features = defaultFeatures();
    features.clipboard = true;
    features.load = false;
    features.devices = true;
    features.ups = true;

    const order: Mode[] = ["clipboard", "load", "devices", "ups"];
    const next = reorderNav(order, ["ups", "clipboard", "devices"], features);
    expect(next).toEqual(["ups", "load", "clipboard", "devices"]);
  });

  it("ignores unknown, pinned, or duplicate ids and keeps omitted visible items in order", () => {
    const features = defaultFeatures();
    for (const feature of FEATURES) {
      features[feature.id as FeatureId] = false;
    }
    features.clipboard = true;
    features.load = true;
    features.devices = true;

    const order: Mode[] = ["clipboard", "load", "devices"];
    const next = reorderNav(
      order,
      ["settings", "devices", "unknown" as Mode, "devices", "clipboard"],
      features,
    );
    expect(next).toEqual(["devices", "clipboard", "load"]);
  });

  it("returns the exact same order reference when visible order is unchanged", () => {
    const features = defaultFeatures();
    const order = defaultNavOrder();
    const visibleIds = visibleNav(features, order)
      .filter((item) => item.id !== "settings")
      .map((item) => item.id);

    const next = reorderNav(order, visibleIds, features);
    expect(next).toBe(order);
  });

  it("resolves installed state from legacy prefs and masks uninstalled features", () => {
    const installed = resolveInstalledFeatures(undefined, { obsidian: true, ups: false });
    expect(installed.clipboard).toBe(true);
    expect(installed.obsidian).toBe(true);
    expect(installed.ups).toBe(false);

    const rawFeatures = { ...defaultFeatures(), obsidian: true, panel: true };
    const effective = effectiveFeatures(rawFeatures, defaultInstalled());
    expect(effective.obsidian).toBe(false);
    expect(effective.panel).toBe(false);
    expect(effective.clipboard).toBe(true);
  });

  it("exposes integrations and publicSettings metadata", () => {
    expect(CATALOG.length).toBe(29);
    expect(integratesWith("clipboard").map((item) => item.id)).toContain("obsidian");
    expect(integratesWith("rgb").map((item) => item.id)).toEqual(
      expect.arrayContaining(["load", "sensors"]),
    );
    expect(dependentsOf("sensors").map((item) => item.id)).toContain("fans");
    expect(dependentsOf("sensors").map((item) => item.id)).toContain("hud");
    expect(isPublicSetting("obsidian", "appendLast")).toBe(true);
    expect(isPublicSetting("obsidian", "vaultPath")).toBe(false);
  });

  it("hides selected modes from visibleNav while keeping settings", () => {
    const features = defaultFeatures();
    features.clipboard = true;
    features.load = true;
    const order = defaultNavOrder();
    const ids = visibleNav(features, order, ["clipboard", "settings"]).map((item) => item.id);
    expect(ids).not.toContain("clipboard");
    expect(ids).toContain("load");
    expect(ids).toContain("settings");
  });

  it("toggles and sanitizes navHidden modes safely", () => {
    expect(isHideableNavMode("clipboard")).toBe(true);
    expect(isHideableNavMode("tools")).toBe(true);
    expect(isHideableNavMode("settings")).toBe(false);
    expect(isHideableNavMode("home")).toBe(false);
    expect(isHideableNavMode("store")).toBe(false);

    const added = toggleNavHidden([], "clipboard");
    expect(added).toEqual(["clipboard"]);
    expect(toggleNavHidden(added, "clipboard")).toEqual([]);
    expect(toggleNavHidden(added, "settings")).toEqual(["clipboard"]);
    expect(toggleNavHidden(added, "home")).toEqual(["clipboard"]);
    expect(toggleNavHidden(added, "store")).toEqual(["clipboard"]);

    expect(
      sanitizeNavHidden(["clipboard", "settings", "home", "store", "clipboard", "unknown", 123]),
    ).toEqual(["clipboard"]);
    expect(sanitizeNavHidden("not-an-array")).toEqual([]);
  });

  it("toggles and sanitizes hubHidden features safely", () => {
    expect(isHideableHubFeature("clipboard")).toBe(true);
    expect(isHideableHubFeature("hub")).toBe(false);
    expect(isHideableHubFeature("unknown")).toBe(false);

    const added = toggleHubHidden([], "clipboard");
    expect(added).toEqual(["clipboard"]);
    expect(toggleHubHidden(added, "clipboard")).toEqual([]);
    expect(toggleHubHidden(added, "hub")).toEqual(["clipboard"]);

    expect(sanitizeHubHidden(["clipboard", "hub", "clipboard", "nope", 42])).toEqual(["clipboard"]);
    expect(sanitizeHubHidden(null)).toEqual([]);
  });

  it("hides wip features in release builds while keeping them visible in dev", () => {
    expect(featureEntry("climate")?.category).toBe("wip");
    expect(featureEntry("ups")?.category).toBe("wip");

    const devIds = visibleCatalog(true).map((entry) => entry.id);
    const releaseIds = visibleCatalog(false).map((entry) => entry.id);
    expect(devIds).toEqual(expect.arrayContaining(["climate", "ups"]));
    expect(releaseIds).not.toContain("climate");
    expect(releaseIds).not.toContain("ups");
    expect(visibleFeatures(false).map((item) => item.id)).not.toContain("climate");
    expect(visibleFeatures(false).map((item) => item.id)).not.toContain("ups");

    const rawFeatures = { ...defaultFeatures(), climate: true, ups: true };
    const installed = { ...defaultInstalled(), climate: true, ups: true };

    const devEffective = effectiveFeatures(rawFeatures, installed, true);
    expect(devEffective.climate).toBe(true);
    expect(devEffective.ups).toBe(true);
    expect(modeAllowed("climate", rawFeatures, true)).toBe(true);
    expect(modeAllowed("ups", rawFeatures, true)).toBe(true);

    const releaseEffective = effectiveFeatures(rawFeatures, installed, false);
    expect(releaseEffective.climate).toBe(false);
    expect(releaseEffective.ups).toBe(false);
    expect(modeAllowed("climate", rawFeatures, false)).toBe(false);
    expect(modeAllowed("ups", rawFeatures, false)).toBe(false);
  });

  it("supports installing debug, opening it, and enabling ambilight or another extension", () => {
    const installed = { ...defaultInstalled() };
    const features = { ...defaultFeatures() };

    expect(installed.debug).toBe(false);
    expect(isMode("debug")).toBe(true);
    expect(modeAllowed("debug", effectiveFeatures(features, installed))).toBe(false);

    installed.debug = true;
    features.debug = true;
    const afterDebug = effectiveFeatures(features, installed);
    expect(afterDebug.debug).toBe(true);
    expect(modeAllowed("debug", afterDebug)).toBe(true);

    installed.notes = true;
    features.notes = true;
    features.ambilight = true;
    const afterSecond = effectiveFeatures(features, installed);
    expect(afterSecond.debug).toBe(true);
    expect(afterSecond.notes).toBe(true);
    expect(afterSecond.ambilight).toBe(true);
    expect(isMode("ambilight")).toBe(true);
    expect(modeAllowed("ambilight", afterSecond)).toBe(true);
    expect(modeAllowed("notes", afterSecond)).toBe(true);
  });
});
