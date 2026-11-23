use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub text: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: String,
    pub title: String,
    pub body: String,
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

pub fn fnv(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
