//! Прогресс печати Bambu Lab по локальному MQTT (порт 8883, пользователь bblp).

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use native_tls::TlsConnector;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, State};

use crate::core::secrets::{protect_string, unprotect_string};
use crate::core::state::{guard, AppState, PanelState};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BambuConfig {
    pub host: String,
    pub serial: String,
    pub code: String,
}

impl BambuConfig {
    fn ready(&self) -> bool {
        !self.host.trim().is_empty()
            && !self.serial.trim().is_empty()
            && !self.code.trim().is_empty()
    }
}

#[derive(Clone, Default)]
struct PrintNow {
    pct: Option<u8>,
    left: Option<u32>,
    name: String,
    state: String,
    nozzle: Option<f32>,
    bed: Option<f32>,
    error: bool,
}

pub fn spawn(app: AppHandle) {
    thread::Builder::new()
        .name("lumen-bambu".into())
        .spawn(move || run(app))
        .ok();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Idle {
    None,
    Config,
    Panel,
}

fn run(app: AppHandle) {
    let mut now = PrintNow::default();
    let mut idle = Idle::None;
    loop {
        if !crate::core::catalog::enabled(&app, "panel") {
            if idle != Idle::Panel {
                idle = Idle::Panel;
                now = PrintNow::default();
                publish(&app, &now, false);
            }
            thread::sleep(Duration::from_secs(3));
            continue;
        }
        let Some(root) = app.try_state::<AppState>().map(|state| state.root.clone()) else {
            thread::sleep(Duration::from_secs(2));
            continue;
        };
        let cfg = load(&root);
        if !cfg.ready() {
            if idle != Idle::Config {
                crate::core::debug::event("bambu нет настроек");
                idle = Idle::Config;
            }
            now = PrintNow::default();
            publish(&app, &now, false);
            thread::sleep(Duration::from_secs(3));
            continue;
        }
        if !panel_up(&app) {
            if idle != Idle::Panel {
                crate::core::debug::event("bambu ждёт панель");
                idle = Idle::Panel;
                now = PrintNow::default();
                publish(&app, &now, false);
            }
            thread::sleep(Duration::from_secs(2));
            continue;
        }
        idle = Idle::None;
        if session(&app, &cfg, &mut now).is_err() && panel_up(&app) {
            crate::core::debug::event("bambu обрыв");
            if now.state.is_empty() {
                publish(&app, &now, false);
            }
            thread::sleep(Duration::from_secs(5));
        }
    }
}

fn panel_up(app: &AppHandle) -> bool {
    app.try_state::<PanelState>()
        .is_some_and(|state| guard(&state.live).linked)
}

fn publish(app: &AppHandle, now: &PrintNow, linked: bool) {
    let Some(state) = app.try_state::<PanelState>() else {
        return;
    };
    let mut live = guard(&state.live);
    if !linked && now.state.is_empty() {
        live.print_pct = None;
        live.print_left = None;
        live.print_name.clear();
        live.print_state = "off".into();
        live.print_nozzle = None;
        live.print_bed = None;
        live.print_error = false;
        return;
    }
    live.print_pct = now.pct;
    live.print_left = now.left;
    live.print_name = now.name.clone();
    live.print_state = now.state.clone();
    live.print_nozzle = now.nozzle;
    live.print_bed = now.bed;
    live.print_error = now.error || now.state == "fail";
}

fn session(app: &AppHandle, cfg: &BambuConfig, now: &mut PrintNow) -> Result<(), ()> {
    if !panel_up(app) {
        return Ok(());
    }
    let host = cfg.host.trim();
    let serial = cfg.serial.trim();
    let addr = (host, 8883u16)
        .to_socket_addrs()
        .map_err(|_| ())?
        .next()
        .ok_or(())?;
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(4)).map_err(|_| ())?;
    tcp.set_read_timeout(Some(Duration::from_secs(8))).ok();
    tcp.set_write_timeout(Some(Duration::from_secs(4))).ok();
    let connector = TlsConnector::builder()
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .build()
        .map_err(|_| ())?;
    let mut stream = connector.connect(host, tcp).map_err(|_| ())?;
    stream
        .write_all(&connect_packet("lumen-panel", "bblp", cfg.code.trim()))
        .map_err(|_| ())?;
    let (kind, body) = read_packet(&mut stream)?;
    if kind != 0x20 || body.get(1).copied().unwrap_or(1) != 0 {
        return Err(());
    }
    let topic = format!("device/{serial}/report");
    stream.write_all(&subscribe(&topic, 1)).map_err(|_| ())?;
    let ask = format!("device/{serial}/request");
    let push = r#"{"pushing":{"sequence_id":"0","command":"pushall"}}"#;
    stream
        .write_all(&publish_packet(&ask, push))
        .map_err(|_| ())?;
    crate::core::debug::event(format!("bambu сессия {host}"));
    loop {
        if !panel_up(app) {
            return Ok(());
        }
        let (kind, body) = match read_packet(&mut stream) {
            Ok(packet) => packet,
            Err(()) if !panel_up(app) => return Ok(()),
            Err(()) => return Err(()),
        };
        if kind & 0xF0 != 0x30 || body.len() < 2 {
            continue;
        }
        let tlen = u16::from_be_bytes([body[0], body[1]]) as usize;
        let start = 2 + tlen;
        if start > body.len() {
            continue;
        }
        let Ok(text) = std::str::from_utf8(&body[start..]) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            continue;
        };
        if merge(now, &value) {
            publish(app, now, true);
            crate::core::debug::event(format!(
                "bambu {} {}% сопло={} стол={}",
                now.state,
                now.pct
                    .map(|pct| pct.to_string())
                    .unwrap_or_else(|| "—".into()),
                now.nozzle
                    .map(|temp| format!("{temp:.0}"))
                    .unwrap_or_else(|| "—".into()),
                now.bed
                    .map(|temp| format!("{temp:.0}"))
                    .unwrap_or_else(|| "—".into()),
            ));
        }
    }
}

fn merge(now: &mut PrintNow, root: &Value) -> bool {
    let Some(print) = root.get("print") else {
        return false;
    };
    let mut changed = false;
    if let Some(value) = print.get("mc_percent").and_then(Value::as_u64) {
        now.pct = Some(value.min(100) as u8);
        changed = true;
    }
    if let Some(value) = print.get("mc_remaining_time").and_then(Value::as_u64) {
        now.left = Some(value.min(u32::MAX as u64) as u32);
        changed = true;
    }
    if let Some(name) =
        text_field(print, "subtask_name").or_else(|| text_field(print, "gcode_file"))
    {
        let name = name
            .trim_end_matches(".gcode")
            .chars()
            .take(40)
            .collect::<String>();
        if now.name != name {
            now.name = name;
            changed = true;
        }
    }
    if let Some(value) = temp_field(print, "nozzle_temper") {
        if now
            .nozzle
            .map(|item| (item - value).abs() > 0.4)
            .unwrap_or(true)
        {
            now.nozzle = Some(value);
            changed = true;
        }
    }
    if let Some(value) = temp_field(print, "bed_temper") {
        if now
            .bed
            .map(|item| (item - value).abs() > 0.4)
            .unwrap_or(true)
        {
            now.bed = Some(value);
            changed = true;
        }
    }
    if let Some(flag) = error_flag(print) {
        if now.error != flag {
            now.error = flag;
            changed = true;
        }
    }
    if let Some(raw) = print.get("gcode_state").and_then(Value::as_str) {
        let state = map_state(raw);
        if state == "idle" {
            now.pct = Some(0);
            now.left = None;
            now.name.clear();
        }
        if now.state != state {
            now.state = state;
            changed = true;
        }
    }
    changed
}

fn temp_field(print: &Value, key: &str) -> Option<f32> {
    print
        .get(key)
        .and_then(|value| match value {
            Value::Number(number) => number.as_f64().map(|item| item as f32),
            Value::String(text) => text.parse::<f32>().ok(),
            _ => None,
        })
        .filter(|item| item.is_finite() && *item >= 0.0 && *item < 400.0)
}

fn error_flag(print: &Value) -> Option<bool> {
    let mut seen = false;
    let mut bad = false;
    if let Some(value) = print.get("print_error") {
        seen = true;
        bad |= match value {
            Value::Number(number) => number.as_u64().unwrap_or(0) != 0,
            Value::String(text) => {
                let text = text.trim();
                !text.is_empty()
                    && text != "0"
                    && !text.eq_ignore_ascii_case("0x0")
                    && !text.eq_ignore_ascii_case("0x00000000")
            }
            _ => false,
        };
    }
    if let Some(list) = print.get("hms").and_then(Value::as_array) {
        seen = true;
        bad |= !list.is_empty();
    }
    seen.then_some(bad)
}

fn text_field(print: &Value, key: &str) -> Option<String> {
    print
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
}

fn map_state(raw: &str) -> String {
    match raw {
        "IDLE" => "idle",
        "RUNNING" => "run",
        "PAUSE" => "pause",
        "FINISH" => "done",
        "FAILED" => "fail",
        "PREPARE" => "prep",
        _ => "run",
    }
    .into()
}

fn connect_packet(client: &str, user: &str, pass: &str) -> Vec<u8> {
    let mut body = Vec::new();
    put_str(&mut body, "MQTT");
    body.push(4);
    body.push(0xC2);
    body.extend_from_slice(&30u16.to_be_bytes());
    put_str(&mut body, client);
    put_str(&mut body, user);
    put_str(&mut body, pass);
    frame(0x10, &body)
}

fn subscribe(topic: &str, packet_id: u16) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&packet_id.to_be_bytes());
    put_str(&mut body, topic);
    body.push(0);
    frame(0x82, &body)
}

fn publish_packet(topic: &str, payload: &str) -> Vec<u8> {
    let mut body = Vec::new();
    put_str(&mut body, topic);
    body.extend_from_slice(payload.as_bytes());
    frame(0x30, &body)
}

fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend(remaining(body.len()));
    out.extend_from_slice(body);
    out
}

fn put_str(out: &mut Vec<u8>, value: &str) {
    let bytes = value.as_bytes();
    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn remaining(mut len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut byte = (len % 128) as u8;
        len /= 128;
        if len > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
    out
}

fn read_packet(stream: &mut impl Read) -> Result<(u8, Vec<u8>), ()> {
    let mut head = [0u8; 1];
    stream.read_exact(&mut head).map_err(|_| ())?;
    let mut len = 0usize;
    let mut mul = 1usize;
    for _ in 0..4 {
        let mut byte = [0u8; 1];
        stream.read_exact(&mut byte).map_err(|_| ())?;
        len += (byte[0] & 0x7F) as usize * mul;
        if byte[0] & 0x80 == 0 {
            break;
        }
        mul *= 128;
        if mul > 128 * 128 * 128 {
            return Err(());
        }
    }
    if len > 256 * 1024 {
        return Err(());
    }
    let mut body = vec![0u8; len];
    if len > 0 {
        stream.read_exact(&mut body).map_err(|_| ())?;
    }
    Ok((head[0], body))
}

fn path_of(root: &Path) -> PathBuf {
    root.join("bambu.json")
}

pub fn load(root: &Path) -> BambuConfig {
    let mut cfg: BambuConfig = std::fs::read(path_of(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    if !cfg.code.is_empty() {
        cfg.code = unprotect_string(&cfg.code).unwrap_or_default();
    }
    cfg
}

fn save(root: &Path, cfg: &BambuConfig) -> Result<(), String> {
    let disk = BambuConfig {
        host: cfg.host.clone(),
        serial: cfg.serial.clone(),
        code: protect_string(&cfg.code)?,
    };
    let bytes = serde_json::to_vec_pretty(&disk).map_err(|err| err.to_string())?;
    std::fs::write(path_of(root), bytes).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn bambu_get(state: State<'_, AppState>) -> BambuConfig {
    load(&state.root)
}

#[tauri::command]
pub fn bambu_save(
    state: State<'_, AppState>,
    host: String,
    serial: String,
    code: String,
) -> Result<(), String> {
    save(
        &state.root,
        &BambuConfig {
            host: host.trim().to_string(),
            serial: serial.trim().to_string(),
            code: code.trim().to_string(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{load, merge, path_of, save, BambuConfig, PrintNow};
    use serde_json::json;

    #[test]
    fn partial_report_keeps_the_job_name() {
        let mut now = PrintNow::default();
        assert!(merge(
            &mut now,
            &json!({"print": {"gcode_state": "RUNNING", "subtask_name": "lid", "mc_percent": 12, "mc_remaining_time": 90, "nozzle_temper": 215.2, "bed_temper": 58.0}})
        ));
        assert!(merge(&mut now, &json!({"print": {"mc_percent": 40}})));
        assert_eq!(now.pct, Some(40));
        assert_eq!(now.name, "lid");
        assert_eq!(now.left, Some(90));
        assert_eq!(now.state, "run");
        assert_eq!(now.nozzle, Some(215.2));
        assert_eq!(now.bed, Some(58.0));
        assert!(!now.error);
    }

    #[test]
    fn idle_clears_the_job() {
        let mut now = PrintNow {
            pct: Some(80),
            left: Some(5),
            name: "lid".into(),
            state: "run".into(),
            nozzle: Some(200.0),
            bed: Some(60.0),
            error: false,
        };
        merge(&mut now, &json!({"print": {"gcode_state": "IDLE"}}));
        assert_eq!(now.state, "idle");
        assert!(now.name.is_empty());
        assert_eq!(now.pct, Some(0));
        assert!(now.left.is_none());
        assert_eq!(now.nozzle, Some(200.0));
        assert_eq!(now.bed, Some(60.0));
    }

    #[test]
    fn hms_and_print_error_toggle() {
        let mut now = PrintNow::default();
        assert!(merge(
            &mut now,
            &json!({"print": {"print_error": 0, "hms": [{"attr": 1, "code": 2}]}})
        ));
        assert!(now.error);
        assert!(merge(
            &mut now,
            &json!({"print": {"hms": [], "print_error": "0"}})
        ));
        assert!(!now.error);
        assert!(merge(
            &mut now,
            &json!({"print": {"print_error": "0x0500C010"}})
        ));
        assert!(now.error);
    }

    #[test]
    fn code_is_protected_on_disk() {
        let root = std::env::temp_dir().join(format!("lumen-bambu-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        save(
            &root,
            &BambuConfig {
                host: "192.168.1.50".into(),
                serial: "01P00A".into(),
                code: "12345678".into(),
            },
        )
        .unwrap();
        let raw = std::fs::read_to_string(path_of(&root)).unwrap();
        assert!(raw.contains("dpapi:"));
        assert!(!raw.contains("12345678"));
        let loaded = load(&root);
        assert_eq!(loaded.code, "12345678");
        let _ = std::fs::remove_dir_all(&root);
    }
}
