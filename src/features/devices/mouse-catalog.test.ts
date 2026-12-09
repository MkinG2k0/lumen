import { describe, expect, it } from "vitest";

import { samplePeripherals } from "@shared/api/mocks";
import {
  DEFAULT_GESTURE_THRESHOLD,
  actionShortLabel,
  actionToOptionId,
  buttonsForMouse,
  defaultProfileForMouse,
  detectMouseVisual,
  gestureDistanceMm,
  optionIdToAction,
  stepUnitsToThumbWheelSpeed,
  thumbWheelSpeedToStepUnits,
  upsertButtonBinding,
} from "./mouse-catalog";

describe("mouse-catalog", () => {
  const mx4 = samplePeripherals.find((p) => p.name.includes("MX Master 4"))!;
  const g304 = samplePeripherals.find((p) => p.name.includes("G304"))!;

  it("detects MX Master 4 and G304 visual kinds", () => {
    expect(detectMouseVisual(mx4)).toBe("mx-master-4");
    expect(detectMouseVisual(g304)).toBe("g304");
  });

  it("provides Options+ defaults for MX Master 4 matching screenshots", () => {
    const profile = defaultProfileForMouse(mx4);
    expect(profile.dpi?.activeDpi).toBe(800);
    expect(profile.smartShift).toEqual({ enabled: true, mode: "ratchet", threshold: 83, torque: 75 });
    expect(profile.hiResWheel).toEqual({ hires: true, invert: false });
    expect(profile.thumbWheel).toEqual({ kind: "volume", stepUnits: 15, invert: false });

    const gestureBtn = profile.buttons.find((b) => b.cid === 0x00c3);
    expect(gestureBtn?.normal.kind).toBe("gesture");
    if (gestureBtn?.normal.kind === "gesture") {
      expect(gestureBtn.normal.threshold).toBe(DEFAULT_GESTURE_THRESHOLD);
    }

    const topBtn = profile.buttons.find((b) => b.cid === 0x00c4);
    expect(topBtn?.normal).toEqual({ kind: "media", command: "playPause" });

    const hapticBtn = profile.buttons.find((b) => b.cid === 0x01a0);
    expect(hapticBtn?.haptic).toBe(true);
  });

  it("provides G304 defaults with media play/pause on top DPI button", () => {
    const profile = defaultProfileForMouse(g304);
    const dpiBtn = profile.buttons.find((b) => b.cid === 0x0106);
    expect(dpiBtn?.normal).toEqual({ kind: "media", command: "playPause" });
    expect(buttonsForMouse(g304).map((b) => b.cid)).toEqual([0x0106, 0x0105, 0x0104, 0x0103]);
  });

  it("maps actions to select option ids and back including custom hotkeys", () => {
    const tabNext = optionIdToAction("hotkey:ctrl+tab");
    expect(tabNext).toEqual({ kind: "hotkey", keys: "ctrl+tab" });
    expect(actionToOptionId(tabNext)).toBe("hotkey:ctrl+tab");

    const custom = { kind: "hotkey" as const, keys: "ctrl+alt+k" };
    expect(actionToOptionId(custom)).toBe("hotkey:custom");
    expect(actionShortLabel(custom)).toBe("Ctrl+Alt+K");
  });

  it("upserts button bindings preserving haptic flag", () => {
    const initial = [{ cid: 0x01a0, normal: { kind: "default" as const }, haptic: true }];
    const updated = upsertButtonBinding(initial, 0x01a0, { kind: "hotkey", keys: "alt+x" });
    expect(updated).toHaveLength(1);
    expect(updated[0].normal).toEqual({ kind: "hotkey", keys: "alt+x" });
    expect(updated[0].haptic).toBe(true);
  });

  it("converts thumb wheel speed percentages and gesture distances cleanly", () => {
    expect(thumbWheelSpeedToStepUnits(50)).toBe(15);
    expect(stepUnitsToThumbWheelSpeed(15)).toBe(50);
    expect(gestureDistanceMm(180, 800)).toBe("5.7 мм");
  });
});
