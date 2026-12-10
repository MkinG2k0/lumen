pub mod config;
pub mod etw;
pub mod fps;
pub mod overlay;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use windows::Win32::Foundation::HWND;

use crate::core::debug;
use crate::core::state::{guard, AppState};
use crate::features::system::hwmon;

use self::config::HudConfig;
use self::etw::{EtwStatus, HudProcessInfo, PresentEvent};
use self::fps::{is_process_ignored, normalize_process_name, FpsMetrics, FrameBuffer, GraphicsApi};
use self::overlay::HudMonitorInfo;

pub use self::overlay::HUD_WINDOW_LABEL;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudTelemetrySnapshot {
    pub etw_status: EtwStatus,
    pub etw_error: Option<String>,
    pub elevated: bool,
    pub target_pid: Option<u32>,
    pub target_process: Option<String>,
    pub graphics_api: String,
    pub fps: f64,
    pub avg_fps: f64,
    pub min_fps: f64,
    pub max_fps: f64,
    pub low_1_fps: f64,
    pub low_01_fps: f64,
    pub frametime_ms: f64,
    pub frametime_history: Vec<f64>,
    pub frame_count: u64,
    pub session_secs: u64,
}

impl Default for HudTelemetrySnapshot {
    fn default() -> Self {
        Self {
            etw_status: EtwStatus::Stopped,
            etw_error: None,
            elevated: hwmon::is_process_elevated(),
            target_pid: None,
            target_process: None,
            graphics_api: String::new(),
            fps: 0.0,
            avg_fps: 0.0,
            min_fps: 0.0,
            max_fps: 0.0,
            low_1_fps: 0.0,
            low_01_fps: 0.0,
            frametime_ms: 0.0,
            frametime_history: Vec::new(),
            frame_count: 0,
            session_secs: 0,
        }
    }
}

struct ProcessTracker {
    name: String,
    api: GraphicsApi,
    buffer: FrameBuffer,
    last_seen_mono_ms: f64,
}

struct LiveCollector {
    status: EtwStatus,
    error: Option<String>,
    trackers: HashMap<u32, ProcessTracker>,
    active_pid: Option<u32>,
}

impl Default for LiveCollector {
    fn default() -> Self {
        Self {
            status: EtwStatus::Stopped,
            error: None,
            trackers: HashMap::new(),
            active_pid: None,
        }
    }
}

pub struct HudState {
    pub config: Mutex<HudConfig>,
    collector: Arc<Mutex<LiveCollector>>,
    etw_stop: Mutex<Option<Arc<AtomicBool>>>,
    shutdown_flag: AtomicBool,
}

pub fn new_state(root: &Path) -> HudState {
    HudState {
        config: Mutex::new(config::load(root)),
        collector: Arc::new(Mutex::new(LiveCollector::default())),
        etw_stop: Mutex::new(None),
        shutdown_flag: AtomicBool::new(false),
    }
}

fn on_present_event(collector: &Arc<Mutex<LiveCollector>>, ev: PresentEvent) {
    let now_mono = etw::mono_now_ms();
    let mut lock = collector.lock().unwrap_or_else(|e| e.into_inner());
    let entry = lock.trackers.entry(ev.pid).or_insert_with(|| ProcessTracker {
        name: etw::query_process_name(ev.pid).unwrap_or_else(|| format!("pid:{}", ev.pid)),
        api: ev.api,
        buffer: FrameBuffer::default(),
        last_seen_mono_ms: now_mono,
    });
    entry.api = ev.api;
    entry.last_seen_mono_ms = now_mono;
    entry.buffer.push_timestamp_ms(ev.ts_ms);
}

fn build_telemetry(state: &HudState) -> HudTelemetrySnapshot {
    let cfg = guard(&state.config).clone();
    let now_mono = etw::mono_now_ms();
    let fg = etw::foreground_process();

    let mut lock = state.collector.lock().unwrap_or_else(|e| e.into_inner());

    // Удаляем старые неактивные процессы (> 15 сек без Present)
    lock.trackers
        .retain(|_, tr| (now_mono - tr.last_seen_mono_ms) < 15_000.0);

    let chosen_pid: Option<u32> = if cfg.target_mode == "pinned" {
        if let Some(ref pinned_name) = cfg.pinned_process {
            let target_norm = normalize_process_name(pinned_name);
            lock.trackers
                .iter()
                .filter(|(_, tr)| normalize_process_name(&tr.name) == target_norm)
                .max_by(|a, b| a.1.last_seen_mono_ms.total_cmp(&b.1.last_seen_mono_ms))
                .map(|(pid, _)| *pid)
        } else {
            None
        }
    } else {
        // Авторежим: сначала проверяем активное окно (foreground), если оно не в игнор-листе
        let fg_match = fg.as_ref().and_then(|(pid, name)| {
            if is_process_ignored(name, &cfg.ignored_processes) {
                None
            } else if lock.trackers.contains_key(pid) {
                Some(*pid)
            } else {
                None
            }
        });
        fg_match.or_else(|| {
            // Иначе берём самый свежий неигнорируемый процесс, активно рисующий кадры
            lock.trackers
                .iter()
                .filter(|(_, tr)| {
                    !is_process_ignored(&tr.name, &cfg.ignored_processes)
                        && (now_mono - tr.last_seen_mono_ms) < 2500.0
                })
                .max_by(|a, b| a.1.last_seen_mono_ms.total_cmp(&b.1.last_seen_mono_ms))
                .map(|(pid, _)| *pid)
        })
    };

    lock.active_pid = chosen_pid;

    let (target_pid, target_process, graphics_api, metrics) = match chosen_pid
        .and_then(|pid| lock.trackers.get(&pid).map(|tr| (pid, tr)))
    {
        Some((pid, tr)) => {
            let age_ms = (now_mono - tr.last_seen_mono_ms).max(0.0);
            let m = tr.buffer.compute(tr.buffer.last_ts_or_zero() + age_ms);
            (
                Some(pid),
                Some(tr.name.clone()),
                tr.api.label().to_string(),
                m,
            )
        }
        None => {
            let fallback_proc = if cfg.target_mode == "pinned" {
                cfg.pinned_process.clone()
            } else {
                fg.and_then(|(_, name)| {
                    if is_process_ignored(&name, &cfg.ignored_processes) {
                        None
                    } else {
                        Some(name)
                    }
                })
            };
            (None, fallback_proc, String::new(), FpsMetrics::default())
        }
    };

    HudTelemetrySnapshot {
        etw_status: lock.status.clone(),
        etw_error: lock.error.clone(),
        elevated: hwmon::is_process_elevated(),
        target_pid,
        target_process,
        graphics_api,
        fps: metrics.fps,
        avg_fps: metrics.avg_fps,
        min_fps: metrics.min_fps,
        max_fps: metrics.max_fps,
        low_1_fps: metrics.low_1_fps,
        low_01_fps: metrics.low_01_fps,
        frametime_ms: metrics.frametime_ms,
        frametime_history: metrics.frametime_history,
        frame_count: metrics.frame_count,
        session_secs: metrics.session_secs,
    }
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        let mut etw_running = false;
        let mut last_sync_visible = false;

        loop {
            let Some(state) = app.try_state::<HudState>() else {
                thread::sleep(Duration::from_millis(400));
                continue;
            };
            if state.shutdown_flag.load(Ordering::Relaxed) {
                stop_etw(&state);
                break;
            }

            let feature_on = crate::core::catalog::enabled(&app, "hud");

            if !feature_on {
                if etw_running {
                    stop_etw(&state);
                    etw_running = false;
                }
                if last_sync_visible {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || overlay::hide_immediate(&handle));
                    last_sync_visible = false;
                }
                thread::sleep(Duration::from_millis(800));
                continue;
            }

            // Поднимаем ETW-коллектор при включённой фиче
            if !etw_running {
                let status_now = {
                    let lock = state.collector.lock().unwrap_or_else(|e| e.into_inner());
                    lock.status.clone()
                };
                if status_now == EtwStatus::Stopped {
                    start_etw(&state);
                    etw_running = true;
                }
            }

            // Первичная синхронизация окна оверлея после старта
            let cfg_snap = guard(&state.config).clone();
            if cfg_snap.visible != last_sync_visible {
                let handle = app.clone();
                let cfg_for_ui = cfg_snap.clone();
                let _ = app.run_on_main_thread(move || {
                    overlay::sync_window(&handle, &cfg_for_ui, true);
                });
                last_sync_visible = cfg_snap.visible;
            }

            let telemetry = build_telemetry(&state);
            let _ = app.emit("hud-telemetry", telemetry);

            thread::sleep(Duration::from_millis(250));
        }
    });
}

fn start_etw(state: &HudState) {
    stop_etw(state);
    let stop_flag = Arc::new(AtomicBool::new(false));
    *guard(&state.etw_stop) = Some(stop_flag.clone());

    let collector = state.collector.clone();
    let collector_status = state.collector.clone();
    thread::spawn(move || {
        etw::run_etw_loop(
            stop_flag,
            Arc::new(move |ev| on_present_event(&collector, ev)),
            move |status, err| {
                let mut lock = collector_status.lock().unwrap_or_else(|e| e.into_inner());
                lock.status = status;
                lock.error = err;
            },
        );
    });
}

fn stop_etw(state: &HudState) {
    if let Some(flag) = guard(&state.etw_stop).take() {
        flag.store(true, Ordering::Relaxed);
    }
    etw::stop_session();
    let mut lock = state.collector.lock().unwrap_or_else(|e| e.into_inner());
    if lock.status == EtwStatus::Running {
        lock.status = EtwStatus::Stopped;
    }
}

pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<HudState>() {
        state.shutdown_flag.store(true, Ordering::Relaxed);
        stop_etw(&state);
    }
    overlay::hide_immediate(app);
}

pub fn sync_feature(app: &AppHandle, enabled: bool) {
    if !enabled {
        if let Some(state) = app.try_state::<HudState>() {
            stop_etw(&state);
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || overlay::hide_immediate(&handle));
    } else if let Some(state) = app.try_state::<HudState>() {
        let cfg = guard(&state.config).clone();
        let _ = app.emit("hud-config", cfg.clone());
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || overlay::sync_window(&handle, &cfg, true));
    }
}

pub fn toggle_overlay_hotkey(app: &AppHandle) {
    let Some(state) = app.try_state::<HudState>() else {
        return;
    };
    let Some(app_state) = app.try_state::<AppState>() else {
        return;
    };
    let cfg = {
        let mut cfg = guard(&state.config);
        cfg.visible = !cfg.visible;
        if !cfg.visible {
            cfg.edit_mode = false;
        }
        let cloned = cfg.clone();
        let _ = config::save(&app_state.root, &cloned);
        cloned
    };
    let _ = app.emit("hud-config", cfg.clone());
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || overlay::sync_window(&handle, &cfg, true));
}

pub fn cycle_scene_hotkey(app: &AppHandle) {
    let Some(state) = app.try_state::<HudState>() else {
        return;
    };
    let Some(app_state) = app.try_state::<AppState>() else {
        return;
    };
    let cfg = {
        let mut cfg = guard(&state.config);
        if cfg.scenes.len() > 1 {
            let idx = cfg
                .scenes
                .iter()
                .position(|s| s.id == cfg.active_scene_id)
                .unwrap_or(0);
            let next = (idx + 1) % cfg.scenes.len();
            cfg.active_scene_id = cfg.scenes[next].id.clone();
        }
        let cloned = cfg.clone();
        let _ = config::save(&app_state.root, &cloned);
        cloned
    };
    let _ = app.emit("hud-config", cfg);
}

pub fn reset_stats_hotkey(app: &AppHandle) {
    if let Some(state) = app.try_state::<HudState>() {
        let mut lock = state.collector.lock().unwrap_or_else(|e| e.into_inner());
        for tr in lock.trackers.values_mut() {
            tr.buffer.reset();
        }
        drop(lock);
        let snap = build_telemetry(&state);
        let _ = app.emit("hud-telemetry", snap);
    }
}

#[tauri::command]
pub fn hud_config(app: AppHandle, state: State<'_, HudState>) -> Result<HudConfig, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    Ok(guard(&state.config).clone())
}

#[tauri::command]
pub fn hud_save_config(
    app: AppHandle,
    state: State<'_, HudState>,
    config: HudConfig,
) -> Result<HudConfig, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    let clean = config::sanitize(config);
    config::save(&app_state.root, &clean)?;
    *guard(&state.config) = clean.clone();
    let _ = app.emit("hud-config", clean.clone());
    let handle = app.clone();
    let cfg_ui = clean.clone();
    let _ = app.run_on_main_thread(move || overlay::sync_window(&handle, &cfg_ui, true));
    Ok(clean)
}

#[tauri::command]
pub fn hud_telemetry(
    app: AppHandle,
    state: State<'_, HudState>,
) -> Result<HudTelemetrySnapshot, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    Ok(build_telemetry(&state))
}

#[tauri::command]
pub fn hud_set_visible(
    app: AppHandle,
    state: State<'_, HudState>,
    visible: bool,
) -> Result<HudConfig, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    let clean = {
        let mut cfg = guard(&state.config);
        cfg.visible = visible;
        if !visible {
            cfg.edit_mode = false;
        }
        let cloned = cfg.clone();
        config::save(&app_state.root, &cloned)?;
        cloned
    };
    let _ = app.emit("hud-config", clean.clone());
    let handle = app.clone();
    let cfg_ui = clean.clone();
    let _ = app.run_on_main_thread(move || overlay::sync_window(&handle, &cfg_ui, true));
    Ok(clean)
}

#[tauri::command]
pub fn hud_set_edit_mode(
    app: AppHandle,
    state: State<'_, HudState>,
    edit_mode: bool,
) -> Result<HudConfig, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    let clean = {
        let mut cfg = guard(&state.config);
        cfg.edit_mode = edit_mode;
        if edit_mode {
            cfg.visible = true;
        }
        let cloned = cfg.clone();
        config::save(&app_state.root, &cloned)?;
        cloned
    };
    let _ = app.emit("hud-config", clean.clone());
    let handle = app.clone();
    let cfg_ui = clean.clone();
    let _ = app.run_on_main_thread(move || overlay::sync_window(&handle, &cfg_ui, true));
    Ok(clean)
}

#[tauri::command]
pub fn hud_cycle_scene(app: AppHandle, state: State<'_, HudState>) -> Result<HudConfig, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    cycle_scene_hotkey(&app);
    Ok(guard(&state.config).clone())
}

#[tauri::command]
pub fn hud_reset_stats(
    app: AppHandle,
    state: State<'_, HudState>,
) -> Result<HudTelemetrySnapshot, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    reset_stats_hotkey(&app);
    Ok(build_telemetry(&state))
}

#[tauri::command]
pub fn hud_list_processes(
    app: AppHandle,
    state: State<'_, HudState>,
) -> Result<Vec<HudProcessInfo>, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    let ignored = guard(&state.config).ignored_processes.clone();
    Ok(etw::list_windowed_processes(&ignored))
}

#[tauri::command]
pub fn hud_list_monitors(app: AppHandle) -> Result<Vec<HudMonitorInfo>, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    Ok(overlay::list_monitors(&app))
}

#[tauri::command]
pub fn hud_elevate(app: AppHandle) -> Result<(), String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    if hwmon::is_process_elevated() {
        // Уже elevated — просто перезапустим ETW-коллектор
        if let Some(state) = app.try_state::<HudState>() {
            start_etw(&state);
        }
        return Ok(());
    }
    let parent_hwnd = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| HWND(h.0));
    etw::relaunch_elevated(parent_hwnd)?;
    debug::note("info", "hud: перезапуск с правами администратора для ETW");
    crate::shell::shutdown_all(&app);
    app.exit(0);
    Ok(())
}
