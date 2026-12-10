import { describe, expect, it } from "vitest";

import { samplePeripherals } from "@shared/api/mocks";
import {
  DEFAULT_ALERTS_CONFIG,
  DEFAULT_EDGES_CONFIG,
  DEFAULT_GESTURE_THRESHOLD,
  HAPTIC_WAVEFORMS,
  actionShortLabel,
  actionToOptionId,
  buttonsForMouse,
  defaultProfileForMouse,
  defaultRadialMenuSpec,
  detectMouseVisual,
  forceThresholdLabel,
  forceThresholdPreset,
  gestureDistanceMm,
  normalizeHapticsConfig,
  optionIdToAction,
  radialDirectionLabels,
  radialSectorForVector,
  resizeRadialSlots,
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

    const mx4Btns = buttonsForMouse(mx4);
    const middleSide = mx4Btns.find((b) => b.cid === 0x0056);
    const lowerSide = mx4Btns.find((b) => b.cid === 0x0053);
    expect(middleSide?.label).toBe("Средняя боковая");
    expect(middleSide?.defaultLabel).toBe("Вперёд");
    expect(lowerSide?.label).toBe("Нижняя боковая");
    expect(lowerSide?.defaultLabel).toBe("Назад");
  });

  it("provides G304 defaults with media play/pause on top DPI button", () => {
    const profile = defaultProfileForMouse(g304);
    const dpiBtn = profile.buttons.find((b) => b.cid === 0x0106);
    expect(dpiBtn?.normal).toEqual({ kind: "media", command: "playPause" });
    expect(buttonsForMouse(g304).map((b) => b.cid)).toEqual([0x0106, 0x0104, 0x0105, 0x0103]);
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

  it("maps MX Master 4 force sensing thresholds to presets and labels", () => {
    const cap = {
      changeable: true,
      defaultForce: 4988,
      minForce: 3990,
      maxForce: 6634,
      currentForce: 3990,
    };
    expect(forceThresholdPreset(3990, cap)).toBe("light");
    expect(forceThresholdLabel(3990, cap)).toBe("Лёгкий");
    expect(forceThresholdPreset(4988, cap)).toBe("medium");
    expect(forceThresholdLabel(4988, cap)).toBe("Средний");
    expect(forceThresholdPreset(6634, cap)).toBe("heavy");
    expect(forceThresholdLabel(6634, cap)).toBe("Тяжёлый");
  });

  it("computes radial sectors for 4, 6, 8 slots and respects deadzone", () => {
    expect(radialSectorForVector(0, 0, 90, 6)).toBeNull();
    expect(radialSectorForVector(50, -50, 90, 6)).toBeNull();
    expect(radialSectorForVector(0, -120, 90, 4)).toBe(0);
    expect(radialSectorForVector(120, 0, 90, 4)).toBe(1);
    expect(radialSectorForVector(0, 120, 90, 4)).toBe(2);
    expect(radialSectorForVector(-120, 0, 90, 4)).toBe(3);

    expect(radialSectorForVector(104, -60, 90, 6)).toBe(1);
    expect(radialSectorForVector(-104, -60, 90, 6)).toBe(5);

    expect(radialSectorForVector(90, -90, 90, 8)).toBe(1);
    expect(radialSectorForVector(-90, -90, 90, 8)).toBe(7);
  });

  it("exposes all 15 haptic waveforms, radialMenu and switchHost options, and normalizes legacy haptics", () => {
    expect(HAPTIC_WAVEFORMS).toHaveLength(15);
    expect(HAPTIC_WAVEFORMS[0].id).toBe(0);
    expect(HAPTIC_WAVEFORMS[14].id).toBe(14);

    const radial = defaultRadialMenuSpec(6);
    expect(radial.slots).toHaveLength(6);
    expect(radialDirectionLabels(6)).toHaveLength(6);
    expect(resizeRadialSlots(radial.slots, 8)).toHaveLength(8);
    expect(resizeRadialSlots(radial.slots, 4)).toHaveLength(4);
    expect(actionToOptionId(radial)).toBe("radialMenu");
    expect(actionShortLabel(radial)).toBe("Actions Ring");
    expect(optionIdToAction("radialMenu").kind).toBe("radialMenu");

    const switchHost = optionIdToAction("switchHost:1");
    expect(switchHost).toEqual({ kind: "switchHost", host: 1 });
    expect(actionToOptionId(switchHost)).toBe("switchHost:1");
    expect(actionShortLabel(switchHost)).toBe("ПК 2");

    const normalized = normalizeHapticsConfig({
      enabled: true,
      level: 60,
      powerSave: true,
      onGesture: true,
      gestureWaveform: 7,
    });
    expect(normalized.alerts).toEqual(DEFAULT_ALERTS_CONFIG);
    expect(normalized.edges).toEqual(DEFAULT_EDGES_CONFIG);
    expect(actionToOptionId(undefined)).toBe("default");
    expect(actionToOptionId(null)).toBe("default");
  });
});
