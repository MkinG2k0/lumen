import { describe, expect, it } from "vitest";

import { previewConfigSummary } from "./config-bundle";

describe("config-bundle", () => {
  it("extracts sections and metadata from valid bundle", () => {
    const raw = JSON.stringify({
      format: "lumen-config",
      version: 1,
      appVersion: "0.9.3",
      exportedAt: 1700000000000,
      prefs: { theme: "midnight" },
      peripherals: { version: 1, devices: {} },
      panelLayout: { pages: [] },
    });
    const summary = previewConfigSummary(raw);
    expect(summary.appVersion).toBe("0.9.3");
    expect(summary.sections).toEqual([
      "Настройки, темы и хоткеи",
      "Устройства и мышь",
      "Раскладка настольной панели",
    ]);
  });

  it("rejects invalid or foreign json files", () => {
    expect(() => previewConfigSummary("{bad")).toThrow();
    expect(() => previewConfigSummary('{"format":"other","version":1,"prefs":{}}')).toThrow();
    expect(() => previewConfigSummary('{"format":"lumen-config","version":2,"prefs":{}}')).toThrow();
  });
});
