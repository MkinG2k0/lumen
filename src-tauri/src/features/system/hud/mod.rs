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

fn emit_hud_event<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    let _ = app.emit_to("main", event, payload);
}

/// Read visibility when the UI task runs, not when it is queued. A quick
/// off/on must not let an older queued hide override the currently saved state.
pub(crate) fn queue_overlay_sync(app: &AppHandle) {
    let handle = app.clone();
    crate::shell::post_to_main(app, move || {
        let Some(state) = handle.try_state::<HudState>() else {
            return;
        };
        let cfg = guard(&state.config).clone();
        let enabled = crate::core::catalog::enabled(&handle, "hud");
        overlay::sync_window(&handle, &cfg, enabled);
    });
}

pub(crate) fn hide_from_window_close(app: &AppHandle) {
    let cfg = {
        let Some(state) = app.try_state::<HudState>() else {
            overlay::hide_immediate(app);
            return;
        };
        let mut cfg = guard(&state.config);
        cfg.visible = false;
        cfg.edit_mode = false;
        cfg.clone()
    };
    if let Some(app_state) = app.try_state::<AppState>() {
        let root = app_state.root.clone();
        let cfg_save = cfg.clone();
        thread::spawn(move || {
            let _ = config::save(&root, &cfg_save);
        });
    }
    emit_hud_event(app, "hud-config", cfg);
    overlay::hide_immediate(app);
}

pub(crate) fn telemetry_snapshot(app: &AppHandle) -> HudTelemetrySnapshot {
    let Some(state) = app.try_state::<HudState>() else {
        return HudTelemetrySnapshot::default();
    };
    build_telemetry(&state)
}

pub fn spawn(app: AppHandle) {
    queue_overlay_sync(&app);
    thread::spawn(move || {
        let mut etw_running = false;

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
            let panel_wants_fps = crate::features::phone_panel::needs_fps(&app);

            if !feature_on && !panel_wants_fps {
                if etw_running {
                    stop_etw(&state);
                    etw_running = false;
                }
                thread::sleep(Duration::from_millis(800));
                continue;
            }

            // Поднимаем ETW-коллектор при включённой фиче или активной панели телефона с виджетом FPS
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

            if feature_on {
                let telemetry = build_telemetry(&state);
                let _ = app.emit_to("main", "hud-telemetry", telemetry.clone());
                if guard(&state.config).visible && overlay::is_active_for_events(&app) {
                    overlay::push_data(telemetry, hwmon::read_snapshot(&app));
                }
            }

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

fn stop_etw_async(state: &HudState) {
    if let Some(flag) = guard(&state.etw_stop).take() {
        flag.store(true, Ordering::Relaxed);
    }
    {
        let mut lock = state.collector.lock().unwrap_or_else(|e| e.into_inner());
        if lock.status == EtwStatus::Running {
            lock.status = EtwStatus::Stopped;
        }
    }
    thread::spawn(etw::stop_session);
}

pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<HudState>() {
        state.shutdown_flag.store(true, Ordering::Relaxed);
        stop_etw(&state);
    }
    overlay::destroy_immediate(app);
}

pub fn sync_feature(app: &AppHandle, enabled: bool) {
    if !enabled {
        if let Some(state) = app.try_state::<HudState>() {
            stop_etw_async(&state);
        }
    } else if let Some(state) = app.try_state::<HudState>() {
        let cfg = guard(&state.config).clone();
        emit_hud_event(app, "hud-config", cfg);
    }
    queue_overlay_sync(app);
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
    emit_hud_event(app, "hud-config", cfg);
    queue_overlay_sync(app);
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
    emit_hud_event(app, "hud-config", cfg);
    queue_overlay_sync(app);
}

pub fn reset_stats_hotkey(app: &AppHandle) {
    if let Some(state) = app.try_state::<HudState>() {
        let mut lock = state.collector.lock().unwrap_or_else(|e| e.into_inner());
        for tr in lock.trackers.values_mut() {
            tr.buffer.reset();
        }
        drop(lock);
        let snap = build_telemetry(&state);
        emit_hud_event(app, "hud-telemetry", snap.clone());
        if guard(&state.config).visible && overlay::is_active_for_events(app) {
            overlay::push_data(snap, hwmon::read_snapshot(app));
        }
    }
}

#[tauri::command]
pub fn hud_config(app: AppHandle, state: State<'_, HudState>) -> Result<HudConfig, String> {
    let app_state = app.state::<AppState>();
    crate::core::catalog::require(&app_state, "hud")?;
    Ok(guard(&state.config).clone())
}

#[tauri::command]
pub async fn hud_save_config(
    app: AppHandle,
    config: HudConfig,
) -> Result<HudConfig, String> {
    let root = {
        let app_state = app.state::<AppState>();
        crate::core::catalog::require(&app_state, "hud")?;
        app_state.root.clone()
    };
    let clean = config::sanitize(config);
    let clean_save = clean.clone();
    crate::shell::off_ui(move || config::save(&root, &clean_save)).await??;
    {
        let state = app.state::<HudState>();
        *guard(&state.config) = clean.clone();
    }
    emit_hud_event(&app, "hud-config", clean.clone());
    queue_overlay_sync(&app);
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
pub async fn hud_set_visible(
    app: AppHandle,
    visible: bool,
) -> Result<HudConfig, String> {
    let root = {
        let app_state = app.state::<AppState>();
        crate::core::catalog::require(&app_state, "hud")?;
        app_state.root.clone()
    };
    let clean = {
        let state = app.state::<HudState>();
        let mut cfg = guard(&state.config);
        cfg.visible = visible;
        if !visible {
            cfg.edit_mode = false;
        }
        cfg.clone()
    };
    let clean_save = clean.clone();
    crate::shell::off_ui(move || config::save(&root, &clean_save)).await??;
    emit_hud_event(&app, "hud-config", clean.clone());
    queue_overlay_sync(&app);
    Ok(clean)
}

#[tauri::command]
pub async fn hud_set_edit_mode(
    app: AppHandle,
    edit_mode: bool,
) -> Result<HudConfig, String> {
    let root = {
        let app_state = app.state::<AppState>();
        crate::core::catalog::require(&app_state, "hud")?;
        app_state.root.clone()
    };
    let clean = {
        let state = app.state::<HudState>();
        let mut cfg = guard(&state.config);
        cfg.edit_mode = edit_mode;
        if edit_mode {
            cfg.visible = true;
        }
        cfg.clone()
    };
    let clean_save = clean.clone();
    crate::shell::off_ui(move || config::save(&root, &clean_save)).await??;
    emit_hud_event(&app, "hud-config", clean.clone());
    queue_overlay_sync(&app);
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
