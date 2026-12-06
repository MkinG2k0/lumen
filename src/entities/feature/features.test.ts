import { describe, expect, it } from "vitest";

import type { FeatureId, Mode } from "@shared/model/types";
import { FEATURES, defaultFeatures, modeAllowed } from "./catalog";
import { visibleNav } from "./nav";

const modes: Mode[] = [
  "home",
  "clipboard",
  "audio",
  "load",
  "devices",
  "ups",
  "climate",
  "phone",
  "dispatcher",
  "translate",
  "capture",
  "notes",
  "obsidian",
  "tools",
  "cursor",
  "chat",
  "debug",
  "taskbar",
  "panel",
  "zones",
  "settings",
];

describe("features", () => {
  it("defaults match the catalog flags", () => {
    const features = defaultFeatures();
    for (const feature of FEATURES) {
      expect(typeof features[feature.id]).toBe("boolean");
    }
    expect(features.clipboard).toBe(true);
    expect(features.capture).toBe(false);
    expect(features.taskbar).toBe(true);
    expect(features.panel).toBe(true);
  });

  it("hides a mode when its flag is off and keeps shell modes", () => {
    const features = defaultFeatures();
    for (const mode of modes) {
      if (mode === "home" || mode === "settings") {
        expect(modeAllowed(mode, features)).toBe(true);
      }
      if (mode === "panel") {
        expect(modeAllowed(mode, features)).toBe(true);
      }
    }
    features.clipboard = false;
    expect(modeAllowed("clipboard", features)).toBe(false);
    features.timer = true;
    expect(modeAllowed("tools", features)).toBe(true);
    features.timer = false;
    features.units = false;
    expect(modeAllowed("tools", features)).toBe(false);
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
});
