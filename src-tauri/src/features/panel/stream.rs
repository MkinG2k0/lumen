//! Host → board JPEG stream over LAN HTTP.
//! Board polls `GET /frame.jpg` ~2 FPS; Wi‑Fi creds go over UART.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::core::models::PanelLive;
use crate::core::secrets::{protect_string, unprotect_string};
use crate::core::state::{guard, AppState, PanelState};

pub const STREAM_PORT: u16 = 17865;
const MAX_CONCURRENT_CLIENTS: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PanelWifiConfig {
    pub ssid: String,
    pub pass: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelStreamStatus {
    pub url: String,
    pub lan_ip: String,
    pub port: u16,
    pub seq: u64,
    pub age_ms: Option<u64>,
    pub bytes: usize,
    pub wifi: PanelWifiConfig,
    pub page: u8,
}

struct FrameSlot {
    jpeg: Vec<u8>,
    seq: u64,
    updated: Instant,
}

struct Hub {
    frame: Mutex<FrameSlot>,
    running: AtomicBool,
    active_clients: AtomicUsize,
    last_pull_ms: AtomicU64,
}

struct ClientGuard(Arc<Hub>);

impl Drop for ClientGuard {
    fn drop(&mut self) {
        self.0.active_clients.fetch_sub(1, Ordering::SeqCst);
    }
}

fn hub() -> &'static Arc<Hub> {
    static HUB: OnceLock<Arc<Hub>> = OnceLock::new();
    HUB.get_or_init(|| {
        Arc::new(Hub {
            frame: Mutex::new(FrameSlot {
                jpeg: Vec::new(),
                seq: 0,
                updated: Instant::now(),
            }),
            running: AtomicBool::new(false),
            active_clients: AtomicUsize::new(0),
            last_pull_ms: AtomicU64::new(0),
        })
    })
}

pub fn recently_polled(within_ms: u64) -> bool {
    let last = hub().last_pull_ms.load(Ordering::SeqCst);
    last != 0 && unix_ms().saturating_sub(last) <= within_ms
}

fn page_slot() -> &'static AtomicU8 {
    static PAGE: OnceLock<AtomicU8> = OnceLock::new();
    PAGE.get_or_init(|| AtomicU8::new(0))
}

pub fn current_page() -> u8 {
    page_slot().load(Ordering::SeqCst)
}

pub fn set_page(page: u8) {
    page_slot().store(page, Ordering::SeqCst);
}

pub fn bump_page(dir: i8, count: u8) -> u8 {
    let count = count.max(1);
    let cur = current_page() % count;
    let next = if dir < 0 {
        if cur == 0 {
            count - 1
        } else {
            cur - 1
        }
    } else {
        (cur + 1) % count
    };
    set_page(next);
    next
}

pub fn lan_ip() -> String {
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                let ip = addr.ip();
                if !ip.is_unspecified() && !ip.is_loopback() {
                    return ip.to_string();
                }
            }
        }
    }
    "127.0.0.1".into()
}

pub fn start(app: AppHandle) {
    let h = hub().clone();
    if h.running.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(move || serve(h, app));
}

fn write_503(mut stream: TcpStream, body: &[u8]) {
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let _ = write!(
        stream,
        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(body);
}

fn serve(h: Arc<Hub>, app: AppHandle) {
    let bind = format!("0.0.0.0:{STREAM_PORT}");
    let listener = match TcpListener::bind(&bind) {
        Ok(l) => l,
        Err(err) => {
            crate::core::debug::note("error", format!("поток {bind}: {err}"));
            h.running.store(false, Ordering::SeqCst);
            return;
        }
    };
    crate::core::debug::event(format!("поток слушает {bind}"));
    let _ = listener.set_nonblocking(false);
    loop {
        let Ok((stream, _)) = listener.accept() else {
            continue;
        };
        let prev = h.active_clients.fetch_add(1, Ordering::SeqCst);
        if prev >= MAX_CONCURRENT_CLIENTS {
            h.active_clients.fetch_sub(1, Ordering::SeqCst);
            write_503(stream, b"too many connections");
            continue;
        }
        let guard_slot = ClientGuard(h.clone());
        let h2 = h.clone();
        let app2 = app.clone();
        thread::spawn(move || {
            let _guard = guard_slot;
            handle_client(stream, h2, app2);
        });
    }
}

fn handle_client(mut stream: TcpStream, h: Arc<Hub>, app: AppHandle) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 1024];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    if !crate::core::catalog::enabled(&app, "panel") {
        let body = b"panel disabled";
        let _ = write!(
            stream,
            "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(body);
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let line = req.lines().next().unwrap_or("");
    let path = line.split_whitespace().nth(1).unwrap_or(line);
    crate::core::debug::event(format!("поток {path}"));
    if line.starts_with("GET /frame.jpg") || line.starts_with("GET /frame") {
        h.last_pull_ms.store(unix_ms(), Ordering::SeqCst);
        let jpeg = {
            let slot = h.frame.lock().unwrap_or_else(|e| e.into_inner());
            slot.jpeg.clone()
        };
        if jpeg.is_empty() {
            write_503(stream, b"no frame");
            return;
        }
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            jpeg.len()
        );
        let _ = stream.write_all(&jpeg);
        return;
    }
    if line.starts_with("GET /status") {
        let (seq, age, bytes) = {
            let slot = h.frame.lock().unwrap_or_else(|e| e.into_inner());
            let age = slot.updated.elapsed().as_millis() as u64;
            (slot.seq, age, slot.jpeg.len())
        };
        let body = format!(
            "{{\"seq\":{seq},\"ageMs\":{age},\"bytes\":{bytes},\"page\":{},\"port\":{STREAM_PORT}}}",
            current_page()
        );
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        return;
    }
    if line.starts_with("POST /touch") {
        // body: side=0|1  (optional query ?side=)
        let side = req
            .split("side=")
            .nth(1)
            .and_then(|s| s.chars().next())
            .and_then(|c| c.to_digit(10))
            .unwrap_or(1) as i8;
        let dir = if side == 0 { -1 } else { 1 };
        let count = app
            .try_state::<PanelState>()
            .map(|s| guard(&s.layout).pages.len().min(255) as u8)
            .unwrap_or(1);
        let _ = bump_page(dir, count);
        let body = b"ok";
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(body);
        return;
    }
    let body = b"lumen panel stream";
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(body);
}

pub fn push_bytes(jpeg: Vec<u8>) -> u64 {
    let mut slot = hub().frame.lock().unwrap_or_else(|e| e.into_inner());
    slot.seq = slot.seq.wrapping_add(1);
    slot.jpeg = jpeg;
    slot.updated = Instant::now();
    slot.seq
}

pub fn load_wifi(root: &Path) -> PanelWifiConfig {
    let path = root.join("panel.wifi.json");
    let mut cfg: PanelWifiConfig = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    if !cfg.pass.is_empty() {
        cfg.pass = unprotect_string(&cfg.pass).unwrap_or_default();
    }
    cfg
}

pub fn store_wifi(root: &Path, cfg: &PanelWifiConfig) -> Result<(), String> {
    let path = root.join("panel.wifi.json");
    let disk = PanelWifiConfig {
        ssid: cfg.ssid.clone(),
        pass: protect_string(&cfg.pass)?,
    };
    let text = serde_json::to_string_pretty(&disk).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub async fn panel_push_frame(app: AppHandle, jpeg_base64: String) -> Result<(), String> {
    crate::shell::off_ui(move || {
        let raw = jpeg_base64
            .strip_prefix("data:image/jpeg;base64,")
            .unwrap_or(jpeg_base64.as_str());
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(raw.trim())
            .map_err(|e| e.to_string())?;
        if bytes.len() < 100 {
            return Err("пустой кадр".into());
        }
        if bytes.len() > 400_000 {
            return Err("кадр слишком большой".into());
        }
        let seq = push_bytes(bytes.clone());
        let state = app.state::<AppState>();
        let panel = app.state::<PanelState>();
        let path = state.root.join("images").join("board-out.jpg");
        let _ = std::fs::create_dir_all(state.root.join("images"));
        let _ = std::fs::write(&path, &bytes);
        let data_url = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bytes)
        );
        let mut live = guard(&panel.live);
        live.frame_jpeg = Some(data_url);
        live.frame_w = Some(800);
        live.frame_h = Some(480);
        live.frame_age_ms = Some(unix_ms());
        live.frame_err = None;
        live.stream_seq = Some(seq);
        live.page = Some(current_page());
        Ok(())
    })
    .await?
}

#[tauri::command]
pub fn panel_stream_status(state: State<'_, AppState>) -> PanelStreamStatus {
    let ip = lan_ip();
    let wifi = load_wifi(&state.root);
    let (seq, age, bytes) = {
        let slot = hub().frame.lock().unwrap_or_else(|e| e.into_inner());
        let age = if slot.jpeg.is_empty() {
            None
        } else {
            Some(slot.updated.elapsed().as_millis() as u64)
        };
        (slot.seq, age, slot.jpeg.len())
    };
    PanelStreamStatus {
        url: format!("http://{ip}:{STREAM_PORT}/frame.jpg"),
        lan_ip: ip,
        port: STREAM_PORT,
        seq,
        age_ms: age,
        bytes,
        wifi,
        page: current_page(),
    }
}

#[tauri::command]
pub fn panel_wifi_get(state: State<'_, AppState>) -> PanelWifiConfig {
    load_wifi(&state.root)
}

#[tauri::command]
pub fn panel_wifi_set(
    state: State<'_, AppState>,
    ssid: String,
    pass: String,
) -> Result<PanelWifiConfig, String> {
    let cfg = PanelWifiConfig {
        ssid: ssid.trim().to_string(),
        pass: pass.to_string(),
    };
    store_wifi(&state.root, &cfg)?;
    Ok(cfg)
}

pub fn fill_live_stream(live: &mut PanelLive, root: &Path) {
    live.page = Some(current_page());
    live.stream_url = Some(format!("http://{}:{STREAM_PORT}/frame.jpg", lan_ip()));
    let wifi = load_wifi(root);
    live.wifi_ssid = if wifi.ssid.is_empty() {
        None
    } else {
        Some(wifi.ssid)
    };
}

#[cfg(test)]
mod tests {
    use super::{load_wifi, store_wifi, PanelWifiConfig};

    #[test]
    fn wifi_pass_is_protected_on_disk() {
        let root = std::env::temp_dir().join(format!("lumen-wifi-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        store_wifi(
            &root,
            &PanelWifiConfig {
                ssid: "MyHomeNet".into(),
                pass: "super-secret-wifi-pass".into(),
            },
        )
        .unwrap();
        let raw = std::fs::read_to_string(root.join("panel.wifi.json")).unwrap();
        assert!(raw.contains("dpapi:"));
        assert!(!raw.contains("super-secret-wifi-pass"));
        let loaded = load_wifi(&root);
        assert_eq!(loaded.ssid, "MyHomeNet");
        assert_eq!(loaded.pass, "super-secret-wifi-pass");
        let _ = std::fs::remove_dir_all(&root);
    }
}
