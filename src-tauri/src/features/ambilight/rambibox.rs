use std::path::PathBuf;

use serde::Deserialize;

use crate::features::ambilight::model::{
    AmbilightCaptureConfig, AmbilightColorConfig, AmbilightConfig, AmbilightDeviceConfig,
    AmbilightLayoutConfig, AmbilightMode, AmbilightStaticConfig, AmbilightZone, ColorOrder,
    MoodEffect, StartCorner,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RambiBoxSettings {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    device: Option<RambiBoxDevice>,
    #[serde(default)]
    layout: Option<RambiBoxLayout>,
    #[serde(default)]
    color: Option<RambiBoxColor>,
    #[serde(default)]
    capture: Option<RambiBoxCapture>,
    #[serde(default, rename = "static")]
    static_cfg: Option<RambiBoxStatic>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RambiBoxDevice {
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    baud_rate: Option<u32>,
    #[serde(default)]
    color_order: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RambiBoxZone {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    #[serde(default = "default_true")]
    enabled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RambiBoxLayout {
    #[serde(default)]
    zones: Option<Vec<RambiBoxZone>>,
    #[serde(default)]
    bottom: Option<u16>,
    #[serde(default)]
    right: Option<u16>,
    #[serde(default)]
    top: Option<u16>,
    #[serde(default)]
    left: Option<u16>,
    #[serde(default)]
    start_corner: Option<String>,
    #[serde(default)]
    clockwise: Option<bool>,
    #[serde(default)]
    depth_horizontal: Option<f32>,
    #[serde(default)]
    depth_vertical: Option<f32>,
    #[serde(default)]
    offset: Option<u16>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RambiBoxColor {
    #[serde(default)]
    brightness: Option<f32>,
    #[serde(default)]
    saturation: Option<f32>,
    #[serde(default)]
    gamma: Option<f32>,
    #[serde(default)]
    hue_shift: Option<f32>,
    #[serde(default)]
    white_r: Option<f32>,
    #[serde(default)]
    white_g: Option<f32>,
    #[serde(default)]
    white_b: Option<f32>,
    #[serde(default)]
    min_brightness: Option<f32>,
    #[serde(default)]
    dark_threshold: Option<f32>,
    #[serde(default)]
    smoothing_ms: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RambiBoxCapture {
    #[serde(default)]
    max_fps: Option<u8>,
    #[serde(default)]
    black_bar_detection: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RambiBoxStatic {
    #[serde(default)]
    color: Option<u32>,
    #[serde(default)]
    mood_effect: Option<String>,
    #[serde(default)]
    mood_speed: Option<f32>,
}

fn default_true() -> bool {
    true
}

pub fn default_rambibox_settings_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let candidate = PathBuf::from(appdata).join("RambiBox").join("settings.json");
            if candidate.exists() {
                return Some(candidate);
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let candidate = PathBuf::from(local).join("RambiBox").join("settings.json");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn parse_rambibox_json(raw: &str) -> Result<AmbilightConfig, String> {
    let parsed: RambiBoxSettings = serde_json::from_str(raw)
        .map_err(|err| format!("Не удалось разобрать конфиг RambiBox: {err}"))?;

    let mut cfg = AmbilightConfig::default();

    if let Some(enabled) = parsed.enabled {
        cfg.enabled = enabled;
    }

    if let Some(mode) = parsed.mode.as_deref() {
        cfg.mode = match mode.trim().to_ascii_lowercase().as_str() {
            "static" | "staticcolor" | "static_color" => AmbilightMode::Static,
            "mood" | "moodlight" | "mood_light" => AmbilightMode::Mood,
            _ => AmbilightMode::Ambilight,
        };
    }

    if let Some(dev) = parsed.device {
        cfg.device = AmbilightDeviceConfig {
            port: dev.port.unwrap_or_default(),
            baud_rate: dev.baud_rate.unwrap_or(115_200),
            color_order: parse_color_order(dev.color_order.as_deref()),
        };
    }

    if let Some(lay) = parsed.layout {
        let custom_zones = lay.zones.and_then(|zs| {
            let out: Vec<AmbilightZone> = zs
                .into_iter()
                .map(|z| {
                    AmbilightZone {
                        left: z.left,
                        top: z.top,
                        right: z.right,
                        bottom: z.bottom,
                        enabled: z.enabled,
                    }
                    .normalized()
                })
                .collect();
            if out.is_empty() {
                None
            } else {
                Some(out)
            }
        });
        cfg.layout = AmbilightLayoutConfig {
            bottom: lay.bottom.unwrap_or(cfg.layout.bottom),
            right: lay.right.unwrap_or(cfg.layout.right),
            top: lay.top.unwrap_or(cfg.layout.top),
            left: lay.left.unwrap_or(cfg.layout.left),
            start_corner: parse_start_corner(lay.start_corner.as_deref()),
            clockwise: lay.clockwise.unwrap_or(false),
            skip_start: lay.offset.unwrap_or(0),
            depth_horizontal: lay.depth_horizontal.unwrap_or(cfg.layout.depth_horizontal),
            depth_vertical: lay.depth_vertical.unwrap_or(cfg.layout.depth_vertical),
            custom_zones,
        };
    }

    if let Some(col) = parsed.color {
        cfg.color = AmbilightColorConfig {
            brightness: col.brightness.unwrap_or(1.0),
            saturation: col.saturation.unwrap_or(1.3),
            gamma: col.gamma.unwrap_or(1.0),
            hue_shift: col.hue_shift.unwrap_or(0.0),
            smoothing_ms: col.smoothing_ms.unwrap_or(100),
            dark_threshold: col.dark_threshold.unwrap_or(0.039),
            min_brightness: col.min_brightness.unwrap_or(0.0),
            white_r: col.white_r.unwrap_or(1.0),
            white_g: col.white_g.unwrap_or(1.0),
            white_b: col.white_b.unwrap_or(1.0),
        };
    }

    if let Some(cap) = parsed.capture {
        cfg.capture = AmbilightCaptureConfig {
            max_fps: cap.max_fps.unwrap_or(30),
            black_bar_detection: cap.black_bar_detection.unwrap_or(true),
        };
    }

    if let Some(st) = parsed.static_cfg {
        let color = st
            .color
            .map(|packed| {
                [
                    ((packed >> 16) & 0xFF) as u8,
                    ((packed >> 8) & 0xFF) as u8,
                    (packed & 0xFF) as u8,
                ]
            })
            .unwrap_or(cfg.static_cfg.color);
        cfg.static_cfg = AmbilightStaticConfig {
            color,
            mood_effect: parse_mood_effect(st.mood_effect.as_deref()),
            mood_speed: st.mood_speed.unwrap_or(1.0),
        };
    }

    Ok(cfg.normalized())
}

fn parse_color_order(raw: Option<&str>) -> ColorOrder {
    match raw.unwrap_or("RGB").trim().to_ascii_uppercase().as_str() {
        "RBG" => ColorOrder::Rbg,
        "GRB" => ColorOrder::Grb,
        "GBR" => ColorOrder::Gbr,
        "BRG" => ColorOrder::Brg,
        "BGR" => ColorOrder::Bgr,
        _ => ColorOrder::Rgb,
    }
}

fn parse_start_corner(raw: Option<&str>) -> StartCorner {
    match raw.unwrap_or("BottomRight").trim().to_ascii_lowercase().as_str() {
        "bottomleft" | "bottom_left" => StartCorner::BottomLeft,
        "topright" | "top_right" => StartCorner::TopRight,
        "topleft" | "top_left" => StartCorner::TopLeft,
        _ => StartCorner::BottomRight,
    }
}

fn parse_mood_effect(raw: Option<&str>) -> MoodEffect {
    match raw.unwrap_or("ColorCycle").trim().to_ascii_lowercase().as_str() {
        "breathing" | "breathe" | "pulse" => MoodEffect::Breathing,
        "rainbowwave" | "rainbow_wave" | "rainbow" => MoodEffect::RainbowWave,
        "warmfire" | "warm_fire" | "fire" | "candle" => MoodEffect::WarmFire,
        "oceancalm" | "ocean_calm" | "ocean" | "aurora" => MoodEffect::OceanCalm,
        _ => MoodEffect::ColorCycle,
    }
}
