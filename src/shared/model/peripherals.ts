export type PeripheralKind = "mouse" | "keyboard" | "headset" | "earbuds" | "gamepad" | "ups" | "other";

export type FeatureRecord = { index: number; id: number; version: number; flags: number; name: string };

export type ButtonControlInfo = {
  cid: number;
  tid: number;
  flags: number;
  pos: number;
  group: number;
  gmask: number;
  divertable: boolean;
  rawXy: boolean;
};

export type DeviceCapabilities = {
  battery: boolean;
  dpi?: {
    extended: boolean;
    minDpi?: number | null;
    maxDpi?: number | null;
    stepDpi?: number | null;
    discreteLevels: number[];
    currentDpi?: number | null;
  } | null;
  reportRate?: number[] | null;
  buttons?: {
    count: number;
    supportsDivert: boolean;
    supportsRawXy: boolean;
    supportsGestures: boolean;
    supportsGshift: boolean;
    controls?: ButtonControlInfo[];
  } | null;
  haptics?: { featureId: number; version: number } | null;
  forceSensing?: {
    changeable: boolean;
    defaultForce: number;
    minForce: number;
    maxForce: number;
    currentForce: number;
  } | null;
  thumbWheel?: { divert: boolean; invert: boolean } | null;
  smartShift?: {
    featureId: number;
    version: number;
    tunableTorque: boolean;
    autoDisengageDefault?: number | null;
    defaultTorque?: number | null;
  } | null;
  hiResWheel: boolean;
  easySwitch?: number | null;
  onboardProfiles?: { profileCount: number } | null;
  headsetEq?: { bands: number; minDb: number; maxDb: number } | null;
  sidetone: boolean;
  autoSleep: boolean;
  micMuteStatus: boolean;
  readOnly: boolean;
};

export type PeripheralInfo = {
  id: string;
  legacyIds: string[];
  name: string;
  vendorId?: number | null;
  productId?: number | null;
  modelId?: string | null;
  unitId?: string | null;
  firmware?: string | null;
  kind: PeripheralKind;
  transport: string;
  protocolVersion?: string | null;
  features: FeatureRecord[];
  capabilities: DeviceCapabilities;
  telemetry: {
    percent?: number | null;
    charging: boolean;
    connected: boolean;
    wirelessActive: boolean;
    leftPercent?: number | null;
    rightPercent?: number | null;
    casePercent?: number | null;
  };
};

export type ConflictingApp = { id: string; name: string; processes: string[] };

export type RadialSlot = {
  label: string;
  action: ActionSpec;
};

export type ActionSpec =
  | { kind: "none" }
  | { kind: "default" }
  | { kind: "hotkey"; keys: string }
  | { kind: "media"; command: "playPause" | "nextTrack" | "prevTrack" | "stop" | "volumeUp" | "volumeDown" | "mute" }
  | { kind: "mouseButton"; button: "left" | "right" | "middle" | "back" | "forward" }
  | { kind: "system"; command: "showDesktop" | "taskView" | "lockScreen" | "switchDesktopLeft" | "switchDesktopRight" }
  | { kind: "lumen"; action: string }
  | { kind: "switchHost"; host: number }
  | { kind: "dpiCycle" }
  | { kind: "dpiUp" }
  | { kind: "dpiDown" }
  | { kind: "dpiShift"; dpi: number }
  | { kind: "gShift" }
  | {
      kind: "gesture";
      click: ActionSpec;
      up: ActionSpec;
      down: ActionSpec;
      left: ActionSpec;
      right: ActionSpec;
      threshold: number;
      continuous: boolean;
      haptic: boolean;
    }
  | {
      kind: "radialMenu";
      slots: RadialSlot[];
      centerAction: ActionSpec;
      deadzone: number;
      radius: number;
      haptic: boolean;
      sectorWaveform: number;
    };

export type HapticAlertsConfig = {
  onUpsBattery: boolean;
  upsWaveform: number;
  onLowMouseBattery: boolean;
  lowMouseBatteryPercent: number;
  lowBatteryWaveform: number;
};

export type HapticEdgesConfig = {
  volumeBounds: boolean;
  volumeBoundsWaveform: number;
  screenZonesBounds: boolean;
  screenZonesWaveform: number;
};

export type HapticsConfig = {
  enabled: boolean;
  level: number;
  powerSave: boolean;
  onGesture: boolean;
  gestureWaveform: number;
  alerts?: HapticAlertsConfig | null;
  edges?: HapticEdgesConfig | null;
};

export type ThumbWheelMode =
  | { kind: "native" }
  | { kind: "volume"; stepUnits: number; invert: boolean }
  | { kind: "tabs"; stepUnits: number; invert: boolean }
  | { kind: "horizontalScroll"; invert: boolean }
  | { kind: "custom"; up: ActionSpec; down: ActionSpec; stepUnits: number; invert: boolean };

export type ButtonBinding = {
  cid: number;
  normal: ActionSpec;
  gshift?: ActionSpec | null;
  haptic?: boolean | null;
};

export type MouseProfile = {
  id: string;
  name: string;
  appExe?: string | null;
  dpi?: { activeDpi: number; stages: number[]; shiftDpi?: number | null } | null;
  reportRate?: number | null;
  smartShift?: { enabled: boolean; mode: "ratchet" | "freespin"; threshold: number; torque: number } | null;
  hiResWheel?: { hires: boolean; invert: boolean } | null;
  haptics?: HapticsConfig | null;
  forceThreshold?: number | null;
  thumbWheel?: ThumbWheelMode | null;
  buttons: ButtonBinding[];
  onboardMode?: boolean | null;
};

export type DeviceConfig = {
  deviceId: string;
  name: string;
  enabled: boolean;
  activeProfileId: string;
  profiles: MouseProfile[];
  headset?: unknown;
};

export type PeripheralsConfig = { version: number; devices: Record<string, DeviceConfig> };

export type EqPreset = { id: string; name: string; bands: number[] };

export type HeadsetState = {
  deviceId: string;
  name: string;
  online: boolean;
  batteryPercent?: number | null;
  charging: boolean;
  eqEnabled: boolean;
  eqPresetId: string;
  eqBands: number[];
  presets: EqPreset[];
  sidetone: number;
  autoSleepMinutes: number;
  micVolume?: number | null;
  micMuted?: boolean | null;
  micEndpointName?: string | null;
  hwMicMuted?: boolean | null;
};

export type OnboardSummary = {
  onboardMode: boolean;
  currentProfile: number;
  profileCount: number;
  buttonCount: number;
  reportRateHz: number;
  defaultDpiIndex: number;
  shiftDpiIndex: number;
  dpiStages: number[];
  profileFormat?: number;
  writable?: boolean;
};
