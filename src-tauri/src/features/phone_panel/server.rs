use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::core::debug;
use crate::core::state::{guard, AppState};
use crate::features::{audio, media, phone_companion};

use super::model::{PhonePanelConfig, DEFAULT_PHONE_PANEL_PORT};
use super::{ActiveClient, PhonePanelState};
use super::telemetry;

const WEBAPP_HTML: &str = include_str!("webapp.html");
const WEBAPP_VERSION: u32 = 5;
const MAX_SSE_CLIENTS: usize = 12;

struct ClientDropGuard {
    app: AppHandle,
    client_id: String,
}

impl Drop for ClientDropGuard {
    fn drop(&mut self) {
        if let Some(state) = self.app.try_state::<PhonePanelState>() {
            let removed = guard(&state.clients).remove(&self.client_id).is_some();
            if removed {
                let _ = self.app.emit("phone-panel:clients-changed", ());
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ControlRequest {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    action: String,
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    level: Option<u8>,
    #[serde(default)]
    delta: Option<i16>,
    #[serde(default)]
    muted: Option<bool>,
    #[serde(default)]
    position_ms: Option<i64>,
    #[serde(default)]
    profile_id: Option<String>,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    client_id: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    viewport: Option<String>,
    #[serde(default)]
    nx: Option<f32>,
    #[serde(default)]
    ny: Option<f32>,
    #[serde(default)]
    scale: Option<u32>,
}

pub fn run_server_loop(app: AppHandle) {
    let desired_port = app
        .try_state::<PhonePanelState>()
        .map(|s| guard(&s.config).port)
        .filter(|&p| p > 0)
        .unwrap_or(DEFAULT_PHONE_PANEL_PORT);

    let listener = TcpListener::bind(("0.0.0.0", desired_port))
        .or_else(|_| TcpListener::bind(("0.0.0.0", 0)));

    let Ok(listener) = listener else {
        debug::note("warn", "phone_panel: не удалось открыть TCP-порт веб-панели");
        return;
    };

    let bound_port = listener.local_addr().map(|a| a.port()).unwrap_or(desired_port);
    if let Some(state) = app.try_state::<PhonePanelState>() {
        *guard(&state.bound_port) = bound_port;
        state.running.store(true, Ordering::SeqCst);
    }
    debug::note("info", format!("phone_panel: веб-панель слушает 0.0.0.0:{bound_port}"));

    let _ = listener.set_nonblocking(true);

    loop {
        if let Some(state) = app.try_state::<PhonePanelState>() {
            if state.stop.load(Ordering::Relaxed) {
                state.running.store(false, Ordering::SeqCst);
                break;
            }
        } else {
            break;
        }

        match listener.accept() {
            Ok((stream, peer)) => {
                let conn_app = app.clone();
                thread::Builder::new()
                    .name("lumen-phone-panel-conn".into())
                    .spawn(move || handle_connection(conn_app, stream, peer.ip()))
                    .ok();
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(45));
            }
            Err(_) => break,
        }
    }
}

fn normalize_ip(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(|v4| v4.to_string())
            .unwrap_or_else(|| v6.to_string()),
    }
}

pub fn parse_query_params(raw_target: &str) -> (&str, HashMap<String, String>) {
    let mut query = HashMap::new();
    let Some((path, qs)) = raw_target.split_once('?') else {
        return (raw_target, query);
    };
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            let dk = urlencoding::decode(k).map(|c| c.into_owned()).unwrap_or_else(|_| k.to_string());
            let dv = urlencoding::decode(v).map(|c| c.into_owned()).unwrap_or_else(|_| v.to_string());
            query.insert(dk, dv);
        }
    }
    (path, query)
}

fn infer_device_label(ua: &str) -> String {
    let lower = ua.to_ascii_lowercase();
    if lower.contains("lumencompanion") {
        return "Lumen Companion".into();
    }
    if lower.contains("iphone") {
        return "iPhone".into();
    }
    if lower.contains("ipad") {
        return "iPad".into();
    }
    if lower.contains("android") {
        if let Some(idx) = ua.find("Android") {
            let tail = &ua[idx..];
            if let Some(semi) = tail.find(';') {
                let after = &tail[semi + 1..];
                if let Some(end) = after.find([';', ')']) {
                    let model = after[..end].trim();
                    if !model.is_empty() && model.len() <= 32 && !model.eq_ignore_ascii_case("K") {
                        return model.to_string();
                    }
                }
            }
        }
        return "Android".into();
    }
    if lower.contains("windows") || lower.contains("macintosh") || lower.contains("linux") {
        return "Браузер".into();
    }
    "Устройство".into()
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-Lumen-Token\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn is_authorized(cfg: &PhonePanelConfig, headers: &HashMap<String, String>, query: &HashMap<String, String>) -> bool {
    if !cfg.require_token {
        return true;
    }
    let expected = cfg.token.trim();
    if expected.is_empty() {
        return true;
    }
    if let Some(q) = query.get("t") {
        if phone_companion::constant_time_eq(q.trim(), expected) {
            return true;
        }
    }
    if let Some(h) = headers.get("x-lumen-token") {
        if phone_companion::constant_time_eq(h.trim(), expected) {
            return true;
        }
    }
    if let Some(auth) = headers.get("authorization") {
        if let Some(tok) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            if phone_companion::constant_time_eq(tok.trim(), expected) {
                return true;
            }
        }
    }
    false
}

fn handle_connection(app: AppHandle, mut stream: TcpStream, peer_ip: IpAddr) {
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
    let raw_target = parts.next().unwrap_or("/");
    let (path, query) = parse_query_params(raw_target);

    let mut headers = HashMap::new();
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
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_length = val.parse::<usize>().unwrap_or(0).min(64 * 1024);
            }
            headers.insert(key, val);
        }
    }

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-Lumen-Token\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    let Some(state) = app.try_state::<PhonePanelState>() else {
        write_response(&mut stream, "503 Service Unavailable", "text/plain; charset=utf-8", b"Not initialized");
        return;
    };
    let cfg = guard(&state.config).clone();

    if !cfg.enabled || !crate::core::catalog::enabled(&app, "phone_panel") {
        write_response(
            &mut stream,
            "503 Service Unavailable",
            "application/json; charset=utf-8",
            r#"{"error":"Панель телефона выключена в Lumen"}"#.as_bytes(),
        );
        return;
    }

    if method == "GET" && (path == "/" || path == "/index.html") {
        write_response(&mut stream, "200 OK", "text/html; charset=utf-8", WEBAPP_HTML.as_bytes());
        return;
    }

    if method == "GET" && path == "/manifest.webmanifest" {
        let profile = cfg.active_profile();
        let orient = if profile.orientation == "portrait" {
            "portrait"
        } else {
            "landscape"
        };
        let manifest = serde_json::json!({
            "name": "Lumen Panel",
            "short_name": "Lumen",
            "start_url": "/",
            "display": "fullscreen",
            "orientation": orient,
            "background_color": profile.theme.bg,
            "theme_color": profile.theme.bg,
        })
        .to_string();
        write_response(
            &mut stream,
            "200 OK",
            "application/manifest+json; charset=utf-8",
            manifest.as_bytes(),
        );
        return;
    }

    if method == "GET" && path == "/api/ping" {
        let body = serde_json::json!({
            "app": "lumen-phone-panel",
            "pcName": phone_companion::current_pc_name(),
            "usbPowerSync": cfg.usb_power_sync,
        })
        .to_string();
        write_response(
            &mut stream,
            "200 OK",
            "application/json; charset=utf-8",
            body.as_bytes(),
        );
        return;
    }

    if !is_authorized(&cfg, &headers, &query) {
        write_response(
            &mut stream,
            "401 Unauthorized",
            "application/json; charset=utf-8",
            r#"{"error":"Требуется токен доступа — отсканируй QR-код в Lumen"}"#.as_bytes(),
        );
        return;
    }

    if method == "GET" && path == "/api/state" {
        let ip_str = normalize_ip(peer_ip);
        let resolved_dev_id = query
            .get("d")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| phone_companion::device_id_for_ip(&app, &ip_str));
        let resolved_profile_id = cfg
            .profile_for_device(resolved_dev_id.as_deref())
            .id
            .clone();
        let include_media = cfg.has_widget_kind("media");
        let tel = telemetry::collect(&app, include_media);
        let rev = state.config_rev.load(Ordering::Relaxed);
        let payload = serde_json::json!({
            "rev": rev,
            "pcName": phone_companion::current_pc_name(),
            "deviceId": resolved_dev_id,
            "profileId": resolved_profile_id,
            "config": cfg,
            "telemetry": tel,
        })
        .to_string();
        write_response(&mut stream, "200 OK", "application/json; charset=utf-8", payload.as_bytes());
        return;
    }

    if method == "GET" && path == "/api/screen.mp4" {
        let mon_override = query
            .get("m")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let fps_override = query.get("fps").and_then(|s| s.parse::<u8>().ok());
        let q_override = query.get("q").and_then(|s| s.parse::<u8>().ok());
        let mw_override = query.get("mw").and_then(|s| s.parse::<u16>().ok());
        super::screen::handle_screen_h264(
            &app,
            stream,
            mon_override,
            fps_override,
            q_override,
            mw_override,
        );
        return;
    }

    if method == "GET" && (path == "/api/screen.mjpeg" || path == "/api/screen.stream") {
        let mon_override = query
            .get("m")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let fps_override = query.get("fps").and_then(|s| s.parse::<u8>().ok());
        let q_override = query.get("q").and_then(|s| s.parse::<u8>().ok());
        let mw_override = query.get("mw").and_then(|s| s.parse::<u16>().ok());
        let binary = path == "/api/screen.stream";
        super::screen::handle_screen_stream(
            &app,
            stream,
            binary,
            mon_override,
            fps_override,
            q_override,
            mw_override,
        );
        return;
    }

    if method == "GET" && path == "/api/stream" {
        let ip_str = normalize_ip(peer_ip);
        let resolved_dev_id = query
            .get("d")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| phone_companion::device_id_for_ip(&app, &ip_str));
        let ua = headers.get("user-agent").cloned().unwrap_or_default();
        let custom_label = query.get("name").cloned().filter(|s| !s.trim().is_empty());
        let viewport = query.get("vp").cloned().unwrap_or_default();
        handle_sse_stream(
            &app,
            stream,
            ip_str,
            resolved_dev_id,
            custom_label.unwrap_or_else(|| infer_device_label(&ua)),
            viewport,
        );
        return;
    }

    if method == "POST" && path == "/api/control" {
        let mut body_buf = vec![0u8; content_length];
        if content_length > 0 && reader.read_exact(&mut body_buf).is_err() {
            write_response(&mut stream, "400 Bad Request", "application/json; charset=utf-8", br#"{"error":"Incomplete body"}"#);
            return;
        }
        let Ok(req) = serde_json::from_slice::<ControlRequest>(&body_buf) else {
            write_response(&mut stream, "400 Bad Request", "application/json; charset=utf-8", br#"{"error":"Bad JSON"}"#);
            return;
        };
        match execute_control(&app, req) {
            Ok(resp_json) => write_response(&mut stream, "200 OK", "application/json; charset=utf-8", resp_json.as_bytes()),
            Err(err) => {
                let body = serde_json::json!({ "error": err }).to_string();
                write_response(&mut stream, "400 Bad Request", "application/json; charset=utf-8", body.as_bytes());
            }
        }
        return;
    }

    write_response(&mut stream, "404 Not Found", "application/json; charset=utf-8", br#"{"error":"Not found"}"#);
}

fn write_sse_event(stream: &mut TcpStream, event: &str, data: &str) -> bool {
    let frame = format!("event: {event}\ndata: {data}\n\n");
    stream.write_all(frame.as_bytes()).is_ok() && stream.flush().is_ok()
}

fn handle_sse_stream(
    app: &AppHandle,
    mut stream: TcpStream,
    ip: String,
    device_id: Option<String>,
    label: String,
    viewport: String,
) {
    let Some(state) = app.try_state::<PhonePanelState>() else {
        return;
    };

    let client_id = {
        let mut clients = guard(&state.clients);
        if clients.len() >= MAX_SSE_CLIENTS {
            write_response(
                &mut stream,
                "503 Service Unavailable",
                "text/plain; charset=utf-8",
                b"Too many panel clients",
            );
            return;
        }
        let seq = state.next_client_seq.fetch_add(1, Ordering::Relaxed);
        let cid = format!("c-{seq}");
        clients.insert(
            cid.clone(),
            ActiveClient {
                id: cid.clone(),
                ip,
                label,
                viewport,
                connected_at: Instant::now(),
            },
        );
        cid
    };
    let _drop_guard = ClientDropGuard {
        app: app.clone(),
        client_id: client_id.clone(),
    };
    let _ = app.emit("phone-panel:clients-changed", ());

    let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));
    let _ = stream.set_nodelay(true);
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache, no-store\r\nConnection: keep-alive\r\nAccess-Control-Allow-Origin: *\r\nX-Accel-Buffering: no\r\n\r\n";
    if stream.write_all(head.as_bytes()).is_err() || stream.flush().is_err() {
        return;
    }

    let hello = serde_json::json!({ "clientId": client_id, "ver": WEBAPP_VERSION }).to_string();
    if !write_sse_event(&mut stream, "hello", &hello) {
        return;
    }

    let mut sent_rev: u64 = 0;
    let mut sent_notice_seq: u64 = state.notice_seq.load(Ordering::Relaxed);
    let mut last_tel = Instant::now() - Duration::from_secs(10);
    let mut last_ping = Instant::now();
    let mut last_cursor = super::screen::PanelCursorEvent {
        on: false,
        x: 0.0,
        y: 0.0,
        edge: false,
        down: false,
    };

    loop {
        let Some(state) = app.try_state::<PhonePanelState>() else {
            break;
        };
        if state.stop.load(Ordering::Relaxed) {
            break;
        }
        let cfg = guard(&state.config).clone();
        if !cfg.enabled || !crate::core::catalog::enabled(app, "phone_panel") {
            break;
        }

        let cur_cursor = super::screen::sample_cursor_on_target(app);
        if cur_cursor != last_cursor {
            if let Ok(json) = serde_json::to_string(&cur_cursor) {
                if !write_sse_event(&mut stream, "cursor", &json) {
                    break;
                }
            }
            last_cursor = cur_cursor;
            last_ping = Instant::now();
        }

        let cur_notice_seq = state.notice_seq.load(Ordering::Relaxed);
        if cur_notice_seq != sent_notice_seq {
            if let Some(notice) = guard(&state.last_notice).clone() {
                if let Ok(json) = serde_json::to_string(&notice) {
                    if !write_sse_event(&mut stream, "notice", &json) {
                        break;
                    }
                }
            }
            sent_notice_seq = cur_notice_seq;
            last_ping = Instant::now();
        }

        let cur_rev = state.config_rev.load(Ordering::Relaxed);
        if cur_rev != sent_rev {
            let resolved_profile_id = cfg
                .profile_for_device(device_id.as_deref())
                .id
                .clone();
            let payload = serde_json::json!({
                "rev": cur_rev,
                "pcName": phone_companion::current_pc_name(),
                "deviceId": device_id,
                "profileId": resolved_profile_id,
                "config": cfg,
            })
            .to_string();
            if !write_sse_event(&mut stream, "config", &payload) {
                break;
            }
            sent_rev = cur_rev;
            last_ping = Instant::now();
        }

        let interval = Duration::from_millis(cfg.refresh_ms.clamp(250, 2000) as u64);
        if last_tel.elapsed() >= interval {
            let include_media = cfg.has_widget_kind("media");
            let tel = telemetry::collect(app, include_media);
            if let Ok(json) = serde_json::to_string(&tel) {
                if !write_sse_event(&mut stream, "telemetry", &json) {
                    break;
                }
            }
            last_tel = Instant::now();
            last_ping = Instant::now();
        } else if last_ping.elapsed() >= Duration::from_secs(15) {
            if stream.write_all(b": ping\n\n").is_err() || stream.flush().is_err() {
                break;
            }
            last_ping = Instant::now();
        }

        // Когда курсор мыши на 2-м мониторе — ускоряем опрос до ~35 Гц, чтобы указатель поверх док-панели двигался плавно
        thread::sleep(Duration::from_millis(if last_cursor.on { 28 } else { 80 }));
    }
}

fn execute_control(app: &AppHandle, req: ControlRequest) -> Result<String, String> {
    match req.kind.as_str() {
        "media" => {
            let session_id = if req.session_id.trim().is_empty() {
                "global".to_string()
            } else {
                req.session_id.trim().to_string()
            };
            if req.action == "seek" {
                let pos = req.position_ms.unwrap_or(0);
                media::seek_direct(&session_id, pos)?;
            } else {
                media::perform_action_direct(&session_id, &req.action)?;
            }
            telemetry::invalidate_media_cache();
            let _ = app.emit("media-changed", ());
            Ok(r#"{"ok":true}"#.into())
        }
        "volume" => {
            match req.action.as_str() {
                "set" => {
                    let lvl = req.level.unwrap_or(50).min(100);
                    audio::dock_set_master_volume(lvl)?;
                }
                "delta" => {
                    let (cur, _) = audio::master_volume_state().unwrap_or((50, false));
                    let next = (cur as i16 + req.delta.unwrap_or(0)).clamp(0, 100) as u8;
                    audio::dock_set_master_volume(next)?;
                }
                "mute" => {
                    let (_, cur_muted) = audio::master_volume_state().unwrap_or((50, false));
                    let next = req.muted.unwrap_or(!cur_muted);
                    audio::dock_set_master_muted(next)?;
                }
                other => return Err(format!("Неизвестное действие громкости: {other}")),
            }
            let _ = app.emit("media-changed", ());
            Ok(r#"{"ok":true}"#.into())
        }
        "mic" => {
            let _ = audio::dock_toggle_mic_mute(app)?;
            Ok(r#"{"ok":true}"#.into())
        }
        "profile" => {
            let Some(pid) = req.profile_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                return Err("Не указан профиль".into());
            };
            if let Some(state) = app.try_state::<PhonePanelState>() {
                let mut cfg = guard(&state.config);
                if !cfg.profiles.iter().any(|p| p.id == pid) {
                    return Err("Профиль не найден".into());
                }
                if let Some(did) = req.device_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    cfg.device_profiles.insert(did.to_string(), pid.to_string());
                } else {
                    cfg.active_profile_id = pid.to_string();
                }
                let snapshot = cfg.clone();
                drop(cfg);
                if let Some(app_state) = app.try_state::<AppState>() {
                    let _ = super::model::save(&app_state.root, &snapshot);
                }
                state.bump_rev();
                let _ = app.emit("phone-panel:config-changed", snapshot);
            }
            Ok(r#"{"ok":true}"#.into())
        }
        "hello" => {
            if let (Some(cid), Some(state)) = (req.client_id.as_deref(), app.try_state::<PhonePanelState>()) {
                let mut clients = guard(&state.clients);
                if let Some(entry) = clients.get_mut(cid) {
                    if let Some(lbl) = req.label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        entry.label = lbl.chars().take(40).collect();
                    }
                    if let Some(vp) = req.viewport.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        entry.viewport = vp.chars().take(24).collect();
                    }
                    drop(clients);
                    let _ = app.emit("phone-panel:clients-changed", ());
                }
            }
            Ok(r#"{"ok":true}"#.into())
        }
        "screen_input" => {
            let nx = req.nx.unwrap_or(0.5);
            let ny = req.ny.unwrap_or(0.5);
            super::screen::perform_screen_input(app, &req.action, nx, ny)?;
            Ok(r#"{"ok":true}"#.into())
        }
        "screen_scale" => {
            let target_scale = req.scale.unwrap_or(175).clamp(100, 300);
            let pref = app
                .try_state::<PhonePanelState>()
                .map(|s| guard(&s.config).screen_monitor_id.clone())
                .unwrap_or_default();
            let mons = super::screen::list_monitors();
            let target = super::screen::pick_target_monitor(&mons, &pref)
                .ok_or_else(|| "Монитор не найден".to_string())?;
            let applied = super::screen::set_monitor_dpi_scale(&target.id, target_scale)?;
            Ok(serde_json::json!({ "ok": true, "scale": applied }).to_string())
        }
        other => Err(format!("Неизвестная команда: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_query_parameters_and_checks_token() {
        let (path, q) = parse_query_params("/api/stream?t=secret123&name=Pixel%208");
        assert_eq!(path, "/api/stream");
        assert_eq!(q.get("t").map(String::as_str), Some("secret123"));
        assert_eq!(q.get("name").map(String::as_str), Some("Pixel 8"));

        let mut cfg = PhonePanelConfig::default();
        cfg.token = "secret123".into();
        cfg.require_token = true;
        let headers = HashMap::new();
        assert!(is_authorized(&cfg, &headers, &q));

        let empty_q = HashMap::new();
        assert!(!is_authorized(&cfg, &headers, &empty_q));

        cfg.require_token = false;
        assert!(is_authorized(&cfg, &headers, &empty_q));
    }

    #[test]
    fn infers_device_label_from_user_agent() {
        assert_eq!(
            infer_device_label("Mozilla/5.0 (Linux; Android 14; Pixel 8 Pro) AppleWebKit/537.36"),
            "Pixel 8 Pro"
        );
        assert_eq!(
            infer_device_label("Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)"),
            "iPhone"
        );
        assert_eq!(infer_device_label("LumenCompanion/1.0"), "Lumen Companion");
    }
}
