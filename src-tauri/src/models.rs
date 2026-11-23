use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub text: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDto {
    pub id: String,
    pub kind: String,
    pub text: Option<String>,
    pub thumb: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDisk {
    pub id: String,
    pub kind: String,
    pub text: Option<String>,
    pub image_file: Option<String>,
    pub thumb_file: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
    pub hash: String,
}

#[derive(Debug, Clone)]
pub struct ClipStore {
    pub items: Vec<ClipDisk>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineStats {
    pub cpu: f32,
    pub cpu_temp: Option<f32>,
    pub cpu_watts: Option<f32>,
    pub cpu_mhz: u64,
    pub cores: Vec<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub gpu_name: String,
    pub gpu_load: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_mem_used: u64,
    pub gpu_mem_total: u64,
    pub gpu_mhz: u64,
    pub uptime_secs: u64,
}

impl MachineStats {
    pub fn empty() -> Self {
        Self {
            cpu: 0.0,
            cpu_temp: None,
            cpu_watts: None,
            cpu_mhz: 0,
            cores: Vec::new(),
            mem_used: 0,
            mem_total: 0,
            gpu_name: String::new(),
            gpu_load: None,
            gpu_temp: None,
            gpu_watts: None,
            gpu_mem_used: 0,
            gpu_mem_total: 0,
            gpu_mhz: 0,
            uptime_secs: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CaptureSession {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrResult {
    pub text: String,
    pub preview: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorStatus {
    pub running: bool,
    pub process_count: u32,
    pub memory_mb: u64,
    pub plan: Option<String>,
    pub subscription: Option<String>,
    pub auto_percent: Option<f64>,
    pub api_percent: Option<f64>,
    pub total_percent: Option<f64>,
    pub unlimited: Option<bool>,
    pub cycle_end: Option<String>,
    pub on_demand: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrokProduct {
    pub name: String,
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrokUsage {
    pub used_percent: f64,
    pub period_end: Option<String>,
    pub products: Vec<GrokProduct>,
    pub extra_usd: Option<f64>,
    pub extra_cap_usd: Option<f64>,
    pub credit_usd: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStatus {
    pub saved: bool,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub shortcut_error: Option<String>,
}

fn feature_on() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Features {
    #[serde(default = "feature_on")]
    pub clipboard: bool,
    #[serde(default = "feature_on")]
    pub load: bool,
    #[serde(default = "feature_on")]
    pub translate: bool,
    pub capture: bool,
    pub notes: bool,
    pub timer: bool,
    pub dropper: bool,
    pub units: bool,
    pub cursor: bool,
    pub chat: bool,
    #[serde(default = "feature_on")]
    pub devices: bool,
    #[serde(default = "feature_on")]
    pub dispatcher: bool,
}

impl Default for Features {
    fn default() -> Self {
        Self {
            clipboard: true,
            load: true,
            translate: true,
            capture: false,
            notes: false,
            timer: false,
            dropper: false,
            units: false,
            cursor: false,
            chat: false,
            devices: true,
            dispatcher: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub role: String,
    pub text: String,
    pub images: Vec<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatThread {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurn {
    pub chats: Vec<ChatThread>,
    pub active_id: String,
}

fn default_hotkey_hints() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowPrefs {
    pub close_outside: bool,
    pub pinned: bool,
    pub autostart: bool,
    #[serde(default = "default_hotkey_hints")]
    pub hotkey_hints: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub features: Features,
}

impl Default for WindowPrefs {
    fn default() -> Self {
        Self {
            close_outside: false,
            pinned: false,
            autostart: false,
            hotkey_hints: true,
            x: None,
            y: None,
            w: None,
            h: None,
            features: Features::default(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RegionArgs {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{:x}", now_ms(), n)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelWidget {
    pub kind: String,
    pub span: String,
    #[serde(default)]
    pub label: String,
}

fn default_columns() -> u8 {
    2
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelPage {
    pub title: String,
    pub widgets: Vec<PanelWidget>,
    #[serde(default = "default_columns")]
    pub columns: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelTheme {
    pub font: String,
    pub ink: String,
    pub bg: String,
    pub card: String,
    pub accent: String,
}

impl Default for PanelTheme {
    fn default() -> Self {
        Self {
            font: "plain".into(),
            ink: "F4F4F5".into(),
            bg: "09090B".into(),
            card: "101012".into(),
            accent: "D5DDD0".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelLayout {
    pub city: String,
    pub pages: Vec<PanelPage>,
    #[serde(default)]
    pub theme: PanelTheme,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PanelLive {
    pub temp: Option<f32>,
    pub condition: String,
    pub place: String,
    pub humidity: Option<u8>,
    pub disk_used: u64,
    pub disk_total: u64,
    pub host: String,
    pub linked: bool,
    /// data:image/jpeg;base64,… — снимок стекла с платы (с лагом UART)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_jpeg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_w: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_h: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_age_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_err: Option<String>,
}

pub fn fnv(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
