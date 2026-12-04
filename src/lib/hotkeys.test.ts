import { describe, expect, it } from "vitest";

import { featureHotkeys, normalizeHotkey, resolveHotkey } from "./hotkeys";

describe("hotkeys", () => {
  it("normalizes modifiers and resolves a saved override", () => {
    expect(normalizeHotkey(" Ctrl + Shift + T ")).toBe("ctrl+shift+t");
    expect(normalizeHotkey("win+x")).toBe("super+x");
    expect(resolveHotkey({}, "panel.toggle")).toBe("alt+x");
    expect(resolveHotkey({ "panel.toggle": "" }, "panel.toggle")).toBe("");
    expect(resolveHotkey({ "clipboard.open": "alt+c" }, "clipboard.open")).toBe("alt+c");
    expect(resolveHotkey({}, "audio.open")).toBe("alt+a");
  });

  it("gives translate several slots and taskbar none", () => {
    expect(featureHotkeys("translate").map((slot) => slot.id)).toContain("translate.overlay");
    expect(featureHotkeys("taskbar")).toEqual([]);
  });
});
