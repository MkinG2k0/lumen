use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const CANVAS_W: f32 = 320.0;
pub const CANVAS_H: f32 = 200.0;
pub const FRAME_W: usize = 80;
pub const FRAME_H: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RgbTopology {
    Linear,
    Ring,
    Matrix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RgbTransportKind {
    Openrgb,
    Wled,
    Virtual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RgbEffectKind {
    RainbowWave,
    AuroraPlasma,
    ScreenAmbilight,
    ThermalPulse,
    MeteorRain,
    GradientStatic,
    SolidColor,
}

impl Default for RgbEffectKind {
    fn default() -> Self {
        Self::RainbowWave
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RgbTempSource {
    Cpu,
    Gpu,
    Max,
}

impl Default for RgbTempSource {
    fn default() -> Self {
        Self::Max
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbPlacement {
    pub device_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub rotation_deg: f32,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_hundred")]
    pub brightness: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topology_override: Option<RgbTopology>,
}

fn default_true() -> bool {
    true
}

fn default_hundred() -> u8 {
    100
}

fn default_master_brightness() -> u8 {
    85
}

fn default_fps() -> u8 {
    30
}

fn default_one() -> f32 {
    1.0
}

fn default_angle() -> f32 {
    45.0
}

fn default_primary() -> [u8; 3] {
    [0, 229, 255]
}

fn default_secondary() -> [u8; 3] {
    [168, 85, 247]
}

fn default_accent() -> [u8; 3] {
    [244, 63, 94]
}

fn default_sat_boost() -> f32 {
    1.3
}

fn default_smoothing() -> f32 {
    0.65
}

fn default_openrgb_host() -> String {
    "127.0.0.1".into()
}

fn default_openrgb_port() -> u16 {
    6742
}

fn default_wled_port() -> u16 {
    21324
}

fn default_wled_leds() -> u16 {
    60
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbEffectParams {
    #[serde(default)]
    pub kind: RgbEffectKind,
    #[serde(default = "default_one")]
    pub speed: f32,
    #[serde(default = "default_one")]
    pub scale: f32,
    #[serde(default = "default_angle")]
    pub angle_deg: f32,
    #[serde(default = "default_primary")]
    pub primary_color: [u8; 3],
    #[serde(default = "default_secondary")]
    pub secondary_color: [u8; 3],
    #[serde(default = "default_accent")]
    pub accent_color: [u8; 3],
    #[serde(default)]
    pub temp_source: RgbTempSource,
    #[serde(default = "default_sat_boost")]
    pub saturation_boost: f32,
    #[serde(default = "default_smoothing")]
    pub smoothing: f32,
}

impl Default for RgbEffectParams {
    fn default() -> Self {
        Self {
            kind: RgbEffectKind::RainbowWave,
            speed: 1.0,
            scale: 1.0,
            angle_deg: 45.0,
            primary_color: default_primary(),
            secondary_color: default_secondary(),
            accent_color: default_accent(),
            temp_source: RgbTempSource::Max,
            saturation_boost: 1.3,
            smoothing: 0.65,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRgbLink {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub auto_launch: bool,
    #[serde(default = "default_openrgb_host")]
    pub host: String,
    #[serde(default = "default_openrgb_port")]
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe_path: Option<String>,
    #[serde(default)]
    pub zone_sizes: BTreeMap<String, u16>,
}

impl Default for OpenRgbLink {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_launch: true,
            host: default_openrgb_host(),
            port: default_openrgb_port(),
            exe_path: None,
            zone_sizes: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WledEndpoint {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default = "default_wled_port")]
    pub port: u16,
    #[serde(default = "default_wled_leds")]
    pub led_count: u16,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_true")]
    pub master_enabled: bool,
    #[serde(default = "default_master_brightness")]
    pub master_brightness: u8,
    #[serde(default = "default_fps")]
    pub fps: u8,
    #[serde(default)]
    pub blackout_on_exit: bool,
    #[serde(default = "default_true")]
    pub virtual_rig: bool,
    #[serde(default)]
    pub openrgb: OpenRgbLink,
    #[serde(default)]
    pub wled: Vec<WledEndpoint>,
    #[serde(default)]
    pub active_effect: RgbEffectParams,
    #[serde(default)]
    pub placements: BTreeMap<String, RgbPlacement>,
}

impl Default for RgbConfig {
    fn default() -> Self {
        Self {
            version: 1,
            master_enabled: true,
            master_brightness: 85,
            fps: 30,
            blackout_on_exit: false,
            virtual_rig: true,
            openrgb: OpenRgbLink::default(),
            wled: Vec::new(),
            active_effect: RgbEffectParams::default(),
            placements: BTreeMap::new(),
        }
    }
}

fn finite_or(val: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val
    } else {
        fallback
    }
}

impl RgbPlacement {
    pub fn normalized(mut self, fallback_id: &str) -> Self {
        if self.device_id.trim().is_empty() {
            self.device_id = fallback_id.to_string();
        }
        self.x = finite_or(self.x, CANVAS_W * 0.5).clamp(0.0, CANVAS_W);
        self.y = finite_or(self.y, CANVAS_H * 0.5).clamp(0.0, CANVAS_H);
        self.width = finite_or(self.width, 48.0).clamp(12.0, CANVAS_W);
        self.height = finite_or(self.height, 48.0).clamp(12.0, CANVAS_H);
        self.scale = finite_or(self.scale, 1.0).clamp(0.25, 3.0);
        self.rotation_deg = finite_or(self.rotation_deg, 0.0).rem_euclid(360.0);
        self.brightness = self.brightness.min(100);
        self
    }
}

impl RgbEffectParams {
    pub fn normalized(mut self) -> Self {
        self.speed = finite_or(self.speed, 1.0).clamp(0.1, 5.0);
        self.scale = finite_or(self.scale, 1.0).clamp(0.2, 4.0);
        self.angle_deg = finite_or(self.angle_deg, 45.0).rem_euclid(360.0);
        self.saturation_boost = finite_or(self.saturation_boost, 1.3).clamp(0.5, 2.5);
        self.smoothing = finite_or(self.smoothing, 0.65).clamp(0.0, 0.95);
        self
    }
}

impl OpenRgbLink {
    pub fn normalized(mut self) -> Self {
        let host = self.host.trim();
        self.host = if host.is_empty() {
            default_openrgb_host()
        } else {
            host.to_string()
        };
        if self.port == 0 {
            self.port = default_openrgb_port();
        }
        if let Some(path) = &self.exe_path {
            if path.trim().is_empty() {
                self.exe_path = None;
            }
        }
        self
    }
}

impl WledEndpoint {
    pub fn normalized(mut self, idx: usize) -> Self {
        if self.id.trim().is_empty() {
            self.id = format!("wled-{}", idx + 1);
        }
        if self.name.trim().is_empty() {
            self.name = format!("WLED {}", idx + 1);
        }
        self.host = self.host.trim().to_string();
        if self.port == 0 {
            self.port = default_wled_port();
        }
        self.led_count = self.led_count.clamp(1, 1500);
        self
    }
}

impl RgbConfig {
    pub fn normalized(mut self) -> Self {
        self.version = 1;
        self.master_brightness = self.master_brightness.min(100);
        self.fps = self.fps.clamp(10, 60);
        self.openrgb = self.openrgb.normalized();
        self.wled = self
            .wled
            .into_iter()
            .enumerate()
            .filter(|(_, w)| !w.host.trim().is_empty())
            .map(|(idx, w)| w.normalized(idx))
            .collect();
        self.active_effect = self.active_effect.normalized();
        let mut next_placements = BTreeMap::new();
        for (key, placement) in self.placements {
            let norm = placement.normalized(&key);
            next_placements.insert(key, norm);
        }
        self.placements = next_placements;
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbLedNode {
    pub index: u16,
    pub name: String,
    pub lx: f32,
    pub ly: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbZoneInfo {
    pub index: u16,
    pub name: String,
    pub leds_count: u16,
    pub leds_min: u16,
    pub leds_max: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbDevice {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub device_type: String,
    pub transport: RgbTransportKind,
    pub topology: RgbTopology,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix_cols: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix_rows: Option<u16>,
    pub has_direct_mode: bool,
    pub leds: Vec<RgbLedNode>,
    #[serde(default)]
    pub zones: Vec<RgbZoneInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbConflictApp {
    pub id: String,
    pub name: String,
    pub processes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbLiveSnapshot {
    pub ts: i64,
    pub config: RgbConfig,
    pub openrgb_connected: bool,
    #[serde(default)]
    pub openrgb_starting: bool,
    pub openrgb_version: Option<u32>,
    pub openrgb_exe_found: bool,
    pub openrgb_error: Option<String>,
    pub devices: Vec<RgbDevice>,
    pub conflicts: Vec<RgbConflictApp>,
    pub telemetry_temp_c: Option<f32>,
    pub telemetry_load_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbFrameEvent {
    pub width: u16,
    pub height: u16,
    pub rgb_b64: String,
    pub device_leds: BTreeMap<String, String>,
}

fn make_linear_nodes(count: u16, vertical: bool) -> Vec<RgbLedNode> {
    (0..count)
        .map(|i| {
            let t = if count <= 1 {
                0.5
            } else {
                i as f32 / (count - 1) as f32
            };
            RgbLedNode {
                index: i,
                name: format!("LED {}", i + 1),
                lx: if vertical { 0.5 } else { t },
                ly: if vertical { t } else { 0.5 },
            }
        })
        .collect()
}

fn make_ring_nodes(count: u16) -> Vec<RgbLedNode> {
    let n = count.max(1);
    (0..n)
        .map(|i| {
            let angle = -std::f32::consts::FRAC_PI_2
                + (i as f32 / n as f32) * std::f32::consts::TAU;
            RgbLedNode {
                index: i,
                name: format!("Ring LED {}", i + 1),
                lx: 0.5 + 0.42 * angle.cos(),
                ly: 0.5 + 0.42 * angle.sin(),
            }
        })
        .collect()
}

fn make_matrix_nodes(cols: u16, rows: u16) -> Vec<RgbLedNode> {
    let mut out = Vec::with_capacity((cols * rows) as usize);
    let mut idx = 0u16;
    for r in 0..rows {
        let ly = if rows <= 1 {
            0.5
        } else {
            r as f32 / (rows - 1) as f32
        };
        for c in 0..cols {
            let lx = if cols <= 1 {
                0.5
            } else {
                c as f32 / (cols - 1) as f32
            };
            out.push(RgbLedNode {
                index: idx,
                name: format!("Zone {}:{}", r + 1, c + 1),
                lx,
                ly,
            });
            idx += 1;
        }
    }
    out
}

pub fn virtual_rig_devices() -> (Vec<RgbDevice>, BTreeMap<String, RgbPlacement>) {
    let specs: Vec<(RgbDevice, RgbPlacement)> = vec![
        (
            RgbDevice {
                id: "virtual:fan-top".into(),
                name: "ARGB Fan 120 (Top)".into(),
                vendor: "Lumen Virtual".into(),
                device_type: "cooler".into(),
                transport: RgbTransportKind::Virtual,
                topology: RgbTopology::Ring,
                matrix_cols: None,
                matrix_rows: None,
                has_direct_mode: true,
                leds: make_ring_nodes(16),
                zones: Vec::new(),
            },
            RgbPlacement {
                device_id: "virtual:fan-top".into(),
                x: 52.0,
                y: 52.0,
                width: 52.0,
                height: 52.0,
                scale: 1.0,
                rotation_deg: 0.0,
                flip_x: false,
                flip_y: false,
                enabled: true,
                brightness: 100,
                topology_override: None,
            },
        ),
        (
            RgbDevice {
                id: "virtual:fan-bottom".into(),
                name: "ARGB Fan 120 (Bottom)".into(),
                vendor: "Lumen Virtual".into(),
                device_type: "cooler".into(),
                transport: RgbTransportKind::Virtual,
                topology: RgbTopology::Ring,
                matrix_cols: None,
                matrix_rows: None,
                has_direct_mode: true,
                leds: make_ring_nodes(16),
                zones: Vec::new(),
            },
            RgbPlacement {
                device_id: "virtual:fan-bottom".into(),
                x: 52.0,
                y: 124.0,
                width: 52.0,
                height: 52.0,
                scale: 1.0,
                rotation_deg: 0.0,
                flip_x: false,
                flip_y: false,
                enabled: true,
                brightness: 100,
                topology_override: None,
            },
        ),
        (
            RgbDevice {
                id: "virtual:ram-a2".into(),
                name: "DDR5 RGB (DIMM A2)".into(),
                vendor: "Lumen Virtual".into(),
                device_type: "dram".into(),
                transport: RgbTransportKind::Virtual,
                topology: RgbTopology::Linear,
                matrix_cols: None,
                matrix_rows: None,
                has_direct_mode: true,
                leds: make_linear_nodes(8, true),
                zones: Vec::new(),
            },
            RgbPlacement {
                device_id: "virtual:ram-a2".into(),
                x: 118.0,
                y: 66.0,
                width: 18.0,
                height: 68.0,
                scale: 1.0,
                rotation_deg: 0.0,
                flip_x: false,
                flip_y: false,
                enabled: true,
                brightness: 100,
                topology_override: None,
            },
        ),
        (
            RgbDevice {
                id: "virtual:ram-b2".into(),
                name: "DDR5 RGB (DIMM B2)".into(),
                vendor: "Lumen Virtual".into(),
                device_type: "dram".into(),
                transport: RgbTransportKind::Virtual,
                topology: RgbTopology::Linear,
                matrix_cols: None,
                matrix_rows: None,
                has_direct_mode: true,
                leds: make_linear_nodes(8, true),
                zones: Vec::new(),
            },
            RgbPlacement {
                device_id: "virtual:ram-b2".into(),
                x: 142.0,
                y: 66.0,
                width: 18.0,
                height: 68.0,
                scale: 1.0,
                rotation_deg: 0.0,
                flip_x: false,
                flip_y: false,
                enabled: true,
                brightness: 100,
                topology_override: None,
            },
        ),
        (
            RgbDevice {
                id: "virtual:gpu-bar".into(),
                name: "GPU ARGB Lightbar".into(),
                vendor: "Lumen Virtual".into(),
                device_type: "gpu".into(),
                transport: RgbTransportKind::Virtual,
                topology: RgbTopology::Linear,
                matrix_cols: None,
                matrix_rows: None,
                has_direct_mode: true,
                leds: make_linear_nodes(16, false),
                zones: Vec::new(),
            },
            RgbPlacement {
                device_id: "virtual:gpu-bar".into(),
                x: 164.0,
                y: 126.0,
                width: 96.0,
                height: 20.0,
                scale: 1.0,
                rotation_deg: 0.0,
                flip_x: false,
                flip_y: false,
                enabled: true,
                brightness: 100,
                topology_override: None,
            },
        ),
        (
            RgbDevice {
                id: "virtual:keyboard-tkl".into(),
                name: "RGB Keyboard TKL".into(),
                vendor: "Lumen Virtual".into(),
                device_type: "keyboard".into(),
                transport: RgbTransportKind::Virtual,
                topology: RgbTopology::Matrix,
                matrix_cols: Some(6),
                matrix_rows: Some(3),
                has_direct_mode: true,
                leds: make_matrix_nodes(6, 3),
                zones: Vec::new(),
            },
            RgbPlacement {
                device_id: "virtual:keyboard-tkl".into(),
                x: 204.0,
                y: 168.0,
                width: 104.0,
                height: 36.0,
                scale: 1.0,
                rotation_deg: 0.0,
                flip_x: false,
                flip_y: false,
                enabled: true,
                brightness: 100,
                topology_override: None,
            },
        ),
        (
            RgbDevice {
                id: "virtual:mouse-pro".into(),
                name: "RGB Gaming Mouse".into(),
                vendor: "Lumen Virtual".into(),
                device_type: "mouse".into(),
                transport: RgbTransportKind::Virtual,
                topology: RgbTopology::Linear,
                matrix_cols: None,
                matrix_rows: None,
                has_direct_mode: true,
                leds: make_linear_nodes(4, true),
                zones: Vec::new(),
            },
            RgbPlacement {
                device_id: "virtual:mouse-pro".into(),
                x: 286.0,
                y: 168.0,
                width: 28.0,
                height: 38.0,
                scale: 1.0,
                rotation_deg: 0.0,
                flip_x: false,
                flip_y: false,
                enabled: true,
                brightness: 100,
                topology_override: None,
            },
        ),
    ];

    let mut devices = Vec::with_capacity(specs.len());
    let mut placements = BTreeMap::new();
    for (dev, pl) in specs {
        placements.insert(dev.id.clone(), pl);
        devices.push(dev);
    }
    (devices, placements)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_out_of_range_and_nan_fields() {
        let mut cfg = RgbConfig::default();
        cfg.master_brightness = 250;
        cfg.fps = 2;
        cfg.active_effect.speed = -5.0;
        cfg.active_effect.scale = f32::NAN;
        cfg.placements.insert(
            "dev1".into(),
            RgbPlacement {
                device_id: "dev1".into(),
                x: -40.0,
                y: 999.0,
                width: 2.0,
                height: 500.0,
                scale: 0.0,
                rotation_deg: -90.0,
                flip_x: false,
                flip_y: false,
                enabled: true,
                brightness: 180,
                topology_override: None,
            },
        );
        let norm = cfg.normalized();
        assert_eq!(norm.master_brightness, 100);
        assert_eq!(norm.fps, 10);
        assert_eq!(norm.active_effect.speed, 0.1);
        assert_eq!(norm.active_effect.scale, 1.0);
        let p = &norm.placements["dev1"];
        assert_eq!(p.x, 0.0);
        assert_eq!(p.y, 200.0);
        assert_eq!(p.width, 12.0);
        assert_eq!(p.height, 200.0);
        assert_eq!(p.scale, 0.25);
        assert_eq!(p.rotation_deg, 270.0);
        assert_eq!(p.brightness, 100);
    }

    #[test]
    fn virtual_rig_builds_non_empty_devices_with_default_placements() {
        let (devices, placements) = virtual_rig_devices();
        assert!(devices.len() >= 5);
        for dev in &devices {
            assert!(!dev.leds.is_empty());
            assert!(placements.contains_key(&dev.id));
        }
    }
}
