use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "hud.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudThresholds {
    pub temp_warn: f64,
    pub temp_crit: f64,
    pub load_warn: f64,
    pub frametime_spike_ms: f64,
}

impl Default for HudThresholds {
    fn default() -> Self {
        Self {
            temp_warn: 75.0,
            temp_crit: 88.0,
            load_warn: 95.0,
            frametime_spike_ms: 25.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudStyle {
    pub scale: f64,
    pub font_size: f64,
    pub bg_opacity: f64,
    pub bg_color: String,
    pub border_radius: f64,
    pub padding: f64,
    pub border_opacity: f64,
    pub text_shadow: bool,
    pub accent_fps: String,
    pub accent_cpu: String,
    pub accent_gpu: String,
    pub accent_ram: String,
    pub accent_sys: String,
    pub thresholds: HudThresholds,
}

impl Default for HudStyle {
    fn default() -> Self {
        Self {
            scale: 1.0,
            font_size: 12.0,
            bg_opacity: 0.72,
            bg_color: "#0b0b0e".into(),
            border_radius: 10.0,
            padding: 10.0,
            border_opacity: 0.14,
            text_shadow: true,
            accent_fps: "#4ade80".into(),
            accent_cpu: "#60a5fa".into(),
            accent_gpu: "#c084fc".into(),
            accent_ram: "#fbbf24".into(),
            accent_sys: "#94a3b8".into(),
            thresholds: HudThresholds::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HudWidgetStyleOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_shadow: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudSensorItem {
    pub id: String,
    pub sensor_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_role: Option<String>,
    pub label: String,
    pub show_unit: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warn_at: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crit_at: Option<f64>,
}

impl Default for HudSensorItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            sensor_id: String::new(),
            auto_role: None,
            label: String::new(),
            show_unit: true,
            warn_at: None,
            crit_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudFpsOptions {
    pub show_fps: bool,
    pub show_avg: bool,
    pub show_min: bool,
    pub show_max: bool,
    pub show_low1: bool,
    pub show_low01: bool,
    pub show_frametime: bool,
    pub show_api: bool,
    pub show_process: bool,
    pub graph_mode: String, // "none" | "line" | "bars"
    pub compact_row: bool,
}

impl Default for HudFpsOptions {
    fn default() -> Self {
        Self {
            show_fps: true,
            show_avg: false,
            show_min: false,
            show_max: false,
            show_low1: true,
            show_low01: false,
            show_frametime: true,
            show_api: true,
            show_process: false,
            graph_mode: "line".into(),
            compact_row: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudHardwareOptions {
    pub category: String, // "cpu" | "gpu" | "ram" | "board" | "custom"
    pub layout: String,   // "row" | "grid" | "list"
    pub items: Vec<HudSensorItem>,
}

impl Default for HudHardwareOptions {
    fn default() -> Self {
        Self {
            category: "cpu".into(),
            layout: "row".into(),
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudGraphOptions {
    pub source: String, // "frametime" | "sensor"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sensor_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_role: Option<String>,
    pub mode: String, // "line" | "sparkline" | "bar"
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

impl Default for HudGraphOptions {
    fn default() -> Self {
        Self {
            source: "frametime".into(),
            sensor_id: None,
            auto_role: None,
            mode: "line".into(),
            label: "Frametime".into(),
            color: None,
            min: None,
            max: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudSystemOptions {
    pub show_clock: bool,
    pub show_session_timer: bool,
    pub show_process: bool,
    pub show_api: bool,
}

impl Default for HudSystemOptions {
    fn default() -> Self {
        Self {
            show_clock: true,
            show_session_timer: true,
            show_process: true,
            show_api: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudWidget {
    pub id: String,
    pub kind: String, // "fps" | "hardware" | "graph" | "system"
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_override: Option<HudWidgetStyleOverride>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<HudFpsOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hardware: Option<HudHardwareOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graph: Option<HudGraphOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<HudSystemOptions>,
}

impl Default for HudWidget {
    fn default() -> Self {
        Self {
            id: "w-1".into(),
            kind: "fps".into(),
            title: "FPS".into(),
            x: 16.0,
            y: 16.0,
            w: 240.0,
            h: 96.0,
            style_override: None,
            fps: None,
            hardware: None,
            graph: None,
            system: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudScene {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    pub style: HudStyle,
    pub widgets: Vec<HudWidget>,
}

impl Default for HudScene {
    fn default() -> Self {
        Self {
            id: "scene-compact".into(),
            name: "Компактная строка".into(),
            preset: Some("compact".into()),
            style: HudStyle::default(),
            widgets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HudConfig {
    pub version: u32,
    pub visible: bool,
    pub edit_mode: bool,
    pub active_scene_id: String,
    pub monitor: String, // "primary" | "cursor" | monitor name
    pub anchor: String,  // "top-left" | "top-right" | "bottom-left" | "bottom-right" | "free"
    pub offset_x: f64,
    pub offset_y: f64,
    pub target_mode: String, // "auto" | "pinned"
    pub pinned_process: Option<String>,
    pub ignored_processes: Vec<String>,
    pub scenes: Vec<HudScene>,
}

impl Default for HudConfig {
    fn default() -> Self {
        let scenes = builtin_scenes();
        let active_scene_id = scenes
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| "preset-compact".into());
        Self {
            version: 1,
            visible: false,
            edit_mode: false,
            active_scene_id,
            monitor: "primary".into(),
            anchor: "top-left".into(),
            offset_x: 16.0,
            offset_y: 16.0,
            target_mode: "auto".into(),
            pinned_process: None,
            ignored_processes: Vec::new(),
            scenes,
        }
    }
}

fn sensor_item(id: &str, auto_role: &str, label: &str) -> HudSensorItem {
    HudSensorItem {
        id: id.into(),
        sensor_id: String::new(),
        auto_role: Some(auto_role.into()),
        label: label.into(),
        show_unit: true,
        warn_at: None,
        crit_at: None,
    }
}

pub fn builtin_scenes() -> Vec<HudScene> {
    let compact = HudScene {
        id: "preset-compact".into(),
        name: "Компактная строка".into(),
        preset: Some("compact".into()),
        style: HudStyle {
            font_size: 12.0,
            bg_opacity: 0.72,
            border_radius: 8.0,
            padding: 8.0,
            ..HudStyle::default()
        },
        widgets: vec![
            HudWidget {
                id: "w-compact-fps".into(),
                kind: "fps".into(),
                title: "FPS".into(),
                x: 0.0,
                y: 0.0,
                w: 224.0,
                h: 36.0,
                fps: Some(HudFpsOptions {
                    show_fps: true,
                    show_avg: false,
                    show_min: false,
                    show_max: false,
                    show_low1: true,
                    show_low01: false,
                    show_frametime: true,
                    show_api: false,
                    show_process: false,
                    graph_mode: "none".into(),
                    compact_row: true,
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-compact-cpu".into(),
                kind: "hardware".into(),
                title: "CPU".into(),
                x: 232.0,
                y: 0.0,
                w: 152.0,
                h: 36.0,
                hardware: Some(HudHardwareOptions {
                    category: "cpu".into(),
                    layout: "row".into(),
                    items: vec![
                        sensor_item("s-cpu-t", "cpu_temp", ""),
                        sensor_item("s-cpu-l", "cpu_load", ""),
                    ],
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-compact-gpu".into(),
                kind: "hardware".into(),
                title: "GPU".into(),
                x: 392.0,
                y: 0.0,
                w: 152.0,
                h: 36.0,
                hardware: Some(HudHardwareOptions {
                    category: "gpu".into(),
                    layout: "row".into(),
                    items: vec![
                        sensor_item("s-gpu-t", "gpu_temp", ""),
                        sensor_item("s-gpu-l", "gpu_load", ""),
                    ],
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-compact-ram".into(),
                kind: "hardware".into(),
                title: "RAM".into(),
                x: 552.0,
                y: 0.0,
                w: 112.0,
                h: 36.0,
                hardware: Some(HudHardwareOptions {
                    category: "ram".into(),
                    layout: "row".into(),
                    items: vec![sensor_item("s-ram-u", "ram_used", "")],
                }),
                ..HudWidget::default()
            },
        ],
    };

    let classic = HudScene {
        id: "preset-classic".into(),
        name: "Классический FPS Monitor".into(),
        preset: Some("classic".into()),
        style: HudStyle::default(),
        widgets: vec![
            HudWidget {
                id: "w-classic-fps".into(),
                kind: "fps".into(),
                title: "FPS".into(),
                x: 0.0,
                y: 0.0,
                w: 256.0,
                h: 104.0,
                fps: Some(HudFpsOptions {
                    show_fps: true,
                    show_avg: true,
                    show_min: false,
                    show_max: false,
                    show_low1: true,
                    show_low01: false,
                    show_frametime: true,
                    show_api: true,
                    show_process: true,
                    graph_mode: "line".into(),
                    compact_row: false,
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-classic-cpu".into(),
                kind: "hardware".into(),
                title: "CPU".into(),
                x: 0.0,
                y: 112.0,
                w: 256.0,
                h: 48.0,
                hardware: Some(HudHardwareOptions {
                    category: "cpu".into(),
                    layout: "row".into(),
                    items: vec![
                        sensor_item("c-cpu-t", "cpu_temp", ""),
                        sensor_item("c-cpu-l", "cpu_load", ""),
                        sensor_item("c-cpu-p", "cpu_power", ""),
                    ],
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-classic-gpu".into(),
                kind: "hardware".into(),
                title: "GPU".into(),
                x: 0.0,
                y: 168.0,
                w: 256.0,
                h: 48.0,
                hardware: Some(HudHardwareOptions {
                    category: "gpu".into(),
                    layout: "row".into(),
                    items: vec![
                        sensor_item("c-gpu-t", "gpu_temp", ""),
                        sensor_item("c-gpu-l", "gpu_load", ""),
                        sensor_item("c-gpu-p", "gpu_power", ""),
                    ],
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-classic-mem".into(),
                kind: "hardware".into(),
                title: "RAM / VRAM".into(),
                x: 0.0,
                y: 224.0,
                w: 256.0,
                h: 48.0,
                hardware: Some(HudHardwareOptions {
                    category: "ram".into(),
                    layout: "row".into(),
                    items: vec![
                        sensor_item("c-ram-u", "ram_used", "RAM"),
                        sensor_item("c-vram-u", "vram_used", "VRAM"),
                    ],
                }),
                ..HudWidget::default()
            },
        ],
    };

    let detailed = HudScene {
        id: "preset-full".into(),
        name: "Полный разбор".into(),
        preset: Some("full".into()),
        style: HudStyle {
            font_size: 11.5,
            bg_opacity: 0.78,
            ..HudStyle::default()
        },
        widgets: vec![
            HudWidget {
                id: "w-full-fps".into(),
                kind: "fps".into(),
                title: "Производительность".into(),
                x: 0.0,
                y: 0.0,
                w: 312.0,
                h: 136.0,
                fps: Some(HudFpsOptions {
                    show_fps: true,
                    show_avg: true,
                    show_min: true,
                    show_max: true,
                    show_low1: true,
                    show_low01: true,
                    show_frametime: true,
                    show_api: true,
                    show_process: true,
                    graph_mode: "bars".into(),
                    compact_row: false,
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-full-cpu".into(),
                kind: "hardware".into(),
                title: "CPU".into(),
                x: 0.0,
                y: 144.0,
                w: 312.0,
                h: 56.0,
                hardware: Some(HudHardwareOptions {
                    category: "cpu".into(),
                    layout: "grid".into(),
                    items: vec![
                        sensor_item("f-cpu-t", "cpu_temp", ""),
                        sensor_item("f-cpu-l", "cpu_load", ""),
                        sensor_item("f-cpu-c", "cpu_clock", ""),
                        sensor_item("f-cpu-p", "cpu_power", ""),
                        sensor_item("f-cpu-fan", "cpu_fan", ""),
                    ],
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-full-gpu".into(),
                kind: "hardware".into(),
                title: "GPU".into(),
                x: 0.0,
                y: 208.0,
                w: 312.0,
                h: 56.0,
                hardware: Some(HudHardwareOptions {
                    category: "gpu".into(),
                    layout: "grid".into(),
                    items: vec![
                        sensor_item("f-gpu-t", "gpu_temp", ""),
                        sensor_item("f-gpu-l", "gpu_load", ""),
                        sensor_item("f-gpu-c", "gpu_clock", ""),
                        sensor_item("f-gpu-p", "gpu_power", ""),
                        sensor_item("f-gpu-fan", "gpu_fan", ""),
                    ],
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-full-ram".into(),
                kind: "hardware".into(),
                title: "Память".into(),
                x: 0.0,
                y: 272.0,
                w: 312.0,
                h: 48.0,
                hardware: Some(HudHardwareOptions {
                    category: "ram".into(),
                    layout: "row".into(),
                    items: vec![
                        sensor_item("f-ram-u", "ram_used", "RAM"),
                        sensor_item("f-ram-l", "ram_load", ""),
                        sensor_item("f-vram-u", "vram_used", "VRAM"),
                    ],
                }),
                ..HudWidget::default()
            },
            HudWidget {
                id: "w-full-sys".into(),
                kind: "system".into(),
                title: "Сессия".into(),
                x: 0.0,
                y: 328.0,
                w: 312.0,
                h: 36.0,
                system: Some(HudSystemOptions {
                    show_clock: true,
                    show_session_timer: true,
                    show_process: true,
                    show_api: true,
                }),
                ..HudWidget::default()
            },
        ],
    };

    vec![compact, classic, detailed]
}

pub fn sanitize(mut cfg: HudConfig) -> HudConfig {
    if cfg.scenes.is_empty() {
        cfg.scenes = builtin_scenes();
    }
    if !cfg.scenes.iter().any(|s| s.id == cfg.active_scene_id) {
        cfg.active_scene_id = cfg.scenes[0].id.clone();
    }
    if !matches!(
        cfg.anchor.as_str(),
        "top-left" | "top-right" | "bottom-left" | "bottom-right" | "free"
    ) {
        cfg.anchor = "top-left".into();
    }
    if !matches!(cfg.target_mode.as_str(), "auto" | "pinned") {
        cfg.target_mode = "auto".into();
    }
    for scene in &mut cfg.scenes {
        scene.style.scale = scene.style.scale.clamp(0.6, 2.0);
        scene.style.font_size = scene.style.font_size.clamp(9.0, 28.0);
        scene.style.bg_opacity = scene.style.bg_opacity.clamp(0.0, 1.0);
        scene.style.border_radius = scene.style.border_radius.clamp(0.0, 24.0);
        scene.style.padding = scene.style.padding.clamp(2.0, 24.0);
        scene.style.border_opacity = scene.style.border_opacity.clamp(0.0, 1.0);
    }
    cfg
}

pub fn load(root: &Path) -> HudConfig {
    let path = root.join(FILE_NAME);
    let Ok(raw) = fs::read_to_string(&path) else {
        return HudConfig::default();
    };
    match serde_json::from_str::<HudConfig>(&raw) {
        Ok(cfg) => sanitize(cfg),
        Err(_) => HudConfig::default(),
    }
}

pub fn save(root: &Path, cfg: &HudConfig) -> Result<(), String> {
    let _ = fs::create_dir_all(root);
    let path = root.join(FILE_NAME);
    let tmp = root.join(format!("{FILE_NAME}.tmp"));
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("hud.json serialize: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("hud.json write: {e}"))?;
    fs::rename(&tmp, &path).or_else(|_| {
        fs::copy(&tmp, &path).map_err(|e| format!("hud.json copy: {e}"))?;
        let _ = fs::remove_file(&tmp);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::{load, sanitize, save, HudConfig};

    #[test]
    fn hud_config_roundtrips_through_json_on_disk() {
        let dir = std::env::temp_dir().join(format!(
            "lumen_hud_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        let mut cfg = HudConfig::default();
        assert_eq!(cfg.scenes.len(), 3);
        cfg.visible = true;
        cfg.anchor = "top-right".into();
        cfg.ignored_processes = vec!["launcher.exe".into()];
        save(&dir, &cfg).expect("save hud.json");

        let loaded = load(&dir);
        assert_eq!(loaded, cfg);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_repairs_invalid_anchor_and_empty_scenes() {
        let mut cfg = HudConfig::default();
        cfg.scenes.clear();
        cfg.anchor = "mars".into();
        cfg.target_mode = "invalid".into();
        let fixed = sanitize(cfg);
        assert_eq!(fixed.scenes.len(), 3);
        assert_eq!(fixed.anchor, "top-left");
        assert_eq!(fixed.target_mode, "auto");
        assert_eq!(fixed.active_scene_id, fixed.scenes[0].id);
    }
}
