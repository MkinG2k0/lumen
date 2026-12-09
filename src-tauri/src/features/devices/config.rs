//! Конфигурация периферии (профили, бинды кнопок, жесты, боковое колесо, DPI, вибро).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaCommand {
    PlayPause,
    NextTrack,
    PrevTrack,
    Stop,
    VolumeUp,
    VolumeDown,
    Mute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MouseBtn {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemCommand {
    ShowDesktop,
    TaskView,
    LockScreen,
    SwitchDesktopLeft,
    SwitchDesktopRight,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadialSlot {
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_action_none")]
    pub action: ActionSpec,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ActionSpec {
    None,
    Default,
    Hotkey {
        keys: String,
    },
    Media {
        command: MediaCommand,
    },
    MouseButton {
        button: MouseBtn,
    },
    System {
        command: SystemCommand,
    },
    Lumen {
        action: String,
    },
    SwitchHost {
        host: u8,
    },
    DpiCycle,
    DpiUp,
    DpiDown,
    DpiShift {
        dpi: u16,
    },
    GShift,
    Gesture {
        click: Box<ActionSpec>,
        up: Box<ActionSpec>,
        down: Box<ActionSpec>,
        left: Box<ActionSpec>,
        right: Box<ActionSpec>,
        #[serde(default = "default_gesture_threshold")]
        threshold: u16,
        #[serde(default = "default_true")]
        continuous: bool,
        #[serde(default = "default_true")]
        haptic: bool,
    },
    RadialMenu {
        #[serde(default)]
        slots: Vec<RadialSlot>,
        #[serde(default = "default_radial_center")]
        center_action: Box<ActionSpec>,
        #[serde(default = "default_radial_deadzone")]
        deadzone: u16,
        #[serde(default = "default_radial_radius")]
        radius: u16,
        #[serde(default = "default_true")]
        haptic: bool,
        #[serde(default = "default_radial_sector_waveform")]
        sector_waveform: u8,
    },
}

fn default_action_none() -> ActionSpec {
    ActionSpec::None
}

fn default_radial_center() -> Box<ActionSpec> {
    Box::new(ActionSpec::None)
}

fn default_radial_deadzone() -> u16 {
    90
}

fn default_radial_radius() -> u16 {
    140
}

fn default_radial_sector_waveform() -> u8 {
    0
}

fn default_gesture_threshold() -> u16 {
    180
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ThumbWheelMode {
    Native,
    Volume {
        #[serde(rename = "stepUnits", alias = "step_units", default = "default_thumb_step")]
        step_units: u16,
        #[serde(default)]
        invert: bool,
    },
    Tabs {
        #[serde(rename = "stepUnits", alias = "step_units", default = "default_thumb_step")]
        step_units: u16,
        #[serde(default)]
        invert: bool,
    },
    HorizontalScroll {
        #[serde(default)]
        invert: bool,
    },
    Custom {
        up: ActionSpec,
        down: ActionSpec,
        #[serde(rename = "stepUnits", alias = "step_units", default = "default_thumb_step")]
        step_units: u16,
        #[serde(default)]
        invert: bool,
    },
}

fn default_thumb_step() -> u16 {
    15
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SmartShiftMode {
    Ratchet,
    Freespin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartShiftConfig {
    pub enabled: bool,
    pub mode: SmartShiftMode,
    pub threshold: u8,
    pub torque: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiResWheelConfig {
    pub hires: bool,
    pub invert: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HapticAlertsConfig {
    #[serde(default)]
    pub on_ups_battery: bool,
    #[serde(default = "default_ups_waveform")]
    pub ups_waveform: u8,
    #[serde(default)]
    pub on_low_mouse_battery: bool,
    #[serde(default = "default_low_mouse_battery_percent")]
    pub low_mouse_battery_percent: u8,
    #[serde(default = "default_low_battery_waveform")]
    pub low_battery_waveform: u8,
}

impl Default for HapticAlertsConfig {
    fn default() -> Self {
        Self {
            on_ups_battery: false,
            ups_waveform: default_ups_waveform(),
            on_low_mouse_battery: false,
            low_mouse_battery_percent: default_low_mouse_battery_percent(),
            low_battery_waveform: default_low_battery_waveform(),
        }
    }
}

fn default_ups_waveform() -> u8 {
    12
}

fn default_low_mouse_battery_percent() -> u8 {
    15
}

fn default_low_battery_waveform() -> u8 {
    6
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HapticEdgesConfig {
    #[serde(default)]
    pub volume_bounds: bool,
    #[serde(default = "default_volume_bounds_waveform")]
    pub volume_bounds_waveform: u8,
    #[serde(default)]
    pub screen_zones_bounds: bool,
    #[serde(default = "default_screen_zones_waveform")]
    pub screen_zones_waveform: u8,
}

impl Default for HapticEdgesConfig {
    fn default() -> Self {
        Self {
            volume_bounds: false,
            volume_bounds_waveform: default_volume_bounds_waveform(),
            screen_zones_bounds: false,
            screen_zones_waveform: default_screen_zones_waveform(),
        }
    }
}

fn default_volume_bounds_waveform() -> u8 {
    2
}

fn default_screen_zones_waveform() -> u8 {
    3
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HapticsConfig {
    pub enabled: bool,
    pub level: u8,
    pub power_save: bool,
    pub on_gesture: bool,
    #[serde(default = "default_gesture_waveform")]
    pub gesture_waveform: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alerts: Option<HapticAlertsConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edges: Option<HapticEdgesConfig>,
}

fn default_gesture_waveform() -> u8 {
    4
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DpiConfig {
    pub active_dpi: u16,
    #[serde(default)]
    pub stages: Vec<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift_dpi: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonBinding {
    pub cid: u16,
    pub normal: ActionSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gshift: Option<ActionSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haptic: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MouseProfile {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_exe: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dpi: Option<DpiConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_rate: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart_shift: Option<SmartShiftConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hi_res_wheel: Option<HiResWheelConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haptics: Option<HapticsConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_threshold: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_wheel: Option<ThumbWheelMode>,
    #[serde(default)]
    pub buttons: Vec<ButtonBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onboard_mode: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqPreset {
    pub id: String,
    pub name: String,
    pub bands: [i8; 5],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadsetConfig {
    #[serde(default = "default_true")]
    pub eq_enabled: bool,
    #[serde(default = "default_eq_preset_id")]
    pub eq_preset_id: String,
    #[serde(default)]
    pub eq_bands: [i8; 5],
    #[serde(default)]
    pub custom_presets: Vec<EqPreset>,
    #[serde(default)]
    pub sidetone: u8,
    #[serde(default = "default_auto_sleep")]
    pub auto_sleep_minutes: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic_volume: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic_muted: Option<bool>,
}

fn default_eq_preset_id() -> String {
    "flat".into()
}

fn default_auto_sleep() -> u16 {
    30
}

impl Default for HeadsetConfig {
    fn default() -> Self {
        Self {
            eq_enabled: true,
            eq_preset_id: default_eq_preset_id(),
            eq_bands: [0; 5],
            custom_presets: Vec::new(),
            sidetone: 0,
            auto_sleep_minutes: default_auto_sleep(),
            mic_volume: None,
            mic_muted: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceConfig {
    pub device_id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub active_profile_id: String,
    #[serde(default)]
    pub profiles: Vec<MouseProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headset: Option<HeadsetConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeripheralsConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub devices: HashMap<String, DeviceConfig>,
}

fn default_version() -> u32 {
    1
}

impl Default for PeripheralsConfig {
    fn default() -> Self {
        Self {
            version: default_version(),
            devices: HashMap::new(),
        }
    }
}

pub fn config_path(root: &Path) -> PathBuf {
    root.join("peripherals.json")
}

pub fn load(root: &Path) -> PeripheralsConfig {
    std::fs::read(config_path(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save(root: &Path, cfg: &PeripheralsConfig) -> Result<(), String> {
    if let Some(parent) = config_path(root).parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let path = config_path(root);
    let tmp = root.join("peripherals.json.tmp");
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    if let Err(err) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.to_string());
    }
    Ok(())
}

fn exe_stem_lower(raw: &str) -> &str {
    raw.trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(raw)
        .trim()
}

pub fn resolve_profile<'a>(
    device: &'a DeviceConfig,
    active_exe: Option<&str>,
) -> Option<&'a MouseProfile> {
    if let Some(exe) = active_exe {
        let exe_name = exe_stem_lower(exe);
        if !exe_name.is_empty() {
            if let Some(matched) = device.profiles.iter().find(|p| {
                p.app_exe
                    .as_deref()
                    .is_some_and(|target| exe_stem_lower(target).eq_ignore_ascii_case(exe_name))
            }) {
                return Some(matched);
            }
        }
    }

    device
        .profiles
        .iter()
        .find(|p| p.id == device.active_profile_id && p.app_exe.is_none())
        .or_else(|| device.profiles.iter().find(|p| p.id == device.active_profile_id))
        .or_else(|| device.profiles.iter().find(|p| p.app_exe.is_none()))
        .or_else(|| device.profiles.first())
}

pub fn has_app_profiles(cfg: &PeripheralsConfig) -> bool {
    cfg.devices.values().any(|dev| {
        dev.enabled
            && dev
                .profiles
                .iter()
                .any(|p| p.app_exe.as_deref().is_some_and(|s| !s.trim().is_empty()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_full_mouse_config_json() {
        let mut devices = HashMap::new();
        devices.insert(
            "logi:uid:c9e9d679".into(),
            DeviceConfig {
                device_id: "logi:uid:c9e9d679".into(),
                name: "MX Master 4".into(),
                enabled: true,
                active_profile_id: "default".into(),
                profiles: vec![MouseProfile {
                    id: "default".into(),
                    name: "По умолчанию".into(),
                    app_exe: None,
                    dpi: Some(DpiConfig {
                        active_dpi: 1000,
                        stages: vec![800, 1000, 1600],
                        shift_dpi: Some(400),
                    }),
                    report_rate: None,
                    smart_shift: Some(SmartShiftConfig {
                        enabled: true,
                        mode: SmartShiftMode::Ratchet,
                        threshold: 75,
                        torque: 83,
                    }),
                    hi_res_wheel: Some(HiResWheelConfig {
                        hires: true,
                        invert: false,
                    }),
                    haptics: Some(HapticsConfig {
                        enabled: true,
                        level: 45,
                        power_save: true,
                        on_gesture: true,
                        gesture_waveform: 4,
                        alerts: None,
                        edges: None,
                    }),
                    force_threshold: None,
                    thumb_wheel: Some(ThumbWheelMode::Volume {
                        step_units: 15,
                        invert: false,
                    }),
                    buttons: vec![ButtonBinding {
                        cid: 0x00c3,
                        normal: ActionSpec::Gesture {
                            click: Box::new(ActionSpec::System {
                                command: SystemCommand::ShowDesktop,
                            }),
                            up: Box::new(ActionSpec::Hotkey {
                                keys: "super+pageup".into(),
                            }),
                            down: Box::new(ActionSpec::Hotkey {
                                keys: "super+pagedown".into(),
                            }),
                            left: Box::new(ActionSpec::Hotkey {
                                keys: "super+arrowleft".into(),
                            }),
                            right: Box::new(ActionSpec::Hotkey {
                                keys: "super+arrowright".into(),
                            }),
                            threshold: 180,
                            continuous: true,
                            haptic: true,
                        },
                        gshift: None,
                        haptic: None,
                    }],
                    onboard_mode: None,
                }],
                headset: None,
            },
        );
        let cfg = PeripheralsConfig {
            version: 1,
            devices,
        };
        let json = serde_json::to_string_pretty(&cfg).expect("serialize");
        let parsed: PeripheralsConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn resolves_app_exe_or_active_profile() {
        let dev = DeviceConfig {
            device_id: "mx4".into(),
            name: "MX Master 4".into(),
            enabled: true,
            active_profile_id: "default".into(),
            profiles: vec![
                MouseProfile {
                    id: "default".into(),
                    name: "Global".into(),
                    app_exe: None,
                    dpi: None,
                    report_rate: None,
                    smart_shift: None,
                    hi_res_wheel: None,
                    haptics: None,
                    force_threshold: None,
                    thumb_wheel: None,
                    buttons: vec![],
                    onboard_mode: None,
                },
                MouseProfile {
                    id: "figma".into(),
                    name: "Figma".into(),
                    app_exe: Some("Figma.exe".into()),
                    dpi: None,
                    report_rate: None,
                    smart_shift: None,
                    hi_res_wheel: None,
                    haptics: None,
                    force_threshold: None,
                    thumb_wheel: None,
                    buttons: vec![],
                    onboard_mode: None,
                },
            ],
            headset: None,
        };

        assert_eq!(resolve_profile(&dev, Some("figma.exe")).unwrap().id, "figma");
        assert_eq!(
            resolve_profile(&dev, Some(r"C:\Apps\FIGMA.EXE")).unwrap().id,
            "figma"
        );
        assert_eq!(
            resolve_profile(&dev, Some("chrome.exe")).unwrap().id,
            "default"
        );
        assert_eq!(resolve_profile(&dev, None).unwrap().id, "default");
    }

    #[test]
    fn deserializes_legacy_config_without_alerts_edges_or_radial_menu() {
        let legacy_json = r#"{
          "version": 1,
          "devices": {
            "logi:uid:c9e9d679": {
              "deviceId": "logi:uid:c9e9d679",
              "name": "MX Master 4",
              "enabled": true,
              "activeProfileId": "default",
              "profiles": [
                {
                  "id": "default",
                  "name": "Как в Options+",
                  "haptics": {
                    "enabled": true,
                    "level": 45,
                    "powerSave": true,
                    "onGesture": true
                  },
                  "buttons": [
                    {
                      "cid": 416,
                      "normal": { "kind": "default" },
                      "haptic": true
                    }
                  ]
                }
              ]
            }
          }
        }"#;

        let parsed: PeripheralsConfig =
            serde_json::from_str(legacy_json).expect("legacy config should deserialize");
        let dev = parsed.devices.get("logi:uid:c9e9d679").unwrap();
        let haptics = dev.profiles[0].haptics.as_ref().unwrap();
        assert_eq!(haptics.gesture_waveform, 4);
        assert!(haptics.alerts.is_none());
        assert!(haptics.edges.is_none());
    }

    #[test]
    fn roundtrips_alerts_edges_switch_host_and_radial_menu() {
        let mut devices = HashMap::new();
        devices.insert(
            "mx4".into(),
            DeviceConfig {
                device_id: "mx4".into(),
                name: "MX Master 4".into(),
                enabled: true,
                active_profile_id: "default".into(),
                profiles: vec![MouseProfile {
                    id: "default".into(),
                    name: "Default".into(),
                    app_exe: None,
                    dpi: None,
                    report_rate: None,
                    smart_shift: None,
                    hi_res_wheel: None,
                    haptics: Some(HapticsConfig {
                        enabled: true,
                        level: 55,
                        power_save: true,
                        on_gesture: true,
                        gesture_waveform: 4,
                        alerts: Some(HapticAlertsConfig {
                            on_ups_battery: true,
                            ups_waveform: 12,
                            on_low_mouse_battery: true,
                            low_mouse_battery_percent: 20,
                            low_battery_waveform: 6,
                        }),
                        edges: Some(HapticEdgesConfig {
                            volume_bounds: true,
                            volume_bounds_waveform: 2,
                            screen_zones_bounds: true,
                            screen_zones_waveform: 3,
                        }),
                    }),
                    force_threshold: None,
                    thumb_wheel: None,
                    buttons: vec![ButtonBinding {
                        cid: 0x01a0,
                        normal: ActionSpec::RadialMenu {
                            slots: vec![
                                RadialSlot {
                                    label: "OCR".into(),
                                    action: ActionSpec::Lumen {
                                        action: "translate.copy".into(),
                                    },
                                },
                                RadialSlot {
                                    label: "ПК 2".into(),
                                    action: ActionSpec::SwitchHost { host: 1 },
                                },
                                RadialSlot {
                                    label: "Пуск".into(),
                                    action: ActionSpec::Lumen {
                                        action: "startMenu.toggle".into(),
                                    },
                                },
                                RadialSlot {
                                    label: "Пауза".into(),
                                    action: ActionSpec::Media {
                                        command: MediaCommand::PlayPause,
                                    },
                                },
                            ],
                            center_action: Box::new(ActionSpec::None),
                            deadzone: 90,
                            radius: 140,
                            haptic: true,
                            sector_waveform: 0,
                        },
                        gshift: None,
                        haptic: Some(true),
                    }],
                    onboard_mode: None,
                }],
                headset: None,
            },
        );
        let cfg = PeripheralsConfig {
            version: 1,
            devices,
        };
        let json = serde_json::to_string_pretty(&cfg).expect("serialize");
        let parsed: PeripheralsConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, cfg);
    }
}
