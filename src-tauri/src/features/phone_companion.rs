use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::core::debug;
use crate::core::state::{guard, AppState};
use crate::shell::{off_ui, run_on_main};

fn app_root(app: &AppHandle) -> PathBuf {
    app.state::<AppState>().root.clone()
}

const BEACON_PORT: u16 = 18766;
const DEFAULT_COMPANION_PORT: u16 = 18765;
const DEFAULT_PAIR_PORT: u16 = 18767;
const CONFIG_FILE: &str = "phone_companion.json";
const PREFS_FILE: &str = "phone_companion_prefs.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneCompanionConfig {
    pub host: String,
    pub port: u16,
    pub token: String,
    pub device_name: String,
    #[serde(default)]
    pub pair_code: Option<String>,
    #[serde(default)]
    pub download_dir: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneCompanionPrefs {
    #[serde(default)]
    pub download_dir: Option<String>,
    #[serde(default)]
    pub pair_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredCompanion {
    pub host: String,
    pub port: u16,
    pub device_name: String,
    pub android_version: String,
    pub paired: bool,
}

#[derive(Clone)]
struct DiscoveredEntry {
    info: DiscoveredCompanion,
    seen_at: Instant,
}

#[derive(Default)]
pub struct PhoneCompanionState {
    config: Mutex<Option<PhoneCompanionConfig>>,
    prefs: Mutex<PhoneCompanionPrefs>,
    discovered: Mutex<HashMap<String, DiscoveredEntry>>,
    thumb_cache: Mutex<HashMap<String, String>>,
    media_proxy: Mutex<Option<(u16, String)>>,
    pair_port: Mutex<u16>,
    stop: AtomicBool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionInfo {
    pub paired: bool,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub device_name: Option<String>,
    pub discovered: Vec<DiscoveredCompanion>,
    pub apk_path: Option<String>,
    pub download_dir: String,
    pub custom_download_dir: bool,
    pub pair_code: String,
    pub pair_port: u16,
    pub pc_hosts: Vec<String>,
    pub pc_name: String,
    pub qr_payload: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcReceivedFile {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_ms: i64,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionLiveStatus {
    pub device_name: String,
    pub android_version: String,
    pub connected: bool,
    #[serde(default)]
    pub latency_ms: u64,
    pub battery_percent: u8,
    pub charging: bool,
    pub fast_charging: bool,
    pub power_save: bool,
    pub battery_estimate: String,
    pub battery_temp_c: Option<i32>,
    pub wifi_enabled: bool,
    pub wifi_ssid: String,
    pub wifi_band: String,
    pub wifi_speed_mbps: Option<u32>,
    pub wifi_bars: u8,
    pub cellular_carrier: String,
    pub cellular_type: String,
    pub cellular_bars: u8,
    pub bluetooth_enabled: bool,
    pub bluetooth_device: Option<String>,
    pub bluetooth_battery: Option<u8>,
    pub ringer: String,
    pub dnd: bool,
    pub screen_on: bool,
    pub finding: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionMediaItem {
    pub id: String,
    pub kind: String,
    pub filename: String,
    pub taken_at_ms: i64,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub duration_sec: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LanBeaconPayload {
    app: String,
    device_name: String,
    #[serde(default)]
    android_version: String,
    #[serde(default = "default_port")]
    port: u16,
    #[serde(default)]
    paired: bool,
    #[serde(default)]
    qr_pair_hash: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QrCompleteRequest {
    code: String,
    token: String,
    #[serde(default)]
    device_name: String,
    #[serde(default = "default_port")]
    phone_port: u16,
    #[serde(default)]
    phone_hosts: Vec<String>,
}

fn default_port() -> u16 {
    DEFAULT_COMPANION_PORT
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairResponse {
    token: String,
    device_name: String,
}

#[derive(Deserialize)]
struct MediaListResponse {
    items: Vec<CompanionMediaItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadResponse {
    saved_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutboxItemDto {
    id: String,
    filename: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutboxListResponse {
    items: Vec<OutboxItemDto>,
    #[serde(default)]
    media_version: u64,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: String,
}

pub fn load(root: &Path) -> Option<PhoneCompanionConfig> {
    let path = root.join(CONFIG_FILE);
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn load_prefs(root: &Path) -> PhoneCompanionPrefs {
    let path = root.join(PREFS_FILE);
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_prefs(root: &Path, prefs: &PhoneCompanionPrefs) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(prefs).map_err(|e| e.to_string())?;
    fs::write(root.join(PREFS_FILE), bytes).map_err(|e| e.to_string())
}

fn save(root: &Path, cfg: Option<&PhoneCompanionConfig>) -> Result<(), String> {
    let path = root.join(CONFIG_FILE);
    match cfg {
        Some(c) => {
            let bytes = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
            fs::write(path, bytes).map_err(|e| e.to_string())
        }
        None => {
            if path.exists() {
                fs::remove_file(path).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
    }
}

pub fn normalize_pair_code(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() == 6 {
        Some(digits)
    } else {
        None
    }
}

pub fn generate_pair_code() -> String {
    let mut h1 = RandomState::new().build_hasher();
    let mut h2 = RandomState::new().build_hasher();
    let nanos = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    h1.write_u128(nanos);
    h2.write_u32(std::process::id());
    let mixed = h1.finish() ^ h2.finish().rotate_left(17);
    format!("{:06}", mixed % 1_000_000)
}

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

pub fn qr_pair_hash(code: &str) -> String {
    let clean = normalize_pair_code(code).unwrap_or_default();
    sha256_hex(format!("{clean}:lumen-qr").as_bytes())
}

fn current_pc_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Lumen PC".to_string())
}

fn is_virtual_adapter_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "vethernet",
        "wsl",
        "docker",
        "hyper-v",
        "vmware",
        "virtualbox",
        "vbox",
        "tailscale",
        "zerotier",
        "hamachi",
        "wireguard",
        "radmin",
        "loopback",
        "bluetooth",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn detect_pc_lan_ipv4s() -> Vec<String> {
    let mut ranked: Vec<(u8, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("1.1.1.1:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                if let IpAddr::V4(v4) = addr.ip() {
                    if !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified() {
                        let s = v4.to_string();
                        if seen.insert(s.clone()) {
                            ranked.push((0, s));
                        }
                    }
                }
            }
        }
    }

    let networks = sysinfo::Networks::new_with_refreshed_list();
    for (name, data) in &networks {
        let is_virtual = is_virtual_adapter_name(name);
        for ip_net in data.ip_networks() {
            if let IpAddr::V4(v4) = ip_net.addr {
                if v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() {
                    continue;
                }
                let s = v4.to_string();
                if !seen.insert(s.clone()) {
                    continue;
                }
                let octets = v4.octets();
                let is_private = octets[0] == 192 && octets[1] == 168
                    || octets[0] == 10
                    || (octets[0] == 172 && (16..=31).contains(&octets[1]));
                let prio = match (is_virtual, is_private) {
                    (false, true) => 1,
                    (false, false) => 2,
                    (true, true) => 3,
                    (true, false) => 4,
                };
                ranked.push((prio, s));
            }
        }
    }

    ranked.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    ranked.into_iter().take(4).map(|(_, ip)| ip).collect()
}

pub fn build_qr_payload(hosts: &[String], pair_port: u16, code: &str, pc_name: &str) -> String {
    let hosts_param = hosts.join(",");
    let encoded_name = urlencoding::encode(pc_name);
    format!("lumen://pair?v=1&h={hosts_param}&p={pair_port}&c={code}&n={encoded_name}")
}

fn ensure_pair_code_in_prefs(root: &Path, prefs: &mut PhoneCompanionPrefs) -> String {
    if let Some(existing) = prefs.pair_code.as_deref().and_then(normalize_pair_code) {
        if prefs.pair_code.as_deref() != Some(existing.as_str()) {
            prefs.pair_code = Some(existing.clone());
            let _ = save_prefs(root, prefs);
        }
        return existing;
    }
    let generated = generate_pair_code();
    prefs.pair_code = Some(generated.clone());
    let _ = save_prefs(root, prefs);
    generated
}

pub fn new_state(root: &Path) -> PhoneCompanionState {
    let cfg = load(root);
    let mut prefs = load_prefs(root);
    if prefs.download_dir.is_none() {
        if let Some(legacy) = cfg.as_ref().and_then(|c| c.download_dir.clone()) {
            let trimmed = legacy.trim().to_string();
            if !trimmed.is_empty() {
                prefs.download_dir = Some(trimmed);
            }
        }
    }
    if prefs.pair_code.as_deref().and_then(normalize_pair_code).is_none() {
        if let Some(from_cfg) = cfg
            .as_ref()
            .and_then(|c| c.pair_code.as_deref())
            .and_then(normalize_pair_code)
        {
            prefs.pair_code = Some(from_cfg);
            let _ = save_prefs(root, &prefs);
        } else {
            let _ = ensure_pair_code_in_prefs(root, &mut prefs);
        }
    }
    PhoneCompanionState {
        config: Mutex::new(cfg),
        prefs: Mutex::new(prefs),
        discovered: Mutex::new(HashMap::new()),
        thumb_cache: Mutex::new(HashMap::new()),
        media_proxy: Mutex::new(None),
        pair_port: Mutex::new(DEFAULT_PAIR_PORT),
        stop: AtomicBool::new(false),
    }
}

fn parse_beacon_packet_full(
    bytes: &[u8],
    sender_ip: &str,
) -> Option<(DiscoveredCompanion, Option<String>)> {
    let payload: LanBeaconPayload = serde_json::from_slice(bytes).ok()?;
    if payload.app != "lumen-companion" {
        return None;
    }
    let host = sender_ip.trim();
    if host.is_empty() {
        return None;
    }
    Some((
        DiscoveredCompanion {
            host: host.to_string(),
            port: if payload.port == 0 {
                DEFAULT_COMPANION_PORT
            } else {
                payload.port
            },
            device_name: payload.device_name,
            android_version: payload.android_version,
            paired: payload.paired,
        },
        payload.qr_pair_hash,
    ))
}

#[cfg(test)]
pub fn parse_beacon_packet(bytes: &[u8], sender_ip: &str) -> Option<DiscoveredCompanion> {
    parse_beacon_packet_full(bytes, sender_ip).map(|(item, _)| item)
}

pub fn sanitize_download_name(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    let cleaned: String = base
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "lumen_media.bin".to_string()
    } else {
        cleaned
    }
}

pub fn companion_url(host: &str, port: u16, path: &str) -> String {
    let trimmed = host.trim();
    let suffix = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    format!("http://{trimmed}:{port}{suffix}")
}

fn find_companion_apk(root: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    candidates.push(root.join("tools").join("lumen-companion.apk"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("lumen-companion.apk"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(
            cwd.join("companion")
                .join("app")
                .join("build")
                .join("outputs")
                .join("apk")
                .join("debug")
                .join("app-debug.apk"),
        );
        if let Some(parent) = cwd.parent() {
            candidates.push(
                parent
                    .join("companion")
                    .join("app")
                    .join("build")
                    .join("outputs")
                    .join("apk")
                    .join("debug")
                    .join("app-debug.apk"),
            );
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn current_discovered(state: &PhoneCompanionState) -> Vec<DiscoveredCompanion> {
    let mut map = guard(&state.discovered);
    let cutoff = Duration::from_secs(12);
    map.retain(|_, entry| entry.seen_at.elapsed() < cutoff);
    let mut items: Vec<DiscoveredCompanion> = map.values().map(|e| e.info.clone()).collect();
    items.sort_by(|a, b| a.device_name.cmp(&b.device_name).then(a.host.cmp(&b.host)));
    items
}

pub fn default_download_dir(app: &AppHandle) -> PathBuf {
    std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| app_root(app))
        .join("Downloads")
        .join("Lumen")
}

pub fn effective_download_dir(app: &AppHandle) -> (PathBuf, bool) {
    let custom = app.try_state::<PhoneCompanionState>().and_then(|state| {
        guard(&state.prefs)
            .download_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    });
    match custom {
        Some(path) => (path, true),
        None => (default_download_dir(app), false),
    }
}

pub fn unique_target_path(base_dir: &Path, filename: &str) -> PathBuf {
    let safe = sanitize_download_name(filename);
    let mut target = base_dir.join(&safe);
    if target.exists() {
        let stem = Path::new(&safe)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("file");
        let ext = Path::new(&safe).extension().and_then(|s| s.to_str());
        let ts = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        for suffix in 0u32..1000 {
            let tag = if suffix == 0 {
                ts.to_string()
            } else {
                format!("{ts}_{suffix}")
            };
            let unique = match ext {
                Some(e) if !e.is_empty() => format!("{stem}_{tag}.{e}"),
                _ => format!("{stem}_{tag}"),
            };
            let candidate = base_dir.join(unique);
            if !candidate.exists() {
                target = candidate;
                break;
            }
        }
    }
    target
}

pub fn classify_file_kind(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "heic" | "heif" | "avif" | "svg" => "image",
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "3gp" | "m4v" => "video",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" => "audio",
        "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "xls" | "xlsx" | "csv" | "ppt" | "pptx" | "json" => "doc",
        "zip" | "rar" | "7z" | "tar" | "gz" | "apk" => "archive",
        _ => "file",
    }
}

pub fn build_cf_dib(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("Пустое изображение".into());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Слишком большое изображение".to_string())?;
    if rgba.len() != expected {
        return Err("Некорректный размер пиксельного буфера".into());
    }
    let header_size = 40usize;
    let mut out = vec![0u8; header_size + expected];
    // BITMAPINFOHEADER (40 bytes, bottom-up 32bpp BI_RGB BGRA)
    out[0..4].copy_from_slice(&40u32.to_le_bytes());
    out[4..8].copy_from_slice(&(width as i32).to_le_bytes());
    out[8..12].copy_from_slice(&(height as i32).to_le_bytes());
    out[12..14].copy_from_slice(&1u16.to_le_bytes());
    out[14..16].copy_from_slice(&32u16.to_le_bytes());
    out[16..20].copy_from_slice(&0u32.to_le_bytes());
    out[20..24].copy_from_slice(&(expected as u32).to_le_bytes());

    let stride = (width as usize) * 4;
    for y in 0..height as usize {
        let src_row = &rgba[y * stride..(y + 1) * stride];
        let dst_y = (height as usize) - 1 - y;
        let dst_row = &mut out[header_size + dst_y * stride..header_size + (dst_y + 1) * stride];
        for (src_px, dst_px) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
            dst_px[0] = src_px[2]; // B
            dst_px[1] = src_px[1]; // G
            dst_px[2] = src_px[0]; // R
            dst_px[3] = src_px[3]; // A
        }
    }
    Ok(out)
}

#[cfg(windows)]
fn set_clipboard_dib_on_main(app: &AppHandle, dib: Vec<u8>) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };

    const CF_DIB: u32 = 8;
    let owner_hwnd = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| HWND(h.0));

    unsafe {
        let mut opened = false;
        let mut last_open_err = String::new();
        for _ in 0..6 {
            match OpenClipboard(owner_hwnd) {
                Ok(()) => {
                    opened = true;
                    break;
                }
                Err(err) => {
                    last_open_err = err.to_string();
                    thread::sleep(Duration::from_millis(35));
                }
            }
        }
        if !opened && owner_hwnd.is_some() {
            if OpenClipboard(None).is_ok() {
                opened = true;
            }
        }
        if !opened {
            return Err(format!("Буфер обмена занят: {last_open_err}"));
        }

        let res = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| format!("Не удалось очистить буфер: {e}"))?;
            let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, dib.len())
                .map_err(|e| format!("Ошибка выделения памяти буфера: {e}"))?;
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                let _ = GlobalFree(Some(hmem));
                return Err("Не удалось заблокировать память буфера".into());
            }
            std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr.cast::<u8>(), dib.len());
            let _ = GlobalUnlock(hmem);

            if let Err(err) = SetClipboardData(CF_DIB, Some(HANDLE(hmem.0))) {
                let _ = GlobalFree(Some(hmem));
                return Err(format!("Не удалось записать фото в буфер: {err}"));
            }
            Ok(())
        })();

        let _ = CloseClipboard();
        res
    }
}

fn build_info(app: &AppHandle) -> CompanionInfo {
    let root = app_root(app);
    let apk_path = find_companion_apk(&root).map(|p| p.to_string_lossy().into_owned());
    let (dl_dir, custom_dl) = effective_download_dir(app);
    let download_dir = dl_dir.to_string_lossy().into_owned();
    let pc_hosts = detect_pc_lan_ipv4s();
    let pc_name = current_pc_name();

    let Some(state) = app.try_state::<PhoneCompanionState>() else {
        let pair_code = generate_pair_code();
        let qr_payload = build_qr_payload(&pc_hosts, DEFAULT_PAIR_PORT, &pair_code, &pc_name);
        return CompanionInfo {
            paired: false,
            host: None,
            port: None,
            device_name: None,
            discovered: Vec::new(),
            apk_path,
            download_dir,
            custom_download_dir: custom_dl,
            pair_code,
            pair_port: DEFAULT_PAIR_PORT,
            pc_hosts,
            pc_name,
            qr_payload,
        };
    };

    let cfg = guard(&state.config).clone();
    let discovered = current_discovered(&state);
    let pair_code = {
        let mut prefs = guard(&state.prefs);
        ensure_pair_code_in_prefs(&root, &mut prefs)
    };
    let pair_port = {
        let p = *guard(&state.pair_port);
        if p == 0 {
            DEFAULT_PAIR_PORT
        } else {
            p
        }
    };
    let qr_payload = build_qr_payload(&pc_hosts, pair_port, &pair_code, &pc_name);

    CompanionInfo {
        paired: cfg.is_some(),
        host: cfg.as_ref().map(|c| c.host.clone()),
        port: cfg.as_ref().map(|c| c.port),
        device_name: cfg.as_ref().map(|c| c.device_name.clone()),
        discovered,
        apk_path,
        download_dir,
        custom_download_dir: custom_dl,
        pair_code,
        pair_port,
        pc_hosts,
        pc_name,
        qr_payload,
    }
}

pub fn spawn(app: AppHandle) {
    let beacon_app = app.clone();
    thread::Builder::new()
        .name("lumen-phone-beacon".into())
        .spawn(move || beacon_loop(beacon_app))
        .ok();

    let pair_app = app.clone();
    thread::Builder::new()
        .name("lumen-phone-pair-srv".into())
        .spawn(move || pair_server_loop(pair_app))
        .ok();

    thread::Builder::new()
        .name("lumen-phone-outbox".into())
        .spawn(move || outbox_loop(app))
        .ok();
}

pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<PhoneCompanionState>() {
        state.stop.store(true, Ordering::Relaxed);
    }
}

fn save_paired_device(
    app: &AppHandle,
    host: String,
    port: u16,
    token: String,
    device_name: String,
    code: String,
) -> Result<CompanionInfo, String> {
    let root = app_root(app);
    let cfg = PhoneCompanionConfig {
        host,
        port,
        token,
        device_name: device_name.clone(),
        pair_code: Some(code.clone()),
        download_dir: None,
    };
    save(&root, Some(&cfg))?;

    if let Some(state) = app.try_state::<PhoneCompanionState>() {
        *guard(&state.config) = Some(cfg);
        guard(&state.thumb_cache).clear();
        let mut prefs = guard(&state.prefs);
        if prefs.pair_code.as_deref() != Some(code.as_str()) {
            prefs.pair_code = Some(code);
            let _ = save_prefs(&root, &prefs);
        }
    }

    let info = build_info(app);
    let _ = app.emit("phone:companion-paired", info.clone());
    debug::note("info", "phone companion: устройство привязано");
    Ok(info)
}

fn current_pair_code(app: &AppHandle) -> String {
    let root = app_root(app);
    if let Some(state) = app.try_state::<PhoneCompanionState>() {
        let mut prefs = guard(&state.prefs);
        return ensure_pair_code_in_prefs(&root, &mut prefs);
    }
    generate_pair_code()
}

fn pair_server_loop(app: AppHandle) {
    let listener = TcpListener::bind(("0.0.0.0", DEFAULT_PAIR_PORT))
        .or_else(|_| TcpListener::bind(("0.0.0.0", 0)));
    let Ok(listener) = listener else {
        debug::note("warn", "phone companion: не удалось открыть TCP-порт QR-сопряжения");
        return;
    };
    if let Ok(local) = listener.local_addr() {
        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            *guard(&state.pair_port) = local.port();
        }
    }
    let _ = listener.set_nonblocking(true);

    loop {
        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            if state.stop.load(Ordering::Relaxed) {
                break;
            }
        } else {
            break;
        }
        match listener.accept() {
            Ok((stream, peer)) => {
                let conn_app = app.clone();
                thread::Builder::new()
                    .name("lumen-phone-pair-conn".into())
                    .spawn(move || handle_pair_conn(conn_app, stream, peer.ip()))
                    .ok();
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => break,
        }
    }
}

fn write_json_http(stream: &mut TcpStream, status: &str, body: &str) {
    let payload = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(payload.as_bytes());
    let _ = stream.flush();
}

fn normalize_peer_ip(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                v4.to_string()
            } else {
                v6.to_string()
            }
        }
    }
}

fn handle_pair_conn(app: AppHandle, mut stream: TcpStream, peer_ip: IpAddr) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let Ok(read_clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_clone);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_uppercase();
    let raw_path = parts.next().unwrap_or("");
    let path = raw_path.split('?').next().unwrap_or("");

    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse::<usize>().unwrap_or(0).min(16 * 1024);
            }
        }
    }

    if method == "GET" && path == "/api/pair/ping" {
        let body = serde_json::json!({
            "app": "lumen-pc",
            "pcName": current_pc_name(),
        })
        .to_string();
        write_json_http(&mut stream, "200 OK", &body);
        return;
    }

    if method != "POST" || path != "/api/pair/complete" {
        write_json_http(&mut stream, "404 Not Found", r#"{"error":"Not found"}"#);
        return;
    }

    let mut body_buf = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body_buf).is_err() {
        write_json_http(&mut stream, "400 Bad Request", r#"{"error":"Incomplete body"}"#);
        return;
    }

    let Ok(req) = serde_json::from_slice::<QrCompleteRequest>(&body_buf) else {
        write_json_http(&mut stream, "400 Bad Request", r#"{"error":"Некорректный JSON"}"#);
        return;
    };

    let Some(incoming_code) = normalize_pair_code(&req.code) else {
        write_json_http(&mut stream, "403 Forbidden", r#"{"error":"Неверный код сопряжения"}"#);
        return;
    };
    let expected_code = current_pair_code(&app);
    if !constant_time_eq(&incoming_code, &expected_code) {
        write_json_http(&mut stream, "403 Forbidden", r#"{"error":"Неверный код сопряжения"}"#);
        return;
    }

    let token = req.token.trim().to_string();
    if token.len() < 16 {
        write_json_http(&mut stream, "400 Bad Request", r#"{"error":"Некорректный токен"}"#);
        return;
    }

    let peer_str = normalize_peer_ip(peer_ip);
    let resolved_host = if peer_str != "127.0.0.1" && peer_str != "::1" {
        peer_str
    } else {
        req.phone_hosts
            .iter()
            .map(|h| h.trim())
            .find(|h| !h.is_empty())
            .map(str::to_string)
            .unwrap_or(peer_str)
    };
    let phone_port = if req.phone_port == 0 {
        DEFAULT_COMPANION_PORT
    } else {
        req.phone_port
    };
    let device_name = if req.device_name.trim().is_empty() {
        "Android".to_string()
    } else {
        req.device_name.trim().to_string()
    };

    if let Err(err) = save_paired_device(
        &app,
        resolved_host,
        phone_port,
        token,
        device_name.clone(),
        expected_code,
    ) {
        let msg = serde_json::json!({ "error": err }).to_string();
        write_json_http(&mut stream, "500 Internal Server Error", &msg);
        return;
    }

    crate::shell::notify::show(
        &app,
        crate::shell::notify::NoticeRequest::success("Телефон подключён", &device_name)
            .with_source("Телефон"),
    );

    let resp = serde_json::json!({
        "ok": true,
        "pcName": current_pc_name(),
    })
    .to_string();
    write_json_http(&mut stream, "200 OK", &resp);
}

fn beacon_loop(app: AppHandle) {
    let Ok(sock) = UdpSocket::bind(("0.0.0.0", BEACON_PORT)) else {
        debug::note("warn", "phone companion: UDP порт 18766 занят");
        return;
    };
    let _ = sock.set_read_timeout(Some(Duration::from_secs(1)));

    let mut buf = [0u8; 2048];
    let mut last_snapshot: Vec<DiscoveredCompanion> = Vec::new();
    let mut qr_attempt_at: HashMap<String, Instant> = HashMap::new();

    loop {
        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            if state.stop.load(Ordering::Relaxed) {
                break;
            }
        } else {
            break;
        }

        if !crate::core::catalog::enabled(&app, "phone") {
            thread::sleep(Duration::from_secs(2));
            continue;
        }

        if let Ok((n, addr)) = sock.recv_from(&mut buf) {
            let sender_ip = normalize_peer_ip(addr.ip());
            if let Some((item, qr_hash)) = parse_beacon_packet_full(&buf[..n], &sender_ip) {
                if let Some(state) = app.try_state::<PhoneCompanionState>() {
                    {
                        let mut map = guard(&state.discovered);
                        map.insert(
                            item.host.clone(),
                            DiscoveredEntry {
                                info: item.clone(),
                                seen_at: Instant::now(),
                            },
                        );
                    }
                    // Если телефон получил новый IP в локальной сети, тихо обновляем host
                    let mut cfg_guard = guard(&state.config);
                    if let Some(ref mut cfg) = *cfg_guard {
                        if cfg.device_name == item.device_name
                            && cfg.host != "127.0.0.1"
                            && cfg.host != item.host
                        {
                            cfg.host = item.host.clone();
                            cfg.port = item.port;
                            let _ = save(&app_root(&app), Some(cfg));
                        }
                    }
                }

                // Резервный QR-handshake через исходящий HTTP (обходит входящий Windows Firewall)
                if let Some(ref incoming_hash) = qr_hash {
                    let expected_code = current_pair_code(&app);
                    let expected_hash = qr_pair_hash(&expected_code);
                    if constant_time_eq(incoming_hash.trim(), &expected_hash) {
                        let key = format!("{}:{incoming_hash}", item.host);
                        let recently_tried = qr_attempt_at
                            .get(&key)
                            .is_some_and(|t| t.elapsed() < Duration::from_secs(4));
                        if !recently_tried {
                            qr_attempt_at.insert(key, Instant::now());
                            let pair_app = app.clone();
                            let pair_host = item.host.clone();
                            let pair_port = item.port;
                            thread::Builder::new()
                                .name("lumen-phone-qr-fallback".into())
                                .spawn(move || {
                                    let _ = perform_outbound_pair(
                                        &pair_app,
                                        &pair_host,
                                        pair_port,
                                        &expected_code,
                                        true,
                                    );
                                })
                                .ok();
                        }
                    }
                }
            }
        }

        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            let snapshot = current_discovered(&state);
            if snapshot != last_snapshot {
                last_snapshot = snapshot.clone();
                let _ = app.emit("phone:companion-discovered", snapshot);
            }
        }
    }
}

fn perform_outbound_pair(
    app: &AppHandle,
    host: &str,
    port: u16,
    digits: &str,
    notify_user: bool,
) -> Result<CompanionInfo, String> {
    let pc_name = current_pc_name();
    let client = http_client(10)?;
    let resp = client
        .post(companion_url(host, port, "/api/pair"))
        .json(&serde_json::json!({ "code": digits, "pcName": pc_name }))
        .send()
        .map_err(|e| format!("Нет ответа от телефона ({host}:{port}): {e}"))?;

    if !resp.status().is_success() {
        return Err(parse_error_response(resp));
    }

    let paired: PairResponse = resp
        .json()
        .map_err(|e| format!("Некорректный ответ сопряжения: {e}"))?;

    let info = save_paired_device(
        app,
        host.to_string(),
        port,
        paired.token,
        paired.device_name.clone(),
        digits.to_string(),
    )?;

    if notify_user {
        crate::shell::notify::show(
            app,
            crate::shell::notify::NoticeRequest::success("Телефон подключён", &paired.device_name)
                .with_source("Телефон"),
        );
    }

    Ok(info)
}

fn require_config(app: &AppHandle) -> Result<PhoneCompanionConfig, String> {
    let state = app
        .try_state::<PhoneCompanionState>()
        .ok_or_else(|| "PhoneCompanionState не инициализирован".to_string())?;
    let cfg = guard(&state.config).clone();
    cfg.ok_or_else(|| "Телефон ещё не привязан к Lumen Companion".to_string())
}

fn http_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("Lumen")
        .build()
        .map_err(|e| format!("Ошибка HTTP-клиента: {e}"))
}

fn parse_error_response(resp: reqwest::blocking::Response) -> String {
    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if let Ok(parsed) = serde_json::from_str::<ErrorBody>(&text) {
        return parsed.error;
    }
    if status.as_u16() == 401 {
        return "Токен отклонён телефоном — привяжи устройство заново".to_string();
    }
    if !text.trim().is_empty() {
        return text.trim().to_string();
    }
    format!("HTTP {status}")
}

#[tauri::command]
pub async fn phone_companion_info(app: AppHandle) -> Result<CompanionInfo, String> {
    off_ui(move || Ok(build_info(&app))).await?
}

#[tauri::command]
pub async fn phone_companion_pair(
    app: AppHandle,
    host: String,
    port: Option<u16>,
    code: String,
) -> Result<CompanionInfo, String> {
    off_ui(move || {
        let host = host.trim().to_string();
        if host.is_empty() {
            return Err("Укажи IP-адрес телефона".into());
        }
        let port = port.unwrap_or(DEFAULT_COMPANION_PORT);
        let Some(digits) = normalize_pair_code(&code) else {
            return Err("Введи 6-значный код с экрана Lumen Companion".into());
        };

        perform_outbound_pair(&app, &host, port, &digits, false)
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_regenerate_code(app: AppHandle) -> Result<CompanionInfo, String> {
    off_ui(move || {
        let root = app_root(&app);
        let next = generate_pair_code();
        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            let mut prefs = guard(&state.prefs);
            prefs.pair_code = Some(next);
            save_prefs(&root, &prefs)?;
        }
        Ok(build_info(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_unpair(app: AppHandle) -> Result<CompanionInfo, String> {
    off_ui(move || {
        let root = app_root(&app);
        save(&root, None)?;
        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            *guard(&state.config) = None;
            guard(&state.thumb_cache).clear();
        }
        Ok(build_info(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_status(app: AppHandle) -> Result<CompanionLiveStatus, String> {
    off_ui(move || {
        let cfg = require_config(&app)?;
        let client = http_client(5)?;
        let started = Instant::now();
        let resp = client
            .get(companion_url(&cfg.host, cfg.port, "/api/status"))
            .bearer_auth(&cfg.token)
            .send()
            .map_err(|e| format!("Телефон недоступен: {e}"))?;

        if !resp.status().is_success() {
            return Err(parse_error_response(resp));
        }

        let mut status: CompanionLiveStatus = resp
            .json()
            .map_err(|e| format!("Ошибка чтения статуса телефона: {e}"))?;
        status.latency_ms = started.elapsed().as_millis() as u64;
        Ok(status)
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_media(
    app: AppHandle,
    limit: Option<u32>,
) -> Result<Vec<CompanionMediaItem>, String> {
    off_ui(move || {
        let cfg = require_config(&app)?;
        let client = http_client(20)?;
        let limit_val = match limit {
            Some(0) | None => 0,
            Some(n) => n.min(5000),
        };
        let path = format!("/api/media?limit={limit_val}");
        let resp = client
            .get(companion_url(&cfg.host, cfg.port, &path))
            .bearer_auth(&cfg.token)
            .send()
            .map_err(|e| format!("Не удалось загрузить список медиа: {e}"))?;

        if !resp.status().is_success() {
            return Err(parse_error_response(resp));
        }

        let body: MediaListResponse = resp
            .json()
            .map_err(|e| format!("Ошибка разбора медиа-списка: {e}"))?;
        Ok(body.items)
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_thumb(
    app: AppHandle,
    id: String,
    size: Option<u32>,
) -> Result<String, String> {
    off_ui(move || {
        let side = size.unwrap_or(360).clamp(96, 720);
        let cache_key = format!("{id}:{side}");
        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            if let Some(hit) = guard(&state.thumb_cache).get(&cache_key) {
                return Ok(hit.clone());
            }
        }

        let cfg = require_config(&app)?;
        let client = http_client(10)?;
        let path = format!("/api/media/{id}/thumb?w={side}");
        let resp = client
            .get(companion_url(&cfg.host, cfg.port, &path))
            .bearer_auth(&cfg.token)
            .send()
            .map_err(|e| format!("Не удалось загрузить миниатюру: {e}"))?;

        if !resp.status().is_success() {
            return Err(parse_error_response(resp));
        }

        let bytes = resp.bytes().map_err(|e| e.to_string())?;
        let data_url = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bytes)
        );

        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            let mut cache = guard(&state.thumb_cache);
            if cache.len() > 400 {
                cache.clear();
            }
            cache.insert(cache_key, data_url.clone());
        }
        Ok(data_url)
    })
    .await?
}

fn open_path_on_pc(path: &Path, reveal: bool) {
    #[cfg(windows)]
    {
        if reveal {
            let mut cmd = std::process::Command::new("explorer.exe");
            cmd.arg(format!("/select,{}", path.to_string_lossy()))
                .creation_flags(0x0800_0000);
            let _ = cmd.spawn();
        } else {
            let mut cmd = std::process::Command::new("cmd");
            cmd.args(["/C", "start", "", &path.to_string_lossy()])
                .creation_flags(0x0800_0000);
            let _ = cmd.spawn();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (path, reveal);
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgressEvent {
    id: String,
    downloaded_bytes: u64,
    total_bytes: u64,
    percent: u8,
    done: bool,
}

pub fn download_percent(downloaded: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    ((downloaded.saturating_mul(100)) / total).min(100) as u8
}

#[tauri::command]
pub async fn phone_companion_download(
    app: AppHandle,
    id: String,
    filename: String,
    open_after: Option<bool>,
) -> Result<String, String> {
    off_ui(move || {
        let cfg = require_config(&app)?;
        let client = http_client(180)?;
        let path = format!("/api/media/{id}/file");
        let mut resp = client
            .get(companion_url(&cfg.host, cfg.port, &path))
            .bearer_auth(&cfg.token)
            .send()
            .map_err(|e| format!("Не удалось скачать файл: {e}"))?;

        if !resp.status().is_success() {
            return Err(parse_error_response(resp));
        }

        let (base_dir, _) = effective_download_dir(&app);
        fs::create_dir_all(&base_dir)
            .map_err(|e| format!("Не удалось создать папку загрузок: {e}"))?;

        let target = unique_target_path(&base_dir, &filename);
        let total_bytes = resp.content_length().unwrap_or(0);

        let emit_progress = |downloaded_bytes: u64, done: bool| {
            let percent = if done && downloaded_bytes > 0 && total_bytes == 0 {
                100
            } else if done && total_bytes > 0 && downloaded_bytes >= total_bytes {
                100
            } else {
                download_percent(downloaded_bytes, total_bytes)
            };
            let _ = app.emit(
                "phone:download-progress",
                DownloadProgressEvent {
                    id: id.clone(),
                    downloaded_bytes,
                    total_bytes,
                    percent,
                    done,
                },
            );
        };

        emit_progress(0, false);

        let transfer = (|| -> Result<u64, String> {
            let mut file = fs::File::create(&target)
                .map_err(|e| format!("Не удалось сохранить файл: {e}"))?;
            let mut buf = [0u8; 64 * 1024];
            let mut downloaded = 0u64;
            let mut last_emit = Instant::now();

            loop {
                let n = resp
                    .read(&mut buf)
                    .map_err(|e| format!("Ошибка чтения потока: {e}"))?;
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n])
                    .map_err(|e| format!("Ошибка записи файла: {e}"))?;
                downloaded = downloaded.saturating_add(n as u64);
                if last_emit.elapsed() >= Duration::from_millis(80) {
                    emit_progress(downloaded, false);
                    last_emit = Instant::now();
                }
            }
            file.flush().map_err(|e| e.to_string())?;
            Ok(downloaded)
        })();

        let downloaded = match transfer {
            Ok(n) => {
                emit_progress(n, true);
                n
            }
            Err(err) => {
                let _ = fs::remove_file(&target);
                emit_progress(0, true);
                return Err(err);
            }
        };
        let _ = downloaded;

        if open_after.unwrap_or(false) {
            open_path_on_pc(&target, false);
        }

        let saved_name = target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&filename)
            .to_string();
        let _ = app.emit("phone:pc-files-changed", ());
        crate::shell::notify::show(
            &app,
            crate::shell::notify::NoticeRequest::success("Сохранено на ПК", &saved_name)
                .with_source("Телефон"),
        );

        Ok(target.to_string_lossy().into_owned())
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_copy_photo(app: AppHandle, id: String) -> Result<(), String> {
    let dib = off_ui({
        let app = app.clone();
        move || {
            let cfg = require_config(&app)?;
            let client = http_client(60)?;
            let path = format!("/api/media/{id}/file");
            let resp = client
                .get(companion_url(&cfg.host, cfg.port, &path))
                .bearer_auth(&cfg.token)
                .send()
                .map_err(|e| format!("Не удалось скачать фото: {e}"))?;

            if !resp.status().is_success() {
                return Err(parse_error_response(resp));
            }

            let bytes = resp.bytes().map_err(|e| e.to_string())?;
            let rgba = image::load_from_memory(&bytes)
                .map_err(|e| format!("Не удалось декодировать изображение: {e}"))?
                .to_rgba8();
            let (w, h) = rgba.dimensions();
            build_cf_dib(w, h, rgba.as_raw())
        }
    })
    .await??;

    #[cfg(windows)]
    {
        let main_app = app.clone();
        run_on_main(&app, move || set_clipboard_dib_on_main(&main_app, dib)).await??;
    }
    #[cfg(not(windows))]
    {
        let _ = dib;
        return Err("Копирование изображений поддерживается только на Windows".into());
    }

    crate::shell::notify::show(
        &app,
        crate::shell::notify::NoticeRequest::success(
            "Фото скопировано",
            "Изображение помещено в буфер обмена",
        )
        .with_source("Телефон"),
    );
    Ok(())
}

#[tauri::command]
pub async fn phone_companion_action(
    app: AppHandle,
    action: String,
    value: Option<String>,
) -> Result<CompanionLiveStatus, String> {
    off_ui(move || {
        let cfg = require_config(&app)?;
        let client = http_client(8)?;
        let resp = client
            .post(companion_url(&cfg.host, cfg.port, "/api/action"))
            .bearer_auth(&cfg.token)
            .json(&serde_json::json!({
                "action": action,
                "value": value.unwrap_or_default(),
            }))
            .send()
            .map_err(|e| format!("Не удалось выполнить команду на телефоне: {e}"))?;

        if !resp.status().is_success() {
            return Err(parse_error_response(resp));
        }

        resp.json()
            .map_err(|e| format!("Ошибка чтения ответа телефона: {e}"))
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_upload(
    app: AppHandle,
    filename: String,
    mime_type: Option<String>,
    data_base64: String,
) -> Result<String, String> {
    off_ui(move || {
        let cfg = require_config(&app)?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data_base64.trim())
            .map_err(|e| format!("Ошибка декодирования файла: {e}"))?;
        if bytes.is_empty() {
            return Err("Файл пустой".into());
        }

        let safe = sanitize_download_name(&filename);
        let mime = mime_type.unwrap_or_else(|| "application/octet-stream".to_string());
        let path = format!(
            "/api/upload?name={}&mime={}",
            urlencoding::encode(&safe),
            urlencoding::encode(&mime)
        );

        let client = http_client(180)?;
        let resp = client
            .post(companion_url(&cfg.host, cfg.port, &path))
            .bearer_auth(&cfg.token)
            .body(bytes)
            .send()
            .map_err(|e| format!("Не удалось отправить файл на телефон: {e}"))?;

        if !resp.status().is_success() {
            return Err(parse_error_response(resp));
        }

        let parsed: UploadResponse = resp
            .json()
            .map_err(|e| format!("Ошибка ответа при загрузке: {e}"))?;
        crate::shell::notify::show(
            &app,
            crate::shell::notify::NoticeRequest::success(
                "Отправлено на телефон",
                &parsed.saved_name,
            )
            .with_source("Телефон"),
        );
        Ok(parsed.saved_name)
    })
    .await?
}

fn ensure_media_proxy(app: &AppHandle) -> Result<(u16, String), String> {
    let state = app
        .try_state::<PhoneCompanionState>()
        .ok_or_else(|| "PhoneCompanionState не инициализирован".to_string())?;
    let mut proxy_guard = guard(&state.media_proxy);
    if let Some(ref existing) = *proxy_guard {
        return Ok(existing.clone());
    }
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Не удалось запустить локальный медиа-прокси: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Ошибка адреса медиа-прокси: {e}"))?
        .port();
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    hasher.write_u16(port);
    let nonce = format!("{:016x}", hasher.finish());
    let entry = (port, nonce.clone());
    *proxy_guard = Some(entry.clone());
    drop(proxy_guard);

    let proxy_app = app.clone();
    thread::Builder::new()
        .name("lumen-phone-proxy".into())
        .spawn(move || media_proxy_loop(proxy_app, listener, nonce))
        .ok();

    Ok(entry)
}

fn media_proxy_loop(app: AppHandle, listener: TcpListener, expected_nonce: String) {
    let _ = listener.set_nonblocking(true);
    loop {
        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            if state.stop.load(Ordering::Relaxed) {
                break;
            }
        } else {
            break;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let conn_app = app.clone();
                let nonce = expected_nonce.clone();
                thread::Builder::new()
                    .name("lumen-phone-proxy-conn".into())
                    .spawn(move || {
                        handle_proxy_conn(conn_app, stream, &nonce);
                    })
                    .ok();
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(35));
            }
            Err(_) => break,
        }
    }
}

fn send_simple_proxy_response(stream: &mut TcpStream, status: &str, body: &str) {
    let payload = format!(
        "HTTP/1.1 {status}\r\nAccess-Control-Allow-Origin: *\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(payload.as_bytes());
    let _ = stream.flush();
}

fn handle_proxy_conn(app: AppHandle, mut stream: TcpStream, expected_nonce: &str) {
    let Ok(read_clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_clone);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_uppercase();
    let raw_path = parts.next().unwrap_or("");

    let mut range_header: Option<String> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim().eq_ignore_ascii_case("range") {
                range_header = Some(v.trim().to_string());
            }
        }
    }

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        return;
    }
    if method != "GET" && method != "HEAD" {
        send_simple_proxy_response(&mut stream, "405 Method Not Allowed", "Method not allowed");
        return;
    }

    let clean_path = raw_path.split('?').next().unwrap_or("");
    let segs: Vec<&str> = clean_path.trim_start_matches('/').split('/').collect();
    if segs.len() != 4 || segs[0] != "s" || segs[1] != expected_nonce || segs[2] != "media" {
        send_simple_proxy_response(&mut stream, "404 Not Found", "Not found");
        return;
    }
    let media_id = segs[3];
    if media_id.is_empty()
        || !media_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        send_simple_proxy_response(&mut stream, "400 Bad Request", "Invalid id");
        return;
    }

    let Ok(cfg) = require_config(&app) else {
        send_simple_proxy_response(&mut stream, "503 Service Unavailable", "Unpaired");
        return;
    };

    let Ok(client) = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .user_agent("Lumen")
        .build()
    else {
        send_simple_proxy_response(&mut stream, "500 Internal Server Error", "Client error");
        return;
    };

    let url = companion_url(&cfg.host, cfg.port, &format!("/api/media/{media_id}/file"));
    let mut req = if method == "HEAD" {
        client.head(url)
    } else {
        client.get(url)
    }
    .bearer_auth(&cfg.token);
    if let Some(ref rng) = range_header {
        req = req.header("Range", rng);
    }

    let Ok(mut upstream) = req.send() else {
        send_simple_proxy_response(&mut stream, "502 Bad Gateway", "Phone unreachable");
        return;
    };

    let status = upstream.status();
    let status_text = status.canonical_reason().unwrap_or("OK");
    let content_type = upstream
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream");
    let accept_ranges = upstream
        .headers()
        .get(reqwest::header::ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("bytes");
    let content_length = upstream
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let content_range = upstream
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nAccept-Ranges: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges\r\nConnection: close\r\n",
        status.as_u16(),
        status_text,
        content_type,
        accept_ranges
    );
    if let Some(len) = content_length {
        head.push_str(&format!("Content-Length: {len}\r\n"));
    }
    if let Some(cr) = content_range {
        head.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    head.push_str("\r\n");

    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    if method == "HEAD" {
        let _ = stream.flush();
        return;
    }

    let _ = std::io::copy(&mut upstream, &mut stream);
    let _ = stream.flush();
}

fn outbox_loop(app: AppHandle) {
    let mut known_media_version: Option<u64> = None;
    let mut last_host: Option<String> = None;

    loop {
        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            if state.stop.load(Ordering::Relaxed) {
                break;
            }
        } else {
            break;
        }

        if !crate::core::catalog::enabled(&app, "phone") {
            known_media_version = None;
            thread::sleep(Duration::from_secs(2));
            continue;
        }

        let Ok(cfg) = require_config(&app) else {
            known_media_version = None;
            last_host = None;
            thread::sleep(Duration::from_secs(2));
            continue;
        };

        if last_host.as_deref() != Some(cfg.host.as_str()) {
            known_media_version = None;
            last_host = Some(cfg.host.clone());
        }

        let Ok(wait_client) = http_client(32) else {
            thread::sleep(Duration::from_secs(3));
            continue;
        };

        let wait_path = match known_media_version {
            Some(ver) => format!("/api/outbox/wait?timeout=20&mediaVersion={ver}"),
            None => "/api/outbox/wait?timeout=20".to_string(),
        };

        let wait_resp = wait_client
            .get(companion_url(&cfg.host, cfg.port, &wait_path))
            .bearer_auth(&cfg.token)
            .send();

        let Ok(resp) = wait_resp else {
            thread::sleep(Duration::from_millis(2500));
            continue;
        };
        if !resp.status().is_success() {
            thread::sleep(Duration::from_secs(3));
            continue;
        }

        let Ok(body) = resp.json::<OutboxListResponse>() else {
            thread::sleep(Duration::from_secs(2));
            continue;
        };
        if body.media_version > 0 {
            if known_media_version.is_some_and(|prev| body.media_version != prev) {
                let _ = app.emit("phone:media-changed", body.media_version);
            }
            known_media_version = Some(body.media_version);
        }
        if body.items.is_empty() {
            continue;
        }

        let (base_dir, _) = effective_download_dir(&app);
        if fs::create_dir_all(&base_dir).is_err() {
            thread::sleep(Duration::from_secs(3));
            continue;
        }

        let Ok(dl_client) = http_client(180) else {
            thread::sleep(Duration::from_secs(2));
            continue;
        };

        let mut saved_names: Vec<String> = Vec::new();
        for item in body.items {
            let file_url = companion_url(
                &cfg.host,
                cfg.port,
                &format!("/api/outbox/{}/file", item.id),
            );
            let Ok(mut file_resp) = dl_client.get(file_url).bearer_auth(&cfg.token).send() else {
                continue;
            };
            if !file_resp.status().is_success() {
                continue;
            }
            let target = unique_target_path(&base_dir, &item.filename);
            let Ok(mut out) = fs::File::create(&target) else {
                continue;
            };
            if std::io::copy(&mut file_resp, &mut out).is_err() || out.flush().is_err() {
                let _ = fs::remove_file(&target);
                continue;
            }
            drop(out);

            let ack_url = companion_url(
                &cfg.host,
                cfg.port,
                &format!("/api/outbox/{}/ack", item.id),
            );
            let _ = dl_client.post(ack_url).bearer_auth(&cfg.token).send();
            if let Some(name) = target.file_name().and_then(|s| s.to_str()) {
                saved_names.push(name.to_string());
            }
        }

        if !saved_names.is_empty() {
            let _ = app.emit("phone:pc-files-changed", ());
            let summary = if saved_names.len() == 1 {
                saved_names[0].clone()
            } else {
                format!("Файлов: {} ({})", saved_names.len(), saved_names[0])
            };
            crate::shell::notify::show(
                &app,
                crate::shell::notify::NoticeRequest::success("Получено с телефона", &summary)
                    .with_source("Телефон"),
            );
        }
    }
}

fn list_pc_files(app: &AppHandle) -> Result<Vec<PcReceivedFile>, String> {
    let (base_dir, _) = effective_download_dir(app);
    if !base_dir.exists() {
        return Ok(Vec::new());
    }
    let entries =
        fs::read_dir(&base_dir).map_err(|e| format!("Не удалось прочитать папку загрузок: {e}"))?;
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        files.push(PcReceivedFile {
            name: name.to_string(),
            path: path.to_string_lossy().into_owned(),
            size_bytes: meta.len(),
            modified_ms,
            kind: classify_file_kind(name).to_string(),
        });
    }
    files.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms).then(a.name.cmp(&b.name)));
    files.truncate(200);
    Ok(files)
}

#[tauri::command]
pub async fn phone_companion_media_url(app: AppHandle, id: String) -> Result<String, String> {
    off_ui(move || {
        let _ = require_config(&app)?;
        let clean = id.trim();
        if clean.is_empty()
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err("Некорректный идентификатор медиа".into());
        }
        let (port, nonce) = ensure_media_proxy(&app)?;
        Ok(format!("http://127.0.0.1:{port}/s/{nonce}/media/{clean}"))
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_set_download_dir(
    app: AppHandle,
    path: Option<String>,
) -> Result<CompanionInfo, String> {
    off_ui(move || {
        let normalized = path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(ref custom) = normalized {
            fs::create_dir_all(custom)
                .map_err(|e| format!("Не удалось использовать эту папку: {e}"))?;
        }
        let root = app_root(&app);
        if let Some(state) = app.try_state::<PhoneCompanionState>() {
            let mut prefs = guard(&state.prefs);
            prefs.download_dir = normalized;
            save_prefs(&root, &prefs)?;
        }
        let _ = app.emit("phone:pc-files-changed", ());
        Ok(build_info(&app))
    })
    .await?
}

#[cfg(windows)]
fn pick_folder_dialog_blocking() -> Result<Option<String>, String> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };

    const ERROR_CANCELLED_HRESULT: i32 = 0x8007_04C7u32 as i32;

    let (tx, rx) = std::sync::mpsc::channel();
    thread::Builder::new()
        .name("lumen-folder-picker".into())
        .spawn(move || {
            let res = unsafe {
                let com_res = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let result = (|| -> Result<Option<String>, String> {
                    let dialog: IFileOpenDialog =
                        CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)
                            .map_err(|e| format!("Не удалось открыть диалог выбора папки: {e}"))?;
                    let opts = dialog.GetOptions().map_err(|e| e.to_string())?;
                    dialog
                        .SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
                        .map_err(|e| e.to_string())?;
                    match dialog.Show(None) {
                        Ok(()) => {}
                        Err(err) if err.code().0 == ERROR_CANCELLED_HRESULT => return Ok(None),
                        Err(err) => return Err(format!("Ошибка выбора папки: {err}")),
                    }
                    let item = dialog.GetResult().map_err(|e| e.to_string())?;
                    let raw_ptr = item
                        .GetDisplayName(SIGDN_FILESYSPATH)
                        .map_err(|e| e.to_string())?;
                    let chosen = raw_ptr.to_string().map_err(|e| e.to_string());
                    CoTaskMemFree(Some(raw_ptr.0 as *const std::ffi::c_void));
                    Ok(Some(chosen?))
                })();
                if com_res.is_ok() {
                    CoUninitialize();
                }
                result
            };
            let _ = tx.send(res);
        })
        .map_err(|e| format!("Не удалось запустить поток выбора папки: {e}"))?;

    rx.recv()
        .map_err(|_| "Диалог выбора папки завершился неожиданно".to_string())?
}

#[tauri::command]
pub async fn phone_companion_pick_download_dir() -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        off_ui(pick_folder_dialog_blocking).await?
    }
    #[cfg(not(windows))]
    {
        Err("Выбор папки поддерживается только на Windows".into())
    }
}

#[tauri::command]
pub async fn phone_companion_open_download_dir(app: AppHandle) -> Result<(), String> {
    off_ui(move || {
        let (base_dir, _) = effective_download_dir(&app);
        fs::create_dir_all(&base_dir)
            .map_err(|e| format!("Не удалось открыть папку загрузок: {e}"))?;
        open_path_on_pc(&base_dir, false);
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_pc_files(app: AppHandle) -> Result<Vec<PcReceivedFile>, String> {
    off_ui(move || list_pc_files(&app)).await?
}

#[tauri::command]
pub async fn phone_companion_open_pc_file(
    app: AppHandle,
    path: String,
    reveal: Option<bool>,
) -> Result<(), String> {
    off_ui(move || {
        let (base_dir, _) = effective_download_dir(&app);
        let canon_base = fs::canonicalize(&base_dir)
            .map_err(|_| "Папка загрузок Lumen пока не создана".to_string())?;
        let canon_target = fs::canonicalize(&path)
            .map_err(|_| "Файл не найден на диске".to_string())?;
        if !canon_target.starts_with(&canon_base) || !canon_target.is_file() {
            return Err("Доступ запрещён за пределами папки загрузок Lumen".into());
        }
        open_path_on_pc(&canon_target, reveal.unwrap_or(false));
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn phone_companion_delete_pc_file(
    app: AppHandle,
    path: String,
) -> Result<Vec<PcReceivedFile>, String> {
    off_ui(move || {
        let (base_dir, _) = effective_download_dir(&app);
        let canon_base = fs::canonicalize(&base_dir)
            .map_err(|_| "Папка загрузок Lumen пока не создана".to_string())?;
        let canon_target = fs::canonicalize(&path)
            .map_err(|_| "Файл уже удалён".to_string())?;
        if canon_target.parent() != Some(canon_base.as_path()) || !canon_target.is_file() {
            return Err("Можно удалять только файлы из папки загрузок Lumen".into());
        }
        fs::remove_file(&canon_target)
            .map_err(|e| format!("Не удалось удалить файл: {e}"))?;
        let _ = app.emit("phone:pc-files-changed", ());
        list_pc_files(&app)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_and_invalid_udp_beacons() {
        let ok = br#"{"app":"lumen-companion","version":1,"deviceName":"Pixel 9 Pro","androidVersion":"15","port":18765,"paired":false}"#;
        let parsed = parse_beacon_packet(ok, "192.168.1.50").unwrap();
        assert_eq!(parsed.host, "192.168.1.50");
        assert_eq!(parsed.port, 18765);
        assert_eq!(parsed.device_name, "Pixel 9 Pro");
        assert_eq!(parsed.android_version, "15");
        assert!(!parsed.paired);

        let wrong_app = br#"{"app":"other","deviceName":"X"}"#;
        assert!(parse_beacon_packet(wrong_app, "192.168.1.50").is_none());
        assert!(parse_beacon_packet(b"not-json", "192.168.1.50").is_none());
    }

    #[test]
    fn sanitizes_downloaded_filenames() {
        assert_eq!(sanitize_download_name("../../IMG:01*.jpg"), "IMG_01_.jpg");
        assert_eq!(
            sanitize_download_name("C:\\temp\\photo.png"),
            "photo.png"
        );
        assert_eq!(sanitize_download_name(".."), "lumen_media.bin");
    }

    #[test]
    fn builds_companion_urls() {
        assert_eq!(
            companion_url("192.168.1.50", 18765, "/api/status"),
            "http://192.168.1.50:18765/api/status"
        );
        assert_eq!(
            companion_url(" 127.0.0.1 ", 18765, "api/pair"),
            "http://127.0.0.1:18765/api/pair"
        );
    }

    #[test]
    fn builds_bottom_up_cf_dib_from_rgba() {
        // 2x2 image: top-left red (255,0,0,255), top-right green (0,255,0,255),
        // bottom-left blue (0,0,255,255), bottom-right white (255,255,255,255)
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, // top row
            0, 0, 255, 255, 255, 255, 255, 255, // bottom row
        ];
        let dib = build_cf_dib(2, 2, &rgba).unwrap();
        assert_eq!(dib.len(), 40 + 16);
        assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 32);
        // Bottom row comes first in bottom-up DIB as BGRA: blue then white
        assert_eq!(&dib[40..48], &[255, 0, 0, 255, 255, 255, 255, 255]);
        // Top row comes second as BGRA: red=(0,0,255,255), green=(0,255,0,255)
        assert_eq!(&dib[48..56], &[0, 0, 255, 255, 0, 255, 0, 255]);
    }

    #[test]
    fn classifies_pc_file_kinds_and_unique_paths() {
        assert_eq!(classify_file_kind("photo.HEIC"), "image");
        assert_eq!(classify_file_kind("clip.mp4"), "video");
        assert_eq!(classify_file_kind("track.mp3"), "audio");
        assert_eq!(classify_file_kind("report.pdf"), "doc");
        assert_eq!(classify_file_kind("bundle.zip"), "archive");
        assert_eq!(classify_file_kind("binary.dat"), "file");

        let dir = std::env::temp_dir().join("lumen_test_unique_dl");
        let _ = fs::create_dir_all(&dir);
        let unique = unique_target_path(&dir, "nonexistent_12345.txt");
        assert_eq!(unique.file_name().unwrap().to_str().unwrap(), "nonexistent_12345.txt");
    }

    #[test]
    fn calculates_clamped_download_percent() {
        assert_eq!(download_percent(500, 0), 0);
        assert_eq!(download_percent(0, 1000), 0);
        assert_eq!(download_percent(250, 1000), 25);
        assert_eq!(download_percent(1500, 1000), 100);
    }

    #[test]
    fn computes_standard_sha256_and_qr_payload() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            qr_pair_hash("482 917"),
            sha256_hex(b"482917:lumen-qr")
        );
        assert_eq!(normalize_pair_code("482 917").as_deref(), Some("482917"));
        assert!(normalize_pair_code("12345").is_none());
        let code = generate_pair_code();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));

        let qr = build_qr_payload(
            &["192.168.1.10".to_string(), "10.0.0.5".to_string()],
            18767,
            "482917",
            "My PC",
        );
        assert_eq!(
            qr,
            "lumen://pair?v=1&h=192.168.1.10,10.0.0.5&p=18767&c=482917&n=My%20PC"
        );
    }

    #[test]
    fn parses_beacon_with_qr_pair_hash() {
        let hash = qr_pair_hash("482917");
        let payload = format!(
            r#"{{"app":"lumen-companion","version":1,"deviceName":"Pixel 9","androidVersion":"15","port":18765,"paired":false,"qrPairHash":"{hash}"}}"#
        );
        let (dev, parsed_hash) = parse_beacon_packet_full(payload.as_bytes(), "192.168.1.55").unwrap();
        assert_eq!(dev.host, "192.168.1.55");
        assert_eq!(parsed_hash.as_deref(), Some(hash.as_str()));
    }
}
