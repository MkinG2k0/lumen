use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, SW_SHOWNORMAL};

use crate::core::debug;
use crate::core::state::guard;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HELPER_EXE_NAME: &str = "lumen-hwmon.exe";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HwSensor {
    pub id: String,
    pub hardware_id: String,
    pub hardware_name: String,
    pub hardware_type: String,
    pub name: String,
    pub sensor_type: String,
    pub unit: String,
    pub index: i32,
    pub default_hidden: bool,
    pub value: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub avg: Option<f64>,
    pub sample_count: u64,
    pub has_control: bool,
    pub control_id: Option<String>,
    pub control_min: Option<f64>,
    pub control_max: Option<f64>,
    pub control_mode: Option<String>,
    pub software_value: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HwNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub hardware_type: String,
    pub sensors: Vec<HwSensor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HwMonSnapshot {
    pub ts: i64,
    pub connected: bool,
    pub elevated: bool,
    pub helper_found: bool,
    pub motherboard_detected: bool,
    #[serde(default)]
    pub ring0_open: bool,
    #[serde(default)]
    pub driver_status: Option<String>,
    pub error: Option<String>,
    pub hardware: Vec<HwNode>,
}

impl HwMonSnapshot {
    pub fn empty() -> Self {
        Self {
            ts: 0,
            connected: false,
            elevated: is_process_elevated(),
            helper_found: true,
            motherboard_detected: false,
            ring0_open: false,
            driver_status: None,
            error: None,
            hardware: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct AccumStat {
    min: f64,
    max: f64,
    sum: f64,
    count: u64,
}

impl AccumStat {
    fn push(&mut self, val: f64) {
        if !val.is_finite() {
            return;
        }
        if self.count == 0 {
            self.min = val;
            self.max = val;
            self.sum = val;
            self.count = 1;
        } else {
            if val < self.min {
                self.min = val;
            }
            if val > self.max {
                self.max = val;
            }
            self.sum += val;
            self.count += 1;
        }
    }

    fn avg(&self) -> Option<f64> {
        if self.count == 0 {
            None
        } else {
            Some((self.sum / self.count as f64 * 1000.0).round() / 1000.0)
        }
    }
}

pub struct HwMonState {
    pub snapshot: Mutex<HwMonSnapshot>,
    stats: Mutex<HashMap<String, AccumStat>>,
    writer: Mutex<Option<TcpStream>>,
    want_elevated: AtomicBool,
    restart_flag: AtomicBool,
    shutdown_flag: AtomicBool,
    control_tx: Mutex<Option<mpsc::Sender<String>>>,
    sticky_error: Mutex<Option<(Instant, String)>>,
}

impl Default for HwMonState {
    fn default() -> Self {
        Self {
            snapshot: Mutex::new(HwMonSnapshot::empty()),
            stats: Mutex::new(HashMap::new()),
            writer: Mutex::new(None),
            want_elevated: AtomicBool::new(false),
            restart_flag: AtomicBool::new(false),
            shutdown_flag: AtomicBool::new(false),
            control_tx: Mutex::new(None),
            sticky_error: Mutex::new(None),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMsg {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    elevated: Option<bool>,
    #[serde(default)]
    ring0_open: Option<bool>,
    #[serde(default)]
    driver_status: Option<String>,
    #[serde(default)]
    ts: Option<i64>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    hardware: Vec<RawHardware>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHardware {
    id: String,
    #[serde(default)]
    parent_id: Option<String>,
    name: String,
    hardware_type: String,
    #[serde(default)]
    sensors: Vec<RawSensor>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSensor {
    id: String,
    name: String,
    sensor_type: String,
    index: i32,
    #[serde(default)]
    default_hidden: bool,
    value: Option<f64>,
    #[allow(dead_code)]
    min: Option<f64>,
    #[allow(dead_code)]
    max: Option<f64>,
    #[serde(default)]
    has_control: bool,
    control_id: Option<String>,
    control_min: Option<f64>,
    control_max: Option<f64>,
    control_mode: Option<String>,
    software_value: Option<f64>,
}

pub fn is_process_elevated() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

pub fn unit_for_sensor_type(sensor_type: &str) -> &'static str {
    match sensor_type {
        "Temperature" => "°C",
        "Voltage" => "V",
        "Clock" => "MHz",
        "Load" | "Control" | "Level" => "%",
        "Power" => "W",
        "Fan" => "RPM",
        "Flow" => "L/h",
        "Data" => "GB",
        "SmallData" => "MB",
        "Throughput" => "B/s",
        "Energy" => "mWh",
        "Noise" => "dBA",
        "TimeSpan" => "s",
        "Factor" | "Current" => match sensor_type {
            "Current" => "A",
            _ => "×",
        },
        _ => "",
    }
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        loop {
            let state = match app.try_state::<HwMonState>() {
                Some(s) => s,
                None => {
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }
            };
            if state.shutdown_flag.load(Ordering::Relaxed) {
                break;
            }
            if !any_consumer_enabled(&app) {
                set_disconnected(&app, None);
                thread::sleep(Duration::from_millis(900));
                continue;
            }
            state.restart_flag.store(false, Ordering::Relaxed);
            run_session(&app);
            if state.shutdown_flag.load(Ordering::Relaxed) {
                break;
            }
            let fast = state.want_elevated.load(Ordering::Relaxed)
                || state.restart_flag.load(Ordering::Relaxed);
            thread::sleep(Duration::from_millis(if fast { 120 } else { 800 }));
        }
    });
}

fn any_consumer_enabled(app: &AppHandle) -> bool {
    crate::core::catalog::enabled(app, "sensors")
        || crate::core::catalog::enabled(app, "fans")
        || crate::core::catalog::enabled(app, "hud")
}

fn find_helper_exe(app: &AppHandle) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("hwmon").join(HELPER_EXE_NAME));
            candidates.push(dir.join("resources").join("hwmon").join(HELPER_EXE_NAME));
        }
    }
    if let Ok(res_dir) = app.path().resource_dir() {
        candidates.push(res_dir.join("hwmon").join(HELPER_EXE_NAME));
        candidates.push(res_dir.join("resources").join("hwmon").join(HELPER_EXE_NAME));
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest_dir.join("resources").join("hwmon").join(HELPER_EXE_NAME));

    if cfg!(debug_assertions) {
        return candidates
            .into_iter()
            .filter(|path| path.is_file())
            .max_by_key(|path| std::fs::metadata(path).and_then(|m| m.modified()).ok());
    }

    candidates.into_iter().find(|path| path.is_file())
}

fn next_token() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{:016x}{:08x}{:08x}", nanos, std::process::id(), seq)
}

fn run_session(app: &AppHandle) {
    let Some(exe) = find_helper_exe(app) else {
        let state = app.state::<HwMonState>();
        let mut snap = guard(&state.snapshot);
        snap.connected = false;
        snap.helper_found = false;
        snap.error = Some("Не найден модуль сбора датчиков lumen-hwmon.exe".into());
        drop(snap);
        let _ = app.emit("hwmon-tick", read_snapshot(app));
        return;
    };

    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(err) => {
            set_disconnected(app, Some(format!("TCP порт hwmon: {err}")));
            return;
        }
    };
    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(err) => {
            set_disconnected(app, Some(format!("TCP адрес hwmon: {err}")));
            return;
        }
    };
    let _ = listener.set_nonblocking(true);

    let token = next_token();
    let pid = std::process::id();
    let args = format!("--port {port} --token {token} --parent-pid {pid} --interval 1000");

    let state = app.state::<HwMonState>();
    let use_runas = state.want_elevated.load(Ordering::Relaxed) && !is_process_elevated();

    let mut child_guard: Option<Child> = None;
    if use_runas {
        if let Err(err) = spawn_elevated(app, &exe, &args) {
            state.want_elevated.store(false, Ordering::Relaxed);
            let msg = format!(
                "Запуск с правами администратора отменён или не удался ({err}). Оставлен базовый режим."
            );
            *guard(&state.sticky_error) = Some((Instant::now() + Duration::from_secs(7), msg.clone()));
            set_disconnected(app, Some(msg));
            return;
        }
    } else {
        match Command::new(&exe)
            .args([
                "--port",
                &port.to_string(),
                "--token",
                &token,
                "--parent-pid",
                &pid.to_string(),
                "--interval",
                "1000",
            ])
            .current_dir(exe.parent().unwrap_or_else(|| Path::new(".")))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        {
            Ok(child) => child_guard = Some(child),
            Err(err) => {
                set_disconnected(app, Some(format!("Запуск lumen-hwmon: {err}")));
                return;
            }
        }
    }

    let wait_deadline = Instant::now() + Duration::from_secs(if use_runas { 25 } else { 8 });
    let stream = loop {
        if state.shutdown_flag.load(Ordering::Relaxed)
            || state.restart_flag.load(Ordering::Relaxed)
            || !any_consumer_enabled(app)
        {
            if let Some(mut c) = child_guard {
                let _ = c.kill();
            }
            return;
        }
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= wait_deadline {
                    if let Some(mut c) = child_guard {
                        let _ = c.kill();
                    }
                    if use_runas {
                        state.want_elevated.store(false, Ordering::Relaxed);
                    }
                    set_disconnected(app, Some("Таймаут подключения модуля датчиков".into()));
                    return;
                }
                thread::sleep(Duration::from_millis(80));
            }
            Err(err) => {
                if let Some(mut c) = child_guard {
                    let _ = c.kill();
                }
                set_disconnected(app, Some(format!("Ошибка подключения hwmon: {err}")));
                return;
            }
        }
    };
    drop(listener);

    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(450)));
    let writer_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(err) => {
            set_disconnected(app, Some(format!("Клонирование сокета hwmon: {err}")));
            return;
        }
    };

    let (tx, rx) = mpsc::channel::<String>();
    *guard(&state.control_tx) = Some(tx);
    *guard(&state.writer) = Some(writer_stream);

    // Writer thread drains commands cleanly without blocking reader
    let writer_app = app.clone();
    thread::spawn(move || {
        while let Ok(line) = rx.recv() {
            let st = writer_app.state::<HwMonState>();
            let mut w_guard = guard(&st.writer);
            let Some(ref mut sock) = *w_guard else {
                break;
            };
            if sock.write_all(line.as_bytes()).is_err()
                || sock.write_all(b"\n").is_err()
                || sock.flush().is_err()
            {
                break;
            }
        }
    });

    let mut reader = BufReader::new(stream);
    let mut authed = false;
    let mut buf = String::new();

    loop {
        if state.shutdown_flag.load(Ordering::Relaxed)
            || state.restart_flag.load(Ordering::Relaxed)
            || !any_consumer_enabled(app)
        {
            send_cmd(app, r#"{"cmd":"reset_all"}"#);
            send_cmd(app, r#"{"cmd":"quit"}"#);
            break;
        }

        buf.clear();
        match reader.read_line(&mut buf) {
            Ok(0) => {
                set_disconnected(app, Some("Модуль датчиков завершил работу".into()));
                break;
            }
            Ok(_) => {
                let trimmed = buf.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(msg) = serde_json::from_str::<RawMsg>(trimmed) else {
                    continue;
                };
                if msg.kind == "hello" {
                    if msg.token.as_deref() == Some(&token) {
                        authed = true;
                        let elevated = msg.elevated.unwrap_or(false);
                        let mut snap = guard(&state.snapshot);
                        snap.connected = true;
                        snap.elevated = elevated;
                        snap.helper_found = true;
                        snap.error = None;
                        debug::note("info", format!("hwmon подключен (elevated={elevated})"));
                    } else {
                        set_disconnected(app, Some("Неверный токен модуля датчиков".into()));
                        break;
                    }
                    continue;
                }
                if !authed {
                    continue;
                }
                if msg.kind == "error" {
                    let mut snap = guard(&state.snapshot);
                    snap.error = msg.message;
                    let cloned = snap.clone();
                    drop(snap);
                    let _ = app.emit("hwmon-tick", cloned);
                    continue;
                }
                if msg.kind == "snapshot" {
                    apply_snapshot(app, msg);
                }
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(err) => {
                set_disconnected(app, Some(format!("Связь с hwmon прервана: {err}")));
                break;
            }
        }
    }

    *guard(&state.control_tx) = None;
    *guard(&state.writer) = None;
    if let Some(mut c) = child_guard {
        let _ = c.wait();
    }
}

fn spawn_elevated(app: &AppHandle, exe: &Path, args: &str) -> Result<(), String> {
    let verb = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());
    let params = to_wide(args);
    let dir_str = exe
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| ".".into());
    let dir = to_wide(&dir_str);
    let parent_hwnd = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| HWND(h.0));

    let res = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
        ShellExecuteW(
            parent_hwnd,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR(dir.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    let code = res.0 as isize;
    if code <= 32 {
        return Err(if code == 5 {
            "отклонено в UAC (код 5)".into()
        } else {
            format!("код {code}")
        });
    }
    Ok(())
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn apply_snapshot(app: &AppHandle, msg: RawMsg) {
    let state = app.state::<HwMonState>();
    let mut stats = guard(&state.stats);
    let mut motherboard_detected = false;
    let mut seen_ids = HashSet::new();

    let hardware: Vec<HwNode> = msg
        .hardware
        .into_iter()
        .map(|hw| {
            if (hw.hardware_type == "SuperIO" || hw.hardware_type == "Motherboard")
                && !hw.sensors.is_empty()
            {
                motherboard_detected = true;
            }
            let hw_id = hw.id.clone();
            let hw_name = hw.name.clone();
            let hw_type = hw.hardware_type.clone();
            let sensors = hw
                .sensors
                .into_iter()
                .map(|raw| {
                    seen_ids.insert(raw.id.clone());
                    let entry = stats.entry(raw.id.clone()).or_default();
                    if let Some(v) = raw.value {
                        entry.push(v);
                    }
                    let (min, max, avg, sample_count) = if entry.count > 0 {
                        (
                            Some(entry.min),
                            Some(entry.max),
                            entry.avg(),
                            entry.count,
                        )
                    } else {
                        (raw.min, raw.max, raw.value, 0)
                    };
                    HwSensor {
                        id: raw.id,
                        hardware_id: hw_id.clone(),
                        hardware_name: hw_name.clone(),
                        hardware_type: hw_type.clone(),
                        name: raw.name,
                        unit: unit_for_sensor_type(&raw.sensor_type).into(),
                        sensor_type: raw.sensor_type,
                        index: raw.index,
                        default_hidden: raw.default_hidden,
                        value: raw.value,
                        min,
                        max,
                        avg,
                        sample_count,
                        has_control: raw.has_control,
                        control_id: raw.control_id,
                        control_min: raw.control_min,
                        control_max: raw.control_max,
                        control_mode: raw.control_mode,
                        software_value: raw.software_value,
                    }
                })
                .collect();
            HwNode {
                id: hw.id,
                parent_id: hw.parent_id,
                name: hw.name,
                hardware_type: hw.hardware_type,
                sensors,
            }
        })
        .collect();

    // Trim stale ids if hardware list shrunk significantly
    if stats.len() > seen_ids.len() + 64 {
        stats.retain(|k, _| seen_ids.contains(k));
    }
    drop(stats);

    let elevated = msg.elevated.unwrap_or_else(is_process_elevated);
    let sticky_err = {
        let mut st_err = guard(&state.sticky_error);
        if elevated {
            *st_err = None;
            None
        } else if let Some((until, ref text)) = *st_err {
            if Instant::now() < until {
                Some(text.clone())
            } else {
                *st_err = None;
                None
            }
        } else {
            None
        }
    };

    let snapshot = HwMonSnapshot {
        ts: msg.ts.unwrap_or_else(now_ms),
        connected: true,
        elevated,
        helper_found: true,
        motherboard_detected,
        ring0_open: msg.ring0_open.unwrap_or(motherboard_detected),
        driver_status: msg.driver_status,
        error: sticky_err,
        hardware,
    };
    *guard(&state.snapshot) = snapshot.clone();
    let _ = app.emit("hwmon-tick", snapshot);
}

fn set_disconnected(app: &AppHandle, error: Option<String>) {
    if let Some(state) = app.try_state::<HwMonState>() {
        let mut snap = guard(&state.snapshot);
        snap.connected = false;
        if error.is_some() {
            snap.error = error;
        }
        let cloned = snap.clone();
        drop(snap);
        let _ = app.emit("hwmon-tick", cloned);
    }
}

fn send_cmd(app: &AppHandle, json_line: &str) {
    if let Some(state) = app.try_state::<HwMonState>() {
        if let Some(ref tx) = *guard(&state.control_tx) {
            let _ = tx.send(json_line.to_string());
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn read_snapshot(app: &AppHandle) -> HwMonSnapshot {
    app.try_state::<HwMonState>()
        .map(|s| guard(&s.snapshot).clone())
        .unwrap_or_else(HwMonSnapshot::empty)
}

pub fn normalize_lpc_id(raw_id: &str) -> String {
    if !raw_id.to_ascii_lowercase().starts_with("/lpc/") {
        return raw_id.to_string();
    }
    let parts: Vec<&str> = raw_id.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 3 && parts[0].eq_ignore_ascii_case("lpc") && parts[2] == "0" {
        let mut out = String::with_capacity(raw_id.len());
        for (i, part) in parts.iter().enumerate() {
            if i == 2 {
                continue;
            }
            out.push('/');
            out.push_str(part);
        }
        return out;
    }
    raw_id.to_string()
}

pub fn resolve_sensor_id_in<'a>(snap: &'a HwMonSnapshot, raw_id: &str) -> Option<&'a HwSensor> {
    if raw_id.is_empty() {
        return None;
    }
    let norm_target = normalize_lpc_id(raw_id);
    for hw in &snap.hardware {
        for s in &hw.sensors {
            if s.id.eq_ignore_ascii_case(raw_id)
                || normalize_lpc_id(&s.id).eq_ignore_ascii_case(&norm_target)
                || s.control_id.as_deref().is_some_and(|cid| {
                    cid.eq_ignore_ascii_case(raw_id)
                        || normalize_lpc_id(cid).eq_ignore_ascii_case(&norm_target)
                })
            {
                return Some(s);
            }
        }
    }
    // Compatibility mapping for FanControl NVApiWrapper IDs -> LibreHardwareMonitor /gpu-nvidia/...
    if raw_id.starts_with("NVApiWrapper/") {
        let lower = raw_id.to_ascii_lowercase();
        let wanted_type = if lower.contains("/control/") {
            Some("Control")
        } else if lower.contains("/fan/") {
            Some("Fan")
        } else if lower.contains("/sensor/") {
            Some("Temperature")
        } else {
            None
        };
        let wanted_idx: usize = lower
            .rsplit('/')
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if let Some(sensor_type) = wanted_type {
            let mut matches: Vec<&HwSensor> = snap
                .hardware
                .iter()
                .filter(|hw| hw.hardware_type.starts_with("Gpu"))
                .flat_map(|hw| hw.sensors.iter())
                .filter(|s| s.sensor_type == sensor_type)
                .collect();
            matches.sort_by_key(|s| s.index);
            if let Some(found) = matches.get(wanted_idx).or_else(|| matches.first()) {
                return Some(found);
            }
        }
    }
    None
}

#[allow(dead_code)]
pub fn get_sensor_value(app: &AppHandle, raw_id: &str) -> Option<f64> {
    let snap = read_snapshot(app);
    resolve_sensor_id_in(&snap, raw_id).and_then(|s| s.value)
}

pub fn set_control(app: &AppHandle, raw_id: &str, percent: f64) -> Result<(), String> {
    let snap = read_snapshot(app);
    if !snap.connected {
        return Err("Модуль датчиков не подключён".into());
    }
    let resolved_id = resolve_sensor_id_in(&snap, raw_id)
        .and_then(|s| s.control_id.clone().or_else(|| Some(s.id.clone())))
        .unwrap_or_else(|| raw_id.to_string());
    let clamped = percent.clamp(0.0, 100.0);
    let payload = serde_json::json!({
        "cmd": "set_control",
        "id": resolved_id,
        "percent": clamped,
    })
    .to_string();
    send_cmd(app, &payload);
    Ok(())
}

pub fn reset_control(app: &AppHandle, raw_id: &str) -> Result<(), String> {
    let snap = read_snapshot(app);
    let resolved_id = resolve_sensor_id_in(&snap, raw_id)
        .and_then(|s| s.control_id.clone().or_else(|| Some(s.id.clone())))
        .unwrap_or_else(|| raw_id.to_string());
    let payload = serde_json::json!({
        "cmd": "reset_control",
        "id": resolved_id,
    })
    .to_string();
    send_cmd(app, &payload);
    Ok(())
}

pub fn reset_all_controls(app: &AppHandle) {
    send_cmd(app, r#"{"cmd":"reset_all"}"#);
}

pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<HwMonState>() {
        state.shutdown_flag.store(true, Ordering::Relaxed);
        send_cmd(app, r#"{"cmd":"reset_all"}"#);
        send_cmd(app, r#"{"cmd":"quit"}"#);
    }
}

#[tauri::command]
pub fn hwmon_snapshot(app: AppHandle) -> Result<HwMonSnapshot, String> {
    let state = app.state::<crate::core::state::AppState>();
    let allow = crate::core::catalog::require(&state, "sensors")
        .or_else(|_| crate::core::catalog::require(&state, "fans"))
        .or_else(|_| crate::core::catalog::require(&state, "hud"));
    allow?;
    Ok(read_snapshot(&app))
}

#[tauri::command]
pub fn hwmon_reset_stats(app: AppHandle) -> Result<HwMonSnapshot, String> {
    let app_state = app.state::<crate::core::state::AppState>();
    crate::core::catalog::require(&app_state, "sensors")
        .or_else(|_| crate::core::catalog::require(&app_state, "hud"))?;
    let state = app.state::<HwMonState>();
    guard(&state.stats).clear();
    send_cmd(&app, r#"{"cmd":"reset_minmax"}"#);
    Ok(read_snapshot(&app))
}

#[tauri::command]
pub fn hwmon_poll_now(app: AppHandle) -> Result<(), String> {
    let app_state = app.state::<crate::core::state::AppState>();
    crate::core::catalog::require(&app_state, "sensors")
        .or_else(|_| crate::core::catalog::require(&app_state, "fans"))
        .or_else(|_| crate::core::catalog::require(&app_state, "hud"))?;
    send_cmd(&app, r#"{"cmd":"poll_now"}"#);
    Ok(())
}

#[tauri::command]
pub fn hwmon_elevate(app: AppHandle) -> Result<(), String> {
    let app_state = app.state::<crate::core::state::AppState>();
    crate::core::catalog::require(&app_state, "sensors")
        .or_else(|_| crate::core::catalog::require(&app_state, "fans"))
        .or_else(|_| crate::core::catalog::require(&app_state, "hud"))?;
    if is_process_elevated() || read_snapshot(&app).elevated {
        return Ok(());
    }
    unsafe {
        let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
    }
    let state = app.state::<HwMonState>();
    *guard(&state.sticky_error) = None;
    state.want_elevated.store(true, Ordering::Relaxed);
    state.restart_flag.store(true, Ordering::Relaxed);
    send_cmd(&app, r#"{"cmd":"reset_all"}"#);
    send_cmd(&app, r#"{"cmd":"quit"}"#);
    Ok(())
}

#[tauri::command]
pub fn hwmon_reopen(app: AppHandle) -> Result<(), String> {
    let app_state = app.state::<crate::core::state::AppState>();
    crate::core::catalog::require(&app_state, "sensors")
        .or_else(|_| crate::core::catalog::require(&app_state, "fans"))
        .or_else(|_| crate::core::catalog::require(&app_state, "hud"))?;
    if let Some(state) = app.try_state::<HwMonState>() {
        guard(&state.snapshot).error = None;
    }
    send_cmd(&app, r#"{"cmd":"reopen"}"#);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{resolve_sensor_id_in, unit_for_sensor_type, AccumStat, HwMonSnapshot, HwNode, HwSensor};

    #[test]
    fn accum_stat_tracks_min_max_avg() {
        let mut s = AccumStat::default();
        s.push(40.0);
        s.push(60.0);
        s.push(50.0);
        assert_eq!(s.min, 40.0);
        assert_eq!(s.max, 60.0);
        assert_eq!(s.avg(), Some(50.0));
        assert_eq!(s.count, 3);
    }

    #[test]
    fn resolves_nvapiwrapper_compatibility_ids() {
        let snap = HwMonSnapshot {
            ts: 1,
            connected: true,
            elevated: true,
            helper_found: true,
            motherboard_detected: true,
            ring0_open: true,
            driver_status: None,
            error: None,
            hardware: vec![HwNode {
                id: "/gpu-nvidia/0".into(),
                parent_id: None,
                name: "RTX 4080 SUPER".into(),
                hardware_type: "GpuNvidia".into(),
                sensors: vec![
                    HwSensor {
                        id: "/gpu-nvidia/0/temperature/0".into(),
                        hardware_id: "/gpu-nvidia/0".into(),
                        hardware_name: "RTX 4080 SUPER".into(),
                        hardware_type: "GpuNvidia".into(),
                        name: "GPU Core".into(),
                        sensor_type: "Temperature".into(),
                        unit: "°C".into(),
                        index: 0,
                        default_hidden: false,
                        value: Some(38.0),
                        min: Some(35.0),
                        max: Some(40.0),
                        avg: Some(37.5),
                        sample_count: 2,
                        has_control: false,
                        control_id: None,
                        control_min: None,
                        control_max: None,
                        control_mode: None,
                        software_value: None,
                    },
                    HwSensor {
                        id: "/gpu-nvidia/0/control/1".into(),
                        hardware_id: "/gpu-nvidia/0".into(),
                        hardware_name: "RTX 4080 SUPER".into(),
                        hardware_type: "GpuNvidia".into(),
                        name: "GPU Fan".into(),
                        sensor_type: "Control".into(),
                        unit: "%".into(),
                        index: 1,
                        default_hidden: false,
                        value: Some(30.0),
                        min: Some(0.0),
                        max: Some(30.0),
                        avg: Some(30.0),
                        sample_count: 1,
                        has_control: true,
                        control_id: Some("/gpu-nvidia/0/control/1".into()),
                        control_min: Some(0.0),
                        control_max: Some(100.0),
                        control_mode: Some("Default".into()),
                        software_value: Some(0.0),
                    },
                ],
            }],
        };

        let temp = resolve_sensor_id_in(&snap, "NVApiWrapper/0-AD103-A/sensor/0").unwrap();
        assert_eq!(temp.id, "/gpu-nvidia/0/temperature/0");
        let ctrl = resolve_sensor_id_in(&snap, "NVApiWrapper/0-AD103-A/control/0").unwrap();
        assert_eq!(ctrl.id, "/gpu-nvidia/0/control/1");
    }

    #[test]
    fn maps_units_cleanly() {
        assert_eq!(unit_for_sensor_type("Temperature"), "°C");
        assert_eq!(unit_for_sensor_type("Fan"), "RPM");
        assert_eq!(unit_for_sensor_type("Voltage"), "V");
        assert_eq!(unit_for_sensor_type("Power"), "W");
    }

    #[test]
    fn normalizes_and_resolves_zero_indexed_lpc_identifiers() {
        use super::normalize_lpc_id;
        assert_eq!(normalize_lpc_id("/lpc/nct6687d/0/control/3"), "/lpc/nct6687d/control/3");
        assert_eq!(normalize_lpc_id("/lpc/nct6687d/0/fan/0"), "/lpc/nct6687d/fan/0");
        assert_eq!(normalize_lpc_id("/lpc/nct6687d/0"), "/lpc/nct6687d");
        assert_eq!(normalize_lpc_id("/lpc/nct6687d/1/control/0"), "/lpc/nct6687d/1/control/0");
        assert_eq!(normalize_lpc_id("/gpu-nvidia/0/control/1"), "/gpu-nvidia/0/control/1");

        let snap = HwMonSnapshot {
            ts: 1,
            connected: true,
            elevated: true,
            helper_found: true,
            motherboard_detected: true,
            ring0_open: true,
            driver_status: None,
            error: None,
            hardware: vec![HwNode {
                id: "/lpc/nct6687d/0".into(),
                parent_id: Some("/motherboard".into()),
                name: "Nuvoton NCT6687D".into(),
                hardware_type: "SuperIO".into(),
                sensors: vec![HwSensor {
                    id: "/lpc/nct6687d/0/control/3".into(),
                    hardware_id: "/lpc/nct6687d/0".into(),
                    hardware_name: "Nuvoton NCT6687D".into(),
                    hardware_type: "SuperIO".into(),
                    name: "System Fan #2".into(),
                    sensor_type: "Control".into(),
                    unit: "%".into(),
                    index: 3,
                    default_hidden: false,
                    value: Some(30.0),
                    min: Some(30.0),
                    max: Some(30.0),
                    avg: Some(30.0),
                    sample_count: 1,
                    has_control: true,
                    control_id: Some("/lpc/nct6687d/0/control/3/control".into()),
                    control_min: Some(0.0),
                    control_max: Some(100.0),
                    control_mode: Some("Default".into()),
                    software_value: Some(30.0),
                }],
            }],
        };

        let found = resolve_sensor_id_in(&snap, "/lpc/nct6687d/control/3").unwrap();
        assert_eq!(found.name, "System Fan #2");
    }
}
