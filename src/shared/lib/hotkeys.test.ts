import { describe, expect, it } from "vitest";

import { featureHotkeys, formatHotkey, normalizeHotkey, resolveHotkey } from "./hotkeys";

describe("hotkeys", () => {
  it("normalizes modifiers and resolves a saved override", () => {
    expect(normalizeHotkey(" Ctrl + Shift + T ")).toBe("ctrl+shift+t");
    expect(normalizeHotkey("win+x")).toBe("super+x");
    expect(normalizeHotkey("win+pgup")).toBe("super+pageup");
    expect(normalizeHotkey("win+pgdn")).toBe("super+pagedown");
    expect(resolveHotkey({}, "panel.toggle")).toBe("alt+x");
    expect(resolveHotkey({ "panel.toggle": "" }, "panel.toggle")).toBe("");
    expect(resolveHotkey({ "clipboard.open": "alt+c" }, "clipboard.open")).toBe("alt+c");
    expect(resolveHotkey({}, "audio.open")).toBe("alt+a");
    expect(resolveHotkey({}, "zones.prev")).toBe("super+arrowleft");
    expect(resolveHotkey({}, "zones.next")).toBe("super+arrowright");
    expect(resolveHotkey({}, "zones.cycle_prev")).toBe("super+pageup");
    expect(resolveHotkey({}, "zones.cycle_next")).toBe("super+pagedown");
    expect(formatHotkey("super+arrowleft")).toBe("Win+←");
    expect(formatHotkey("super+pageup")).toBe("Win+PgUp");
    expect(formatHotkey("super+pagedown")).toBe("Win+PgDn");
    expect(normalizeHotkey("PrtScr")).toBe("printscreen");
    expect(normalizeHotkey("Ctrl+PrintScreen")).toBe("ctrl+printscreen");
    expect(resolveHotkey({}, "capture.region")).toBe("printscreen");
    expect(formatHotkey("printscreen")).toBe("PrtScr");
    expect(resolveHotkey({}, "dictation.hold")).toBe("alt+space");
    expect(formatHotkey("alt+space")).toBe("Alt+Space");
  });

  it("gives translate several slots and taskbar none", () => {
    expect(featureHotkeys("translate").map((slot) => slot.id)).toContain("translate.overlay");
    expect(featureHotkeys("dictation").map((slot) => slot.id)).toEqual([
      "dictation.hold",
      "dictation.open",
    ]);
    expect(featureHotkeys("capture").map((slot) => slot.id)).toEqual([
      "capture.region",
      "capture.open",
    ]);
    expect(featureHotkeys("zones").map((slot) => slot.id)).toEqual([
      "zones.prev",
      "zones.next",
      "zones.cycle_prev",
      "zones.cycle_next",
    ]);
    expect(featureHotkeys("taskbar")).toEqual([]);
  });
});
