use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbilightMode {
    Ambilight,
    Static,
    Mood,
}

impl Default for AmbilightMode {
    fn default() -> Self {
        Self::Ambilight
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartCorner {
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
}

impl Default for StartCorner {
    fn default() -> Self {
        Self::BottomRight
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ColorOrder {
    Rgb,
    Rbg,
    Grb,
    Gbr,
    Brg,
    Bgr,
}

impl Default for ColorOrder {
    fn default() -> Self {
        Self::Rgb
    }
}

impl ColorOrder {
    pub fn reorder(self, rgb: [u8; 3]) -> [u8; 3] {
        let [r, g, b] = rgb;
        match self {
            Self::Rgb => [r, g, b],
            Self::Rbg => [r, b, g],
            Self::Grb => [g, r, b],
            Self::Gbr => [g, b, r],
            Self::Brg => [b, r, g],
            Self::Bgr => [b, g, r],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoodEffect {
    ColorCycle,
    Breathing,
    RainbowWave,
    WarmFire,
    OceanCalm,
}

impl Default for MoodEffect {
    fn default() -> Self {
        Self::ColorCycle
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightZone {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl AmbilightZone {
    pub fn normalized(&self) -> Self {
        let l = if self.left.is_finite() { self.left.clamp(0.0, 1.0) } else { 0.0 };
        let t = if self.top.is_finite() { self.top.clamp(0.0, 1.0) } else { 0.0 };
        let r = if self.right.is_finite() { self.right.clamp(0.0, 1.0) } else { 1.0 };
        let b = if self.bottom.is_finite() { self.bottom.clamp(0.0, 1.0) } else { 1.0 };
        Self {
            left: l.min(r),
            top: t.min(b),
            right: r.max(l),
            bottom: b.max(t),
            enabled: self.enabled,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightDeviceConfig {
    #[serde(default)]
    pub port: String,
    #[serde(default = "default_baud_rate")]
    pub baud_rate: u32,
    #[serde(default)]
    pub color_order: ColorOrder,
}

impl Default for AmbilightDeviceConfig {
    fn default() -> Self {
        Self {
            port: String::new(),
            baud_rate: default_baud_rate(),
            color_order: ColorOrder::Rgb,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightLayoutConfig {
    #[serde(default = "default_bottom")]
    pub bottom: u16,
    #[serde(default = "default_side")]
    pub right: u16,
    #[serde(default = "default_top")]
    pub top: u16,
    #[serde(default = "default_side")]
    pub left: u16,
    #[serde(default)]
    pub start_corner: StartCorner,
    #[serde(default)]
    pub clockwise: bool,
    #[serde(default)]
    pub skip_start: u16,
    #[serde(default = "default_depth_h")]
    pub depth_horizontal: f32,
    #[serde(default = "default_depth_v")]
    pub depth_vertical: f32,
    /// Точные зоны, импортированные из конфига RambiBox (если пользователь не перестраивал ленту вручную).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_zones: Option<Vec<AmbilightZone>>,
}

impl Default for AmbilightLayoutConfig {
    fn default() -> Self {
        Self {
            bottom: default_bottom(),
            right: default_side(),
            top: default_top(),
            left: default_side(),
            start_corner: StartCorner::BottomRight,
            clockwise: false,
            skip_start: 0,
            depth_horizontal: default_depth_h(),
            depth_vertical: default_depth_v(),
            custom_zones: None,
        }
    }
}

impl AmbilightLayoutConfig {
    pub fn total_leds(&self) -> usize {
        if let Some(zones) = &self.custom_zones {
            return zones.len();
        }
        self.bottom as usize
            + self.right as usize
            + self.top as usize
            + self.left as usize
            + self.skip_start as usize
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightColorConfig {
    #[serde(default = "default_one")]
    pub brightness: f32,
    #[serde(default = "default_saturation")]
    pub saturation: f32,
    #[serde(default = "default_one")]
    pub gamma: f32,
    #[serde(default)]
    pub hue_shift: f32,
    #[serde(default = "default_smoothing_ms")]
    pub smoothing_ms: u32,
    #[serde(default = "default_dark_threshold")]
    pub dark_threshold: f32,
    #[serde(default)]
    pub min_brightness: f32,
    #[serde(default = "default_one")]
    pub white_r: f32,
    #[serde(default = "default_one")]
    pub white_g: f32,
    #[serde(default = "default_one")]
    pub white_b: f32,
}

impl Default for AmbilightColorConfig {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            saturation: default_saturation(),
            gamma: 1.0,
            hue_shift: 0.0,
            smoothing_ms: default_smoothing_ms(),
            dark_threshold: default_dark_threshold(),
            min_brightness: 0.0,
            white_r: 1.0,
            white_g: 1.0,
            white_b: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightStaticConfig {
    #[serde(default = "default_static_color")]
    pub color: [u8; 3],
    #[serde(default)]
    pub mood_effect: MoodEffect,
    #[serde(default = "default_one")]
    pub mood_speed: f32,
}

impl Default for AmbilightStaticConfig {
    fn default() -> Self {
        Self {
            color: default_static_color(),
            mood_effect: MoodEffect::ColorCycle,
            mood_speed: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightCaptureConfig {
    #[serde(default = "default_max_fps")]
    pub max_fps: u8,
    #[serde(default = "default_true")]
    pub black_bar_detection: bool,
}

impl Default for AmbilightCaptureConfig {
    fn default() -> Self {
        Self {
            max_fps: default_max_fps(),
            black_bar_detection: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub mode: AmbilightMode,
    #[serde(default)]
    pub device: AmbilightDeviceConfig,
    #[serde(default)]
    pub layout: AmbilightLayoutConfig,
    #[serde(default)]
    pub color: AmbilightColorConfig,
    #[serde(default)]
    pub static_cfg: AmbilightStaticConfig,
    #[serde(default)]
    pub capture: AmbilightCaptureConfig,
}

impl Default for AmbilightConfig {
    fn default() -> Self {
        Self {
            version: default_version(),
            enabled: false,
            mode: AmbilightMode::Ambilight,
            device: AmbilightDeviceConfig::default(),
            layout: AmbilightLayoutConfig::default(),
            color: AmbilightColorConfig::default(),
            static_cfg: AmbilightStaticConfig::default(),
            capture: AmbilightCaptureConfig::default(),
        }
    }
}

impl AmbilightConfig {
    pub fn normalized(mut self) -> Self {
        self.version = 1;
        self.device.port = self.device.port.trim().to_string();
        if self.device.baud_rate == 0 {
            self.device.baud_rate = default_baud_rate();
        }
        self.device.baud_rate = self.device.baud_rate.clamp(9_600, 2_000_000);

        self.layout.bottom = self.layout.bottom.min(500);
        self.layout.right = self.layout.right.min(500);
        self.layout.top = self.layout.top.min(500);
        self.layout.left = self.layout.left.min(500);
        self.layout.skip_start = self.layout.skip_start.min(200);
        self.layout.depth_horizontal = clamp_finite(self.layout.depth_horizontal, 0.02, 0.4, default_depth_h());
        self.layout.depth_vertical = clamp_finite(self.layout.depth_vertical, 0.02, 0.4, default_depth_v());
        if let Some(zones) = self.layout.custom_zones.take() {
            let cleaned: Vec<AmbilightZone> = zones.into_iter().take(1500).map(|z| z.normalized()).collect();
            if !cleaned.is_empty() {
                self.layout.custom_zones = Some(cleaned);
            }
        }

        self.color.brightness = clamp_finite(self.color.brightness, 0.0, 1.0, 1.0);
        self.color.saturation = clamp_finite(self.color.saturation, 0.0, 2.5, default_saturation());
        self.color.gamma = clamp_finite(self.color.gamma, 0.5, 3.5, 1.0);
        self.color.hue_shift = clamp_finite(self.color.hue_shift, -180.0, 180.0, 0.0);
        self.color.smoothing_ms = self.color.smoothing_ms.min(1000);
        self.color.dark_threshold = clamp_finite(self.color.dark_threshold, 0.0, 0.3, default_dark_threshold());
        self.color.min_brightness = clamp_finite(self.color.min_brightness, 0.0, 0.5, 0.0);
        self.color.white_r = clamp_finite(self.color.white_r, 0.0, 1.0, 1.0);
        self.color.white_g = clamp_finite(self.color.white_g, 0.0, 1.0, 1.0);
        self.color.white_b = clamp_finite(self.color.white_b, 0.0, 1.0, 1.0);

        self.static_cfg.mood_speed = clamp_finite(self.static_cfg.mood_speed, 0.1, 5.0, 1.0);
        self.capture.max_fps = if self.capture.max_fps == 0 {
            30
        } else {
            self.capture.max_fps.clamp(5, 60)
        };
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightPortInfo {
    pub name: String,
    pub label: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub is_ch340: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightLiveSnapshot {
    pub connected: bool,
    pub port: Option<String>,
    pub fps: f32,
    pub capture_ms: f32,
    pub error: Option<String>,
    pub port_busy: bool,
    pub conflict_process: Option<String>,
    pub rambibox_detected: bool,
    pub led_count: usize,
    pub zones: Vec<AmbilightZone>,
    pub config: AmbilightConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbilightFrameEvent {
    pub led_count: usize,
    /// Плоский массив RGB в base64 (3 байта на диод).
    pub rgb_b64: String,
    pub fps: f32,
    pub capture_ms: f32,
    pub ts: u64,
}

fn clamp_finite(val: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback
    }
}

fn default_true() -> bool {
    true
}

fn default_version() -> u32 {
    1
}

fn default_baud_rate() -> u32 {
    115_200
}

fn default_bottom() -> u16 {
    30
}

fn default_top() -> u16 {
    30
}

fn default_side() -> u16 {
    16
}

fn default_depth_h() -> f32 {
    0.06
}

fn default_depth_v() -> f32 {
    0.0437
}

fn default_one() -> f32 {
    1.0
}

fn default_saturation() -> f32 {
    1.3
}

fn default_smoothing_ms() -> u32 {
    100
}

fn default_dark_threshold() -> f32 {
    0.039
}

fn default_static_color() -> [u8; 3] {
    [0, 255, 0]
}

fn default_max_fps() -> u8 {
    30
}
