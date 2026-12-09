use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub text: String,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_file: Option<String>,
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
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
pub struct LoadHit {
    pub name: String,
    pub cpu: f32,
    pub memory: u64,
    pub gpu: f32,
    pub gpu_mem: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskStat {
    pub mount: String,
    pub name: String,
    pub fs: String,
    pub kind: String,
    pub used: u64,
    pub total: u64,
    pub load: f32,
    pub read_bps: u64,
    pub write_bps: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineStats {
    pub cpu: f32,
    pub cpu_name: String,
    pub cpu_temp: Option<f32>,
    pub cpu_watts: Option<f32>,
    pub cpu_mhz: u64,
    pub cores: Vec<f32>,
    /// 0 — нет деления, 1 — P, 2 — E. Пусто, если процессор не гибридный.
    pub core_kinds: Vec<u8>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub gpu_name: String,
    pub gpu_load: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_mem_used: u64,
    pub gpu_mem_total: u64,
    pub gpu_mhz: u64,
    pub net_rx_bps: u64,
    pub net_tx_bps: u64,
    pub net_name: String,
    pub net_ip: String,
    pub disks: Vec<DiskStat>,
    pub uptime_secs: u64,
    pub node_mem: u64,
    pub node_top: Vec<LoadHit>,
    pub cpu_top: Vec<LoadHit>,
    pub ram_top: Vec<LoadHit>,
    pub gpu_top: Vec<LoadHit>,
}

impl MachineStats {
    pub fn empty() -> Self {
        Self {
            cpu: 0.0,
            cpu_name: String::new(),
            cpu_temp: None,
            cpu_watts: None,
            cpu_mhz: 0,
            cores: Vec::new(),
            core_kinds: Vec::new(),
            mem_used: 0,
            mem_total: 0,
            gpu_name: String::new(),
            gpu_load: None,
            gpu_temp: None,
            gpu_watts: None,
            gpu_mem_used: 0,
            gpu_mem_total: 0,
            gpu_mhz: 0,
            net_rx_bps: 0,
            net_tx_bps: 0,
            net_name: String::new(),
            net_ip: String::new(),
            disks: Vec::new(),
            uptime_secs: 0,
            node_mem: 0,
            node_top: Vec::new(),
            cpu_top: Vec::new(),
            ram_top: Vec::new(),
            gpu_top: Vec::new(),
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
pub struct AiConfigStatus {
    pub saved: bool,
    pub hint: String,
    pub endpoint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugLogLine {
    pub at: i64,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugProcess {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub memory: u64,
    pub path: String,
    pub self_process: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSnapshot {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub pid: u32,
    pub root: String,
    pub exe_path: String,
    pub open_mode: String,
    pub pinned: bool,
    pub close_outside: bool,
    pub autostart: bool,
    pub hotkey_hints: bool,
    pub theme: String,
    pub window_w: Option<f64>,
    pub window_h: Option<f64>,
    pub obsidian_path: String,
    pub features: Vec<DebugFeatureFlag>,
    pub clips: usize,
    pub notes: usize,
    pub chats: usize,
    pub panel_linked: bool,
    pub panel_port: Option<String>,
    pub panel_port_pref: Option<String>,
    pub panel_host: String,
    pub panel_frame_err: Option<String>,
    pub shortcut_error: Option<String>,
    pub windows: Vec<String>,
    pub lumen_process_count: u32,
    pub lumen_memory: u64,
    pub lumen_cpu: f32,
    pub processes: Vec<DebugProcess>,
    pub system: MachineStats,
    pub logs: Vec<DebugLogLine>,
    pub collected_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugFeatureFlag {
    pub id: String,
    pub on: bool,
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
