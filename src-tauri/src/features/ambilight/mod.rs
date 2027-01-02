pub mod adalight;
pub mod color;
pub mod layout;
pub mod model;
pub mod rambibox;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use tauri::{AppHandle, Emitter, Manager};

use crate::core::debug;
use crate::core::models::now_ms;
use crate::core::state::{guard, AppState};
use crate::features::ambilight::adalight::{
    list_serial_ports, stop_conflict_processes, AdalightConnection,
};
use crate::features::ambilight::color::{sample_zones_from_rgba, ColorProcessor};
use crate::features::ambilight::layout::resolve_zones;
use crate::features::ambilight::model::{
    AmbilightConfig, AmbilightFrameEvent, AmbilightLiveSnapshot, AmbilightMode, AmbilightPortInfo,
};
use crate::features::ambilight::rambibox::{default_rambibox_settings_path, parse_rambibox_json};

const AMBILIGHT_FILE: &str = "ambilight.json";
const PREVIEW_TTL: Duration = Duration::from_millis(3000);
const PREVIEW_INTERVAL: Duration = Duration::from_millis(60);

struct AmbilightInner {
    root: PathBuf,
    config: AmbilightConfig,
    connected: bool,
    port: Option<String>,
    fps: f32,
    capture_ms: f32,
    error: Option<String>,
    port_busy: bool,
    conflict_process: Option<String>,
    last_preview_heartbeat: Option<Instant>,
    blackout_requested: bool,
    reset_smoothing: bool,
    reconnect_requested: bool,
}

pub struct AmbilightState {
    inner: Arc<(Mutex<AmbilightInner>, Condvar)>,
    stop: Arc<AtomicBool>,
    done: Arc<(Mutex<bool>, Condvar)>,
}

impl AmbilightState {
    /// Возвращает COM-порт, настроенный для амбилайта (если задан), чтобы модуль панели не перехватывал его.
    pub fn configured_port(&self) -> Option<String> {
        let (lock, _) = &*self.inner;
        let st = lock.lock().unwrap_or_else(|e| e.into_inner());
        let trimmed = st.config.device.port.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

pub fn load_config_file(root: &Path) -> AmbilightConfig {
    let path = root.join(AMBILIGHT_FILE);
    std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<AmbilightConfig>(&bytes).ok())
        .unwrap_or_default()
        .normalized()
}

pub fn save_config_file(root: &Path, cfg: &AmbilightConfig) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| format!("Не удалось создать папку настроек: {e}"))?;
    let json = serde_json::to_vec_pretty(cfg)
        .map_err(|e| format!("Не удалось сериализовать ambilight.json: {e}"))?;
    std::fs::write(root.join(AMBILIGHT_FILE), json)
        .map_err(|e| format!("Не удалось сохранить ambilight.json: {e}"))
}

pub fn new_state(root: &Path) -> AmbilightState {
    let config = load_config_file(root);
    let inner = AmbilightInner {
        root: root.to_path_buf(),
        config,
        connected: false,
        port: None,
        fps: 0.0,
        capture_ms: 0.0,
        error: None,
        port_busy: false,
        conflict_process: None,
        last_preview_heartbeat: None,
        blackout_requested: false,
        reset_smoothing: false,
        reconnect_requested: false,
    };
    AmbilightState {
        inner: Arc::new((Mutex::new(inner), Condvar::new())),
        stop: Arc::new(AtomicBool::new(false)),
        done: Arc::new((Mutex::new(true), Condvar::new())),
    }
}

fn is_preview_active(last_heartbeat: Option<Instant>, now: Instant) -> bool {
    last_heartbeat
        .and_then(|ts| now.checked_duration_since(ts))
        .is_some_and(|elapsed| elapsed <= PREVIEW_TTL)
}

fn build_snapshot(inner: &AmbilightInner) -> AmbilightLiveSnapshot {
    let zones = resolve_zones(&inner.config.layout);
    AmbilightLiveSnapshot {
        connected: inner.connected,
        port: inner.port.clone(),
        fps: inner.fps,
        capture_ms: inner.capture_ms,
        error: inner.error.clone(),
        port_busy: inner.port_busy,
        conflict_process: inner.conflict_process.clone(),
        rambibox_detected: default_rambibox_settings_path().is_some(),
        led_count: zones.len(),
        zones,
        config: inner.config.clone(),
    }
}

fn is_feature_enabled(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .map(|s| guard(&s.prefs).features.on("ambilight"))
        .unwrap_or(false)
}

fn is_main_visible() -> bool {
    crate::shell::window::is_main_visible_fast()
}

pub fn spawn(app: AppHandle) {
    let Some(state) = app.try_state::<AmbilightState>() else {
        return;
    };
    let inner = state.inner.clone();
    let stop = state.stop.clone();
    let done = state.done.clone();

    if let Ok(mut d) = done.0.lock() {
        *d = false;
    }

    thread::Builder::new()
        .name("lumen-ambilight".into())
        .spawn(move || {
            let mut conn = AdalightConnection::new();
            let mut processor = ColorProcessor::new();
            let mut raw_leds: Vec<[u8; 3]> = Vec::new();
            let mut final_leds: Vec<[u8; 3]> = Vec::new();
            let started_at = Instant::now();
            let mut last_tick = Instant::now();
            let mut last_preview_emit = Instant::now() - PREVIEW_INTERVAL;
            let mut last_state_emit = Instant::now();
            let mut smoothed_fps = 0.0f32;
            let mut smoothed_cap_ms = 0.0f32;

            while !stop.load(Ordering::Relaxed) {
                let feature_on = is_feature_enabled(&app);

                let (cfg, last_hb, blackout_req, reset_smooth, reconnect_req) = {
                    let (lock, cvar) = &*inner;
                    let mut st = match lock.lock() {
                        Ok(g) => g,
                        Err(e) => e.into_inner(),
                    };

                    if (!feature_on || !st.config.enabled) && !st.blackout_requested {
                        if conn.is_connected() {
                            let port = st.config.device.port.clone();
                            let baud_rate = st.config.device.baud_rate;
                            let zone_count = resolve_zones(&st.config.layout).len();
                            let color_order = st.config.device.color_order;
                            drop(st);
                            conn.blackout_if_connected(&port, baud_rate, zone_count, color_order);
                            conn.close();
                            st = match lock.lock() {
                                Ok(g) => g,
                                Err(e) => e.into_inner(),
                            };
                        }
                        conn.clear_error();
                        conn.reset_backoff();
                        let changed = st.connected
                            || st.fps > 0.0
                            || st.error.is_some()
                            || st.port_busy
                            || st.conflict_process.is_some();
                        st.connected = false;
                        st.port = None;
                        st.fps = 0.0;
                        st.capture_ms = 0.0;
                        st.error = None;
                        st.port_busy = false;
                        st.conflict_process = None;
                        if changed {
                            let snap = build_snapshot(&st);
                            drop(st);
                            let _ = app.emit("ambilight-state", snap);
                            st = match lock.lock() {
                                Ok(g) => g,
                                Err(e) => e.into_inner(),
                            };
                        }
                        if (!is_feature_enabled(&app) || !st.config.enabled)
                            && !st.blackout_requested
                            && !stop.load(Ordering::Relaxed)
                        {
                            let _ = cvar.wait_timeout(st, Duration::from_millis(500));
                        }
                        last_tick = Instant::now();
                        continue;
                    }

                    let blackout = st.blackout_requested;
                    st.blackout_requested = false;
                    let reset = st.reset_smoothing;
                    st.reset_smoothing = false;
                    let reconnect = st.reconnect_requested;
                    st.reconnect_requested = false;
                    (
                        st.config.clone(),
                        st.last_preview_heartbeat,
                        blackout,
                        reset,
                        reconnect,
                    )
                };
                let preview_wanted =
                    is_main_visible() && is_preview_active(last_hb, Instant::now());

                if reset_smooth {
                    processor.reset();
                }
                if reconnect_req {
                    conn.reset_backoff();
                }

                let zones = resolve_zones(&cfg.layout);
                if blackout_req || !cfg.enabled || !feature_on {
                    if !cfg.enabled || !feature_on {
                        conn.blackout_if_connected(
                            &cfg.device.port,
                            cfg.device.baud_rate,
                            zones.len(),
                            cfg.device.color_order,
                        );
                        conn.close();
                        conn.clear_error();
                        conn.reset_backoff();
                    } else {
                        conn.blackout(
                            &cfg.device.port,
                            cfg.device.baud_rate,
                            zones.len(),
                            cfg.device.color_order,
                        );
                    }
                    continue;
                }

                let tick_start = Instant::now();
                let dt_ms = tick_start.duration_since(last_tick).as_secs_f32() * 1000.0;
                last_tick = tick_start;
                let elapsed = tick_start.duration_since(started_at).as_secs_f32();

                let mut cap_ms = 0.0f32;
                match cfg.mode {
                    AmbilightMode::Ambilight => {
                        let cap_start = Instant::now();
                        if let Some((raw, w, h)) = capture_primary_rgba() {
                            sample_zones_from_rgba(
                                &raw,
                                w,
                                h,
                                &zones,
                                cfg.capture.black_bar_detection,
                                &mut raw_leds,
                            );
                            cap_ms = cap_start.elapsed().as_secs_f32() * 1000.0;
                            processor.process_ambilight(
                                &raw_leds,
                                &zones,
                                &cfg.color,
                                dt_ms,
                                &mut final_leds,
                            );
                        } else {
                            // Если захват временно недоступен (например, экран заблокирован)
                            final_leds.resize(zones.len(), [0, 0, 0]);
                            for px in final_leds.iter_mut() {
                                *px = [0, 0, 0];
                            }
                        }
                    }
                    AmbilightMode::Static => {
                        processor.render_static(&zones, &cfg.static_cfg, &cfg.color, &mut final_leds);
                    }
                    AmbilightMode::Mood => {
                        processor.render_mood(
                            elapsed,
                            &zones,
                            &cfg.static_cfg,
                            &cfg.color,
                            &mut final_leds,
                        );
                    }
                }

                // Отправляем кадр на контроллер Adalight
                let _ = conn.send_frame(
                    &cfg.device.port,
                    cfg.device.baud_rate,
                    &final_leds,
                    cfg.device.color_order,
                );

                let inst_fps = if dt_ms > 0.5 { 1000.0 / dt_ms } else { 0.0 };
                smoothed_fps = if smoothed_fps <= 0.1 {
                    inst_fps
                } else {
                    smoothed_fps * 0.85 + inst_fps * 0.15
                };
                smoothed_cap_ms = if smoothed_cap_ms <= 0.01 {
                    cap_ms
                } else {
                    smoothed_cap_ms * 0.8 + cap_ms * 0.2
                };

                // Обновляем статус и шлём события в UI
                let now = Instant::now();
                let mut emit_state_snap = None;
                {
                    let (lock, _) = &*inner;
                    let mut st = match lock.lock() {
                        Ok(g) => g,
                        Err(e) => e.into_inner(),
                    };
                    let conn_changed = st.connected != conn.is_connected()
                        || st.error != conn.last_error()
                        || st.port_busy != conn.port_busy()
                        || st.conflict_process != conn.conflict_process();
                    st.connected = conn.is_connected();
                    st.port = conn.active_port();
                    st.error = conn.last_error();
                    st.port_busy = conn.port_busy();
                    st.conflict_process = conn.conflict_process();
                    st.fps = (smoothed_fps * 10.0).round() / 10.0;
                    st.capture_ms = (smoothed_cap_ms * 10.0).round() / 10.0;
                    if conn_changed || now.duration_since(last_state_emit) >= Duration::from_secs(1) {
                        last_state_emit = now;
                        emit_state_snap = Some(build_snapshot(&st));
                    }
                }
                if let Some(snap) = emit_state_snap {
                    let _ = app.emit("ambilight-state", snap);
                }

                if preview_wanted && now.duration_since(last_preview_emit) >= PREVIEW_INTERVAL {
                    last_preview_emit = now;
                    let mut bytes = Vec::with_capacity(final_leds.len() * 3);
                    for rgb in &final_leds {
                        bytes.extend_from_slice(rgb);
                    }
                    let frame_event = AmbilightFrameEvent {
                        led_count: final_leds.len(),
                        rgb_b64: B64.encode(&bytes),
                        fps: (smoothed_fps * 10.0).round() / 10.0,
                        capture_ms: (smoothed_cap_ms * 10.0).round() / 10.0,
                        ts: now_ms().max(0) as u64,
                    };
                    let _ = app.emit("ambilight-frame", frame_event);
                }

                let target_fps = cfg.capture.max_fps.clamp(5, 60) as u64;
                let frame_budget = Duration::from_millis(1000 / target_fps);
                let spent = tick_start.elapsed();
                if spent < frame_budget {
                    let (lock, cvar) = &*inner;
                    if let Ok(st) = lock.lock() {
                        let _ = cvar.wait_timeout(st, frame_budget - spent);
                    }
                }
            }

            // Гасим ленту при выходе из приложения
            if conn.is_connected() {
                let target = {
                    let (lock, _) = &*inner;
                    let st = lock.lock().unwrap_or_else(|e| e.into_inner());
                    (
                        st.config.device.port.clone(),
                        st.config.device.baud_rate,
                        resolve_zones(&st.config.layout).len(),
                        st.config.device.color_order,
                    )
                };
                conn.blackout(&target.0, target.1, target.2, target.3);
                conn.close();
            }

            if let Ok(mut d) = done.0.lock() {
                *d = true;
                done.1.notify_all();
            }
        })
        .ok();
}

pub fn shutdown(app: &AppHandle) {
    let Some(state) = app.try_state::<AmbilightState>() else {
        return;
    };
    state.stop.store(true, Ordering::SeqCst);
    {
        let (_, cvar) = &*state.inner;
        cvar.notify_all();
    }
    let (lock, cvar) = &*state.done;
    if let Ok(mut done) = lock.lock() {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !*done {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            done = match cvar.wait_timeout(done, deadline - now) {
                Ok((g, _)) => g,
                Err(e) => e.into_inner().0,
            };
        }
    };
}

fn capture_primary_rgba() -> Option<(Vec<u8>, usize, usize)> {
    let monitors = xcap::Monitor::all().ok()?;
    let mon = monitors
        .iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .or_else(|| monitors.first())?;
    let img = mon.capture_image().ok()?;
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 {
        return None;
    }
    Some((img.into_raw(), w, h))
}

#[tauri::command]
pub async fn ambilight_snapshot(app: AppHandle) -> Result<AmbilightLiveSnapshot, String> {
    let state = app.state::<AmbilightState>();
    let (lock, _) = &*state.inner;
    let st = lock.lock().unwrap_or_else(|e| e.into_inner());
    Ok(build_snapshot(&st))
}

#[tauri::command]
pub async fn ambilight_save_config(
    app: AppHandle,
    config: AmbilightConfig,
) -> Result<AmbilightLiveSnapshot, String> {
    let normalized = config.normalized();
    let handle = app.clone();
    let snap = crate::shell::off_ui(move || {
        let state = handle.state::<AmbilightState>();
        let root = {
            let (lock, _) = &*state.inner;
            lock.lock().unwrap_or_else(|e| e.into_inner()).root.clone()
        };
        save_config_file(&root, &normalized)?;
        let (lock, cvar) = &*state.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        let prev_enabled = st.config.enabled;
        let device_changed = !st
            .config
            .device
            .port
            .eq_ignore_ascii_case(&normalized.device.port)
            || st.config.device.baud_rate != normalized.device.baud_rate;
        st.config = normalized;
        if prev_enabled && !st.config.enabled {
            st.blackout_requested = true;
            st.error = None;
            st.port_busy = false;
            st.conflict_process = None;
        }
        if device_changed || (!prev_enabled && st.config.enabled) {
            st.reconnect_requested = true;
        }
        cvar.notify_all();
        Ok::<_, String>(build_snapshot(&st))
    })
    .await??;
    let _ = app.emit("ambilight-state", snap.clone());
    Ok(snap)
}

#[tauri::command]
pub async fn ambilight_set_enabled(
    app: AppHandle,
    enabled: bool,
) -> Result<AmbilightLiveSnapshot, String> {
    let handle = app.clone();
    let snap = crate::shell::off_ui(move || {
        let state = handle.state::<AmbilightState>();
        let (root, cfg_to_save, snap) = {
            let (lock, cvar) = &*state.inner;
            let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
            st.config.enabled = enabled;
            if !enabled {
                st.blackout_requested = true;
                st.error = None;
                st.port_busy = false;
                st.conflict_process = None;
            } else {
                st.reconnect_requested = true;
            }
            cvar.notify_all();
            (st.root.clone(), st.config.clone(), build_snapshot(&st))
        };
        save_config_file(&root, &cfg_to_save)?;
        Ok::<_, String>(snap)
    })
    .await??;
    let _ = app.emit("ambilight-state", snap.clone());
    Ok(snap)
}

#[tauri::command]
pub async fn ambilight_list_ports() -> Result<Vec<AmbilightPortInfo>, String> {
    crate::shell::off_ui(list_serial_ports).await
}

#[tauri::command]
pub async fn ambilight_import_rambibox(
    app: AppHandle,
    json: Option<String>,
) -> Result<AmbilightLiveSnapshot, String> {
    let handle = app.clone();
    let snap = crate::shell::off_ui(move || {
        let raw = match json {
            Some(text) if !text.trim().is_empty() => text,
            _ => {
                let path = default_rambibox_settings_path().ok_or_else(|| {
                    "Файл настроек RambiBox (%APPDATA%\\RambiBox\\settings.json) не найден"
                        .to_string()
                })?;
                std::fs::read_to_string(&path)
                    .map_err(|err| format!("Не удалось прочитать {}: {err}", path.display()))?
            }
        };
        let imported = parse_rambibox_json(&raw)?;
        debug::note(
            "info",
            format!(
                "ambilight: импортирован конфиг RambiBox ({} LED, порт {})",
                imported.layout.total_leds(),
                imported.device.port
            ),
        );
        let state = handle.state::<AmbilightState>();
        let root = {
            let (lock, _) = &*state.inner;
            lock.lock().unwrap_or_else(|e| e.into_inner()).root.clone()
        };
        save_config_file(&root, &imported)?;
        let (lock, cvar) = &*state.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.config = imported;
        st.reset_smoothing = true;
        st.reconnect_requested = true;
        cvar.notify_all();
        Ok::<_, String>(build_snapshot(&st))
    })
    .await??;
    let _ = app.emit("ambilight-state", snap.clone());
    Ok(snap)
}

#[tauri::command]
pub async fn ambilight_stop_conflict(app: AppHandle) -> Result<AmbilightLiveSnapshot, String> {
    let handle = app.clone();
    let snap = crate::shell::off_ui(move || {
        let stopped = stop_conflict_processes()?;
        if !stopped.is_empty() {
            debug::note(
                "info",
                format!(
                    "ambilight: остановлены конкурирующие программы: {}",
                    stopped.join(", ")
                ),
            );
        }
        let state = handle.state::<AmbilightState>();
        let (lock, cvar) = &*state.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.error = None;
        st.port_busy = false;
        st.conflict_process = None;
        st.reconnect_requested = true;
        cvar.notify_all();
        Ok::<_, String>(build_snapshot(&st))
    })
    .await??;
    let _ = app.emit("ambilight-state", snap.clone());
    Ok(snap)
}

#[tauri::command]
pub async fn ambilight_preview_heartbeat(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AmbilightState>();
    let (lock, cvar) = &*state.inner;
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    st.last_preview_heartbeat = Some(Instant::now());
    cvar.notify_all();
    Ok(())
}

#[tauri::command]
pub async fn ambilight_blackout(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AmbilightState>();
    let (lock, cvar) = &*state.inner;
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    st.blackout_requested = true;
    cvar.notify_all();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::ambilight::adalight::encode_adalight_frame;
    use crate::features::ambilight::layout::build_perimeter_zones;
    use crate::features::ambilight::model::{
        AmbilightColorConfig, AmbilightLayoutConfig, ColorOrder, MoodEffect, StartCorner,
    };

    #[test]
    fn encodes_adalight_header_and_color_order() {
        let leds = [[10, 20, 30], [40, 50, 60]];
        let pkt = encode_adalight_frame(&leds, ColorOrder::Grb);
        assert_eq!(&pkt[0..3], b"Ada");
        // count - 1 = 1 => hi = 0, lo = 1, chk = 0 ^ 1 ^ 0x55 = 0x54
        assert_eq!(pkt[3], 0);
        assert_eq!(pkt[4], 1);
        assert_eq!(pkt[5], 0x54);
        assert_eq!(&pkt[6..9], &[20, 10, 30]);
        assert_eq!(&pkt[9..12], &[50, 40, 60]);
    }

    #[test]
    fn builds_perimeter_zones_with_skip_start() {
        let layout = AmbilightLayoutConfig {
            bottom: 70,
            right: 21,
            top: 71,
            left: 21,
            start_corner: StartCorner::BottomRight,
            clockwise: false,
            skip_start: 2,
            depth_horizontal: 0.06,
            depth_vertical: 0.0437,
            custom_zones: None,
        };
        let zones = build_perimeter_zones(&layout);
        assert_eq!(zones.len(), 185);
        assert!(!zones[0].enabled);
        assert!(!zones[1].enabled);
        assert!(zones[2].enabled);
        // Первый активный диод при BottomRight + Counter-clockwise должен быть внизу справа
        assert!(zones[2].right > 0.99);
        assert!(zones[2].bottom > 0.9);
    }

    #[test]
    fn parses_rambibox_settings_json() {
        let sample = r#"{
            "schemaVersion": 1,
            "enabled": true,
            "mode": "Ambilight",
            "device": {
                "port": "COM13",
                "baudRate": 115200,
                "colorOrder": "RGB"
            },
            "layout": {
                "zones": [
                    { "left": 0.56, "top": 0.94, "right": 0.58, "bottom": 1.0, "enabled": true },
                    { "left": 0.58, "top": 0.94, "right": 0.60, "bottom": 1.0, "enabled": true }
                ],
                "bottom": 70,
                "right": 21,
                "top": 71,
                "left": 21,
                "startCorner": "BottomRight",
                "clockwise": false,
                "depthHorizontal": 0.06,
                "depthVertical": 0.0437,
                "offset": 0
            },
            "color": {
                "brightness": 1,
                "saturation": 1.3,
                "gamma": 1,
                "hueShift": 0,
                "whiteR": 0.67,
                "whiteG": 0.67,
                "whiteB": 0.67,
                "minBrightness": 0,
                "darkThreshold": 0.0392,
                "smoothingMs": 100
            },
            "capture": {
                "maxFps": 0,
                "blackBarDetection": true
            },
            "static": {
                "color": 65280,
                "moodEffect": "ColorCycle",
                "moodSpeed": 1
            }
        }"#;

        let cfg = parse_rambibox_json(sample).expect("valid rambibox config");
        assert!(cfg.enabled);
        assert_eq!(cfg.mode, AmbilightMode::Ambilight);
        assert_eq!(cfg.device.port, "COM13");
        assert_eq!(cfg.device.baud_rate, 115200);
        assert_eq!(cfg.device.color_order, ColorOrder::Rgb);
        assert_eq!(cfg.layout.bottom, 70);
        assert_eq!(cfg.layout.top, 71);
        assert_eq!(cfg.layout.custom_zones.as_ref().map(|z| z.len()), Some(2));
        assert!((cfg.color.white_r - 0.67).abs() < 0.001);
        assert_eq!(cfg.color.smoothing_ms, 100);
        assert_eq!(cfg.static_cfg.color, [0, 255, 0]);
        assert_eq!(cfg.static_cfg.mood_effect, MoodEffect::ColorCycle);
        assert_eq!(cfg.capture.max_fps, 30);
    }

    #[test]
    fn color_processor_applies_white_balance_and_dark_threshold() {
        let mut proc = ColorProcessor::new();
        let zones = vec![
            model::AmbilightZone {
                left: 0.0,
                top: 0.0,
                right: 0.5,
                bottom: 0.5,
                enabled: true,
            },
            model::AmbilightZone {
                left: 0.5,
                top: 0.0,
                right: 1.0,
                bottom: 0.5,
                enabled: true,
            },
        ];
        let cfg = AmbilightColorConfig {
            brightness: 1.0,
            saturation: 1.0,
            gamma: 1.0,
            hue_shift: 0.0,
            smoothing_ms: 0,
            dark_threshold: 0.05,
            min_brightness: 0.0,
            white_r: 0.5,
            white_g: 0.5,
            white_b: 0.5,
        };
        let mut out = Vec::new();
        proc.process_ambilight(&[[255, 255, 255], [5, 5, 5]], &zones, &cfg, 33.0, &mut out);
        assert!((out[0][0] as i32 - 128).abs() <= 1);
        assert_eq!(out[1], [0, 0, 0]);
    }

    #[test]
    fn is_main_visible_fast_is_false_without_registered_hwnd() {
        assert!(!is_main_visible());
    }

    #[test]
    fn concurrent_enable_heartbeat_and_config_never_deadlocks() {
        let dir = std::env::temp_dir().join(format!(
            "lumen-ambilight-race-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let state = new_state(&dir);
        let stop = Arc::new(AtomicBool::new(false));
        let (done_tx, done_rx) = std::sync::mpsc::channel();

        let mut handles = Vec::new();

        // Имитация рабочего цикла lumen-ambilight: проверка видимости и превью строго вне мьютекса.
        {
            let inner = state.inner.clone();
            let stop_flag = stop.clone();
            handles.push(thread::spawn(move || {
                while !stop_flag.load(Ordering::Relaxed) {
                    let (cfg, last_hb, blackout) = {
                        let (lock, cvar) = &*inner;
                        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                        let b = st.blackout_requested;
                        st.blackout_requested = false;
                        if !st.config.enabled && !b {
                            let _ = cvar.wait_timeout(st, Duration::from_millis(5));
                            continue;
                        }
                        (st.config.clone(), st.last_preview_heartbeat, b)
                    };
                    let _preview = is_main_visible() && is_preview_active(last_hb, Instant::now());
                    let _zones = resolve_zones(&cfg.layout);
                    let _ = blackout;
                    thread::yield_now();
                }
            }));
        }

        // Поток 1: многократное включение/выключение + запись на диск вне мьютекса.
        {
            let inner = state.inner.clone();
            let root = dir.clone();
            handles.push(thread::spawn(move || {
                for i in 0..80 {
                    let enabled = i % 2 == 0;
                    let cfg_to_save = {
                        let (lock, cvar) = &*inner;
                        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                        st.config.enabled = enabled;
                        if !enabled {
                            st.blackout_requested = true;
                        }
                        cvar.notify_all();
                        st.config.clone()
                    };
                    save_config_file(&root, &cfg_to_save).unwrap();
                }
            }));
        }

        // Поток 2: частые heartbeat и blackout.
        {
            let inner = state.inner.clone();
            handles.push(thread::spawn(move || {
                for i in 0..200 {
                    let (lock, cvar) = &*inner;
                    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                    st.last_preview_heartbeat = Some(Instant::now());
                    if i % 5 == 0 {
                        st.blackout_requested = true;
                    }
                    cvar.notify_all();
                }
            }));
        }

        // Поток 3: сохранение конфига и чтение snapshot.
        {
            let inner = state.inner.clone();
            let root = dir.clone();
            handles.push(thread::spawn(move || {
                for i in 0..60 {
                    let mut cfg = AmbilightConfig::default();
                    cfg.enabled = i % 3 != 0;
                    cfg.capture.max_fps = if i % 2 == 0 { 30 } else { 60 };
                    let normalized = cfg.normalized();
                    save_config_file(&root, &normalized).unwrap();
                    let (lock, cvar) = &*inner;
                    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                    st.config = normalized;
                    cvar.notify_all();
                    let _snap = build_snapshot(&st);
                }
            }));
        }

        // Поток 4: постоянное чтение snapshot и is_main_visible().
        {
            let inner = state.inner.clone();
            handles.push(thread::spawn(move || {
                for _ in 0..200 {
                    let _vis = is_main_visible();
                    let (lock, _) = &*inner;
                    let st = lock.lock().unwrap_or_else(|e| e.into_inner());
                    let _snap = build_snapshot(&st);
                }
            }));
        }

        let stop_for_join = stop.clone();
        thread::spawn(move || {
            for h in handles.drain(1..) {
                h.join().expect("worker panicked");
            }
            stop_for_join.store(true, Ordering::Relaxed);
            for h in handles {
                h.join().expect("engine panicked");
            }
            let _ = done_tx.send(());
        });

        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("ambilight concurrent test deadlocked");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
