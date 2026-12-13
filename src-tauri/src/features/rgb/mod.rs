pub mod conflicts;
pub mod effects;
pub mod layout;
pub mod model;
pub mod openrgb;
pub mod wled;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::debug;
use crate::core::models::now_ms;
use crate::core::state::{guard, AppState, StatsState};
use crate::features::rgb::conflicts::detect_rgb_conflicts;
use crate::features::rgb::effects::{EffectEngine, EffectTelemetry, ScreenSampler};
use crate::features::rgb::layout::{generate_topology_nodes, sample_device_leds};
use crate::features::rgb::model::{
    virtual_rig_devices, RgbConfig, RgbConflictApp, RgbDevice, RgbEffectKind, RgbFrameEvent,
    RgbLiveSnapshot, RgbPlacement, RgbTempSource, RgbTopology, RgbTransportKind, CANVAS_H,
    CANVAS_W, FRAME_H, FRAME_W,
};
use crate::features::rgb::openrgb::{
    find_openrgb_exe, install_openrgb_portable, is_openrgb_process_running, spawn_openrgb_server,
    OpenRgbClient,
};
use crate::features::rgb::wled::WledSender;
use crate::features::system::hwmon::HwMonState;

const RGB_FILE: &str = "rgb.json";
const PREVIEW_TTL: Duration = Duration::from_millis(3000);
const PREVIEW_INTERVAL: Duration = Duration::from_millis(50);
const OPENRGB_STARTING_GRACE: Duration = Duration::from_secs(45);
const OPENRGB_WARMUP_DURATION: Duration = Duration::from_secs(45);
const OPENRGB_AUTO_LAUNCH_COOLDOWN: Duration = Duration::from_secs(30);
const OPENRGB_MAX_AUTO_LAUNCH_ATTEMPTS: u32 = 3;

pub(crate) fn should_attempt_auto_launch(
    auto_launch_enabled: bool,
    starting_active: bool,
    attempts: u32,
    last_attempt: Option<Instant>,
    now: Instant,
) -> bool {
    auto_launch_enabled
        && !starting_active
        && attempts < OPENRGB_MAX_AUTO_LAUNCH_ATTEMPTS
        && last_attempt
            .is_none_or(|ts| now.duration_since(ts) >= OPENRGB_AUTO_LAUNCH_COOLDOWN)
}

struct RgbInner {
    root: PathBuf,
    config: RgbConfig,
    openrgb_connected: bool,
    openrgb_starting_until: Option<Instant>,
    openrgb_version: Option<u32>,
    openrgb_error: Option<String>,
    openrgb_devices: Vec<(u32, RgbDevice)>,
    conflicts: Vec<RgbConflictApp>,
    telemetry_temp_c: Option<f32>,
    telemetry_load_pct: f32,
    last_preview_heartbeat: Option<Instant>,
    rescan_requested: bool,
    blackout_requested: bool,
}

pub struct RgbState {
    inner: Arc<(Mutex<RgbInner>, Condvar)>,
    stop: Arc<AtomicBool>,
    done: Arc<(Mutex<bool>, Condvar)>,
    sampler: Arc<ScreenSampler>,
}

pub(crate) fn is_preview_active(last_heartbeat: Option<Instant>, now: Instant) -> bool {
    last_heartbeat
        .and_then(|ts| now.checked_duration_since(ts))
        .is_some_and(|elapsed| elapsed <= PREVIEW_TTL)
}

pub(crate) fn should_emit_preview(
    main_visible: bool,
    last_heartbeat: Option<Instant>,
    now: Instant,
) -> bool {
    main_visible && is_preview_active(last_heartbeat, now)
}

pub(crate) fn load_config_file(root: &Path) -> RgbConfig {
    let path = root.join(RGB_FILE);
    let mut cfg = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<RgbConfig>(&bytes).ok())
        .unwrap_or_default()
        .normalized();
    ensure_virtual_placements(&mut cfg);
    cfg
}

pub(crate) fn save_config_file(root: &Path, cfg: &RgbConfig) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| format!("Не удалось создать папку настроек: {e}"))?;
    let json = serde_json::to_vec_pretty(cfg)
        .map_err(|e| format!("Не удалось сериализовать rgb.json: {e}"))?;
    std::fs::write(root.join(RGB_FILE), json)
        .map_err(|e| format!("Не удалось сохранить rgb.json: {e}"))
}

fn ensure_virtual_placements(cfg: &mut RgbConfig) {
    let (_, defaults) = virtual_rig_devices();
    for (id, placement) in defaults {
        cfg.placements.entry(id).or_insert(placement);
    }
}

fn auto_placement_for(device: &RgbDevice, slot: usize) -> RgbPlacement {
    let col = (slot % 3) as f32;
    let row = ((slot / 3) % 3) as f32;
    let (width, height) = match device.topology {
        RgbTopology::Ring => (52.0, 52.0),
        RgbTopology::Matrix => (96.0, 40.0),
        RgbTopology::Linear => {
            if device.device_type == "dram" {
                (18.0, 68.0)
            } else {
                (92.0, 22.0)
            }
        }
    };
    RgbPlacement {
        device_id: device.id.clone(),
        x: (60.0 + col * 98.0).clamp(24.0, CANVAS_W - 24.0),
        y: (48.0 + row * 56.0).clamp(24.0, CANVAS_H - 24.0),
        width,
        height,
        scale: 1.0,
        rotation_deg: 0.0,
        flip_x: false,
        flip_y: false,
        enabled: true,
        brightness: 100,
        topology_override: None,
    }
}

fn build_device_list(inner: &RgbInner) -> Vec<RgbDevice> {
    let mut devices = Vec::new();
    for (_, dev) in &inner.openrgb_devices {
        devices.push(dev.clone());
    }
    for ep in &inner.config.wled {
        if !ep.enabled || ep.host.trim().is_empty() {
            continue;
        }
        devices.push(RgbDevice {
            id: format!("wled:{}", ep.id),
            name: ep.name.clone(),
            vendor: "WLED".into(),
            device_type: "ledstrip".into(),
            transport: RgbTransportKind::Wled,
            topology: RgbTopology::Linear,
            matrix_cols: None,
            matrix_rows: None,
            has_direct_mode: true,
            leds: generate_topology_nodes(ep.led_count, RgbTopology::Linear, None, None),
            zones: Vec::new(),
        });
    }
    if inner.config.virtual_rig {
        let (vdevs, _) = virtual_rig_devices();
        devices.extend(vdevs);
    }
    devices
}

fn ensure_all_placements(cfg: &mut RgbConfig, devices: &[RgbDevice]) -> bool {
    let mut changed = false;
    let mut slot = cfg.placements.len();
    for dev in devices {
        if !cfg.placements.contains_key(&dev.id) {
            cfg.placements
                .insert(dev.id.clone(), auto_placement_for(dev, slot));
            slot += 1;
            changed = true;
        }
    }
    changed
}

fn build_snapshot(inner: &RgbInner) -> RgbLiveSnapshot {
    let devices = build_device_list(inner);
    let mut cfg = inner.config.clone();
    ensure_all_placements(&mut cfg, &devices);
    let openrgb_exe_found =
        find_openrgb_exe(Some(&inner.root), cfg.openrgb.exe_path.as_deref()).is_some();
    let openrgb_starting = !inner.openrgb_connected
        && inner
            .openrgb_starting_until
            .is_some_and(|until| Instant::now() < until);
    RgbLiveSnapshot {
        ts: now_ms(),
        config: cfg,
        openrgb_connected: inner.openrgb_connected,
        openrgb_starting,
        openrgb_version: inner.openrgb_version,
        openrgb_exe_found,
        openrgb_error: inner.openrgb_error.clone(),
        devices,
        conflicts: inner.conflicts.clone(),
        telemetry_temp_c: inner.telemetry_temp_c,
        telemetry_load_pct: inner.telemetry_load_pct,
    }
}

fn openrgb_maint_interval(
    connected: bool,
    warming_up: bool,
    starting_active: bool,
    reconnect_backoff: Duration,
) -> Duration {
    if connected {
        if warming_up {
            Duration::from_secs(3)
        } else {
            Duration::from_secs(15)
        }
    } else if starting_active {
        Duration::from_secs(1)
    } else {
        reconnect_backoff
    }
}

pub fn new_state(root: &Path) -> RgbState {
    let cfg = load_config_file(root);
    let inner = RgbInner {
        root: root.to_path_buf(),
        config: cfg,
        openrgb_connected: false,
        openrgb_starting_until: None,
        openrgb_version: None,
        openrgb_error: None,
        openrgb_devices: Vec::new(),
        conflicts: Vec::new(),
        telemetry_temp_c: None,
        telemetry_load_pct: 0.0,
        last_preview_heartbeat: None,
        rescan_requested: true,
        blackout_requested: false,
    };
    RgbState {
        inner: Arc::new((Mutex::new(inner), Condvar::new())),
        stop: Arc::new(AtomicBool::new(false)),
        done: Arc::new((Mutex::new(false), Condvar::new())),
        sampler: Arc::new(ScreenSampler::new()),
    }
}

fn read_telemetry(app: &AppHandle, source: RgbTempSource) -> (Option<f32>, f32) {
    let (mut cpu_t, mut gpu_t, mut cpu_load, mut gpu_load) = (None, None, 0.0f32, 0.0f32);
    if let Some(stats_state) = app.try_state::<StatsState>() {
        let stats = guard(&stats_state.stats);
        cpu_t = stats.cpu_temp;
        gpu_t = stats.gpu_temp;
        cpu_load = stats.cpu;
        gpu_load = stats.gpu_load.unwrap_or(0.0);
    }
    if (cpu_t.is_none() || gpu_t.is_none()) && app.try_state::<HwMonState>().is_some() {
        let hw = app.state::<HwMonState>();
        let snap = guard(&hw.snapshot);
        for node in &snap.hardware {
            let ht = node.hardware_type.to_ascii_lowercase();
            for s in &node.sensors {
                if !s.sensor_type.eq_ignore_ascii_case("temperature") {
                    continue;
                }
                let Some(v) = s.value else { continue };
                if cpu_t.is_none() && ht.contains("cpu") {
                    cpu_t = Some(v as f32);
                } else if gpu_t.is_none() && ht.contains("gpu") {
                    gpu_t = Some(v as f32);
                }
            }
        }
    }
    let temp = match source {
        RgbTempSource::Cpu => cpu_t,
        RgbTempSource::Gpu => gpu_t,
        RgbTempSource::Max => match (cpu_t, gpu_t) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        },
    };
    let load = match source {
        RgbTempSource::Cpu => cpu_load,
        RgbTempSource::Gpu => gpu_load,
        RgbTempSource::Max => cpu_load.max(gpu_load),
    };
    (temp, load)
}

fn send_blackout(
    client: &mut Option<OpenRgbClient>,
    openrgb_devices: &[(u32, RgbDevice)],
    wled_sender: &WledSender,
    wled_endpoints: &[model::WledEndpoint],
) {
    if let Some(cli) = client.as_mut() {
        for (idx, dev) in openrgb_devices {
            if dev.has_direct_mode && !dev.leds.is_empty() {
                let black = vec![[0u8; 3]; dev.leds.len()];
                let _ = cli.update_device_leds(*idx, &black);
            }
        }
    }
    for ep in wled_endpoints {
        if ep.enabled && !ep.host.trim().is_empty() {
            let black = vec![[0u8; 3]; ep.led_count as usize];
            wled_sender.send(&ep.host, ep.port, &black);
        }
    }
}

pub fn spawn(app: AppHandle) {
    let state = app.state::<RgbState>();
    let pair = state.inner.clone();
    let stop = state.stop.clone();
    let done = state.done.clone();
    let sampler = state.sampler.clone();

    thread::Builder::new()
        .name("lumen-rgb-engine".into())
        .spawn(move || {
            let mut engine = EffectEngine::new();
            let mut frame = vec![[0u8; 3]; FRAME_W * FRAME_H];
            let mut raw_rgb_bytes = vec![0u8; FRAME_W * FRAME_H * 3];
            let mut openrgb_client: Option<OpenRgbClient> = None;
            let wled_sender = WledSender::new();
            let mut prev_sent: HashMap<String, Vec<[u8; 3]>> = HashMap::new();

            let start_instant = Instant::now();
            let mut last_tick = start_instant;
            let mut last_preview_emit = start_instant - PREVIEW_INTERVAL;
            let mut last_maintenance = start_instant - Duration::from_secs(60);
            let mut last_static_refresh = start_instant;
            let mut connected_at: Option<Instant> = None;
            let mut last_auto_launch: Option<Instant> = None;
            let mut auto_launch_attempts: u32 = 0;
            let mut reconnect_backoff = Duration::from_secs(2);
            let mut was_active = false;
            let mut logged_active = false;

            while !stop.load(Ordering::Relaxed) {
                let feature_on = crate::core::catalog::enabled(&app, "rgb");
                let main_visible = app
                    .get_webview_window("main")
                    .is_some_and(|w| w.is_visible().unwrap_or(false));
                let (cfg, rescan, starting_active, preview_now) = {
                    let (lock, cvar) = &*pair;
                    let mut inner = guard(lock);
                    if !feature_on || !inner.config.master_enabled {
                        if was_active || inner.blackout_requested {
                            let odevs = inner.openrgb_devices.clone();
                            let wleds = inner.config.wled.clone();
                            inner.blackout_requested = false;
                            drop(inner);
                            sampler.set_active(false);
                            send_blackout(&mut openrgb_client, &odevs, &wled_sender, &wleds);
                            prev_sent.clear();
                            was_active = false;
                            inner = guard(lock);
                        }
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let _ = cvar.wait_timeout(inner, Duration::from_millis(400));
                        continue;
                    }
                    let rescan = inner.rescan_requested;
                    inner.rescan_requested = false;
                    let now_check = Instant::now();
                    let starting_active = inner
                        .openrgb_starting_until
                        .is_some_and(|until| now_check < until);
                    let preview_now =
                        should_emit_preview(main_visible, inner.last_preview_heartbeat, now_check);
                    (inner.config.clone(), rescan, starting_active, preview_now)
                };

                was_active = true;
                if !logged_active {
                    logged_active = true;
                    debug::note(
                        "info",
                        format!(
                            "rgb: старт движка (openrgb={}, auto_launch={}, wled={})",
                            cfg.openrgb.enabled,
                            cfg.openrgb.auto_launch,
                            cfg.wled.len()
                        ),
                    );
                }
                let now = Instant::now();
                let warming_up = connected_at
                    .is_some_and(|ts| now.duration_since(ts) < OPENRGB_WARMUP_DURATION);
                if warming_up && now.duration_since(last_static_refresh) >= Duration::from_secs(5) {
                    last_static_refresh = now;
                    prev_sent.clear();
                }
                let maint_interval = openrgb_maint_interval(
                    openrgb_client.is_some(),
                    warming_up,
                    starting_active,
                    reconnect_backoff,
                );
                let need_maintenance = rescan || now.duration_since(last_maintenance) >= maint_interval;

                if need_maintenance {
                    last_maintenance = now;
                    if rescan {
                        wled_sender.clear_cache();
                        prev_sent.clear();
                        reconnect_backoff = Duration::from_secs(5);
                    }
                    let found_conflicts = detect_rgb_conflicts();
                    let mut connected = openrgb_client.is_some();
                    let mut version = openrgb_client.as_ref().map(|c| c.protocol_version());
                    let mut error: Option<String> = None;
                    let mut scanned_devices: Option<Vec<(u32, RgbDevice)>> = None;
                    let mut just_auto_launched = false;

                    if !cfg.openrgb.enabled {
                        openrgb_client = None;
                        connected_at = None;
                        connected = false;
                        version = None;
                        scanned_devices = Some(Vec::new());
                    } else if rescan || openrgb_client.is_none() {
                        match OpenRgbClient::connect(&cfg.openrgb.host, cfg.openrgb.port) {
                            Ok(mut cli) => {
                                version = Some(cli.protocol_version());
                                match cli.enumerate_devices(&cfg.openrgb.zone_sizes) {
                                    Ok(devs) => {
                                        let summary: Vec<String> = devs
                                            .iter()
                                            .map(|(_, d)| {
                                                format!(
                                                    "{}[{} leds, direct={}]",
                                                    d.name,
                                                    d.leds.len(),
                                                    d.has_direct_mode
                                                )
                                            })
                                            .collect();
                                        debug::note(
                                            "info",
                                            format!(
                                                "rgb: OpenRGB подключён, устройств {}: {}",
                                                devs.len(),
                                                summary.join(", ")
                                            ),
                                        );
                                        connected = true;
                                        connected_at.get_or_insert(now);
                                        auto_launch_attempts = 0;
                                        prev_sent.clear();
                                        last_static_refresh = now;
                                        scanned_devices = Some(devs);
                                        openrgb_client = Some(cli);
                                        reconnect_backoff = Duration::from_secs(2);
                                    }
                                    Err(err) => {
                                        connected = false;
                                        connected_at = None;
                                        if starting_active {
                                            error = None;
                                            reconnect_backoff = Duration::from_secs(1);
                                        } else {
                                            debug::note("warn", format!("rgb: OpenRGB enumerate: {err}"));
                                            error = Some(err);
                                            reconnect_backoff =
                                                (reconnect_backoff * 2).min(Duration::from_secs(20));
                                        }
                                        openrgb_client = None;
                                    }
                                }
                            }
                            Err(err) => {
                                let suppress_err = if starting_active {
                                    reconnect_backoff = Duration::from_secs(1);
                                    true
                                } else if should_attempt_auto_launch(
                                    cfg.openrgb.auto_launch,
                                    starting_active,
                                    auto_launch_attempts,
                                    last_auto_launch,
                                    now,
                                ) {
                                    last_auto_launch = Some(now);
                                    if is_openrgb_process_running() {
                                        debug::note(
                                            "info",
                                            "rgb: OpenRGB уже запущен, ждём SDK-порт",
                                        );
                                        just_auto_launched = true;
                                        reconnect_backoff = Duration::from_secs(1);
                                        true
                                    } else {
                                        auto_launch_attempts += 1;
                                        let root_dir = {
                                            let (lock, _) = &*pair;
                                            guard(lock).root.clone()
                                        };
                                        if let Some(exe) = find_openrgb_exe(
                                            Some(&root_dir),
                                            cfg.openrgb.exe_path.as_deref(),
                                        ) {
                                            match spawn_openrgb_server(&exe, cfg.openrgb.port) {
                                                Ok(()) => {
                                                    debug::note(
                                                        "info",
                                                        format!(
                                                            "rgb: автозапуск OpenRGB #{} ({})",
                                                            auto_launch_attempts,
                                                            exe.display()
                                                        ),
                                                    );
                                                    just_auto_launched = true;
                                                    reconnect_backoff = Duration::from_secs(1);
                                                    true
                                                }
                                                Err(launch_err) => {
                                                    debug::note(
                                                        "warn",
                                                        format!("rgb: ошибка запуска OpenRGB: {launch_err}"),
                                                    );
                                                    reconnect_backoff = Duration::from_secs(2);
                                                    false
                                                }
                                            }
                                        } else {
                                            debug::note("warn", "rgb: OpenRGB.exe не найден");
                                            false
                                        }
                                    }
                                } else {
                                    reconnect_backoff = (reconnect_backoff * 2).min(Duration::from_secs(20));
                                    false
                                };
                                connected = false;
                                connected_at = None;
                                version = None;
                                error = if suppress_err { None } else { Some(err) };
                                openrgb_client = None;
                            }
                        }
                    } else if let Some(cli) = openrgb_client.as_mut() {
                        let known_count = {
                            let (lock, _) = &*pair;
                            guard(lock).openrgb_devices.len() as u32
                        };
                        match cli.controller_count() {
                            Ok(cnt) if cnt != known_count => {
                                debug::note(
                                    "info",
                                    format!("rgb: изменилось число контроллеров OpenRGB {known_count} -> {cnt}"),
                                );
                                if let Ok(devs) = cli.enumerate_devices(&cfg.openrgb.zone_sizes) {
                                    prev_sent.clear();
                                    scanned_devices = Some(devs);
                                }
                            }
                            Ok(_) => {}
                            Err(err) => {
                                debug::note("warn", format!("rgb: потеряна связь с OpenRGB: {err}"));
                                connected = false;
                                connected_at = None;
                                error = Some(err);
                                openrgb_client = None;
                            }
                        }
                    }

                    let (lock, _) = &*pair;
                    let mut inner = guard(lock);
                    let state_changed = inner.openrgb_connected != connected
                        || scanned_devices.is_some()
                        || rescan;
                    inner.conflicts = found_conflicts;
                    inner.openrgb_connected = connected;
                    if connected {
                        inner.openrgb_starting_until = None;
                    } else if just_auto_launched {
                        inner.openrgb_starting_until = Some(now + OPENRGB_STARTING_GRACE);
                    } else if inner
                        .openrgb_starting_until
                        .is_some_and(|until| now >= until)
                    {
                        inner.openrgb_starting_until = None;
                    }
                    inner.openrgb_version = version;
                    inner.openrgb_error = error;
                    if let Some(devs) = scanned_devices {
                        inner.openrgb_devices = devs;
                    }
                    let all_devs = build_device_list(&inner);
                    if ensure_all_placements(&mut inner.config, &all_devs) {
                        let _ = save_config_file(&inner.root, &inner.config);
                    }
                    if preview_now || state_changed {
                        let snap = build_snapshot(&inner);
                        drop(inner);
                        let _ = app.emit("rgb-state", snap);
                    }
                }

                let want_screen = cfg.active_effect.kind == RgbEffectKind::ScreenAmbilight;
                sampler.set_active(want_screen);

                let (temp_c, load_pct) = read_telemetry(&app, cfg.active_effect.temp_source);
                let screen_frame = if want_screen {
                    sampler.latest_frame()
                } else {
                    None
                };

                let dt = now.duration_since(last_tick).as_secs_f32().clamp(0.001, 0.25);
                last_tick = now;
                let time_secs = now.duration_since(start_instant).as_secs_f32();

                engine.render(
                    time_secs,
                    dt,
                    &cfg.active_effect,
                    &EffectTelemetry {
                        temp_c,
                        load_pct,
                        screen_frame,
                    },
                    &mut frame,
                );

                let (devices, placements, openrgb_idx_map) = {
                    let (lock, _) = &*pair;
                    let mut inner = guard(lock);
                    inner.telemetry_temp_c = temp_c;
                    inner.telemetry_load_pct = load_pct;
                    let devices = build_device_list(&inner);
                    ensure_all_placements(&mut inner.config, &devices);
                    let idx_map: HashMap<String, u32> = inner
                        .openrgb_devices
                        .iter()
                        .map(|(idx, d)| (d.id.clone(), *idx))
                        .collect();
                    (devices, inner.config.placements.clone(), idx_map)
                };

                let emit_preview = preview_now && now.duration_since(last_preview_emit) >= PREVIEW_INTERVAL;
                let mut preview_device_leds: BTreeMap<String, String> = BTreeMap::new();
                let mut openrgb_failed = false;

                for dev in &devices {
                    let Some(placement) = placements.get(&dev.id) else {
                        continue;
                    };
                    let sampled = sample_device_leds(&frame, dev, placement, cfg.master_brightness);

                    if emit_preview {
                        let mut bytes = Vec::with_capacity(sampled.len() * 3);
                        for rgb in &sampled {
                            bytes.extend_from_slice(rgb);
                        }
                        preview_device_leds.insert(dev.id.clone(), B64.encode(&bytes));
                    }

                    let changed = prev_sent.get(&dev.id) != Some(&sampled);
                    match dev.transport {
                        RgbTransportKind::Openrgb => {
                            if changed && dev.has_direct_mode {
                                if let (Some(cli), Some(&ctrl_idx)) =
                                    (openrgb_client.as_mut(), openrgb_idx_map.get(&dev.id))
                                {
                                    if cli.update_device_leds(ctrl_idx, &sampled).is_err() {
                                        openrgb_failed = true;
                                    } else {
                                        prev_sent.insert(dev.id.clone(), sampled);
                                    }
                                }
                            }
                        }
                        RgbTransportKind::Wled => {
                            let ep_id = dev.id.strip_prefix("wled:").unwrap_or(&dev.id);
                            if let Some(ep) = cfg.wled.iter().find(|w| w.id == ep_id && w.enabled) {
                                wled_sender.send(&ep.host, ep.port, &sampled);
                            }
                        }
                        RgbTransportKind::Virtual => {}
                    }
                }

                if openrgb_failed {
                    openrgb_client = None;
                    let (lock, _) = &*pair;
                    let mut inner = guard(lock);
                    inner.openrgb_connected = false;
                    inner.openrgb_error = Some("Соединение с OpenRGB потеряно".into());
                }

                if emit_preview {
                    last_preview_emit = now;
                    for (i, rgb) in frame.iter().enumerate() {
                        let o = i * 3;
                        raw_rgb_bytes[o] = rgb[0];
                        raw_rgb_bytes[o + 1] = rgb[1];
                        raw_rgb_bytes[o + 2] = rgb[2];
                    }
                    let evt = RgbFrameEvent {
                        width: FRAME_W as u16,
                        height: FRAME_H as u16,
                        rgb_b64: B64.encode(&raw_rgb_bytes),
                        device_leds: preview_device_leds,
                    };
                    let _ = app.emit("rgb-frame", evt);
                }

                let frame_ms = (1000u64 / cfg.fps.clamp(10, 60) as u64).max(16);
                let elapsed = Instant::now().duration_since(now);
                let target = Duration::from_millis(frame_ms);
                if elapsed < target {
                    let (lock, cvar) = &*pair;
                    let inner = guard(lock);
                    let _ = cvar.wait_timeout(inner, target - elapsed);
                }
            }

            sampler.shutdown();
            let exit_blackout = {
                let (lock, _) = &*pair;
                let inner = guard(lock);
                if inner.config.blackout_on_exit {
                    Some((inner.openrgb_devices.clone(), inner.config.wled.clone()))
                } else {
                    None
                }
            };
            if let Some((odevs, wleds)) = exit_blackout {
                send_blackout(&mut openrgb_client, &odevs, &wled_sender, &wleds);
            }
            let (done_lock, done_cvar) = &*done;
            let mut finished = guard(done_lock);
            *finished = true;
            done_cvar.notify_all();
        })
        .ok();
}

pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<RgbState>() {
        state.stop.store(true, Ordering::Relaxed);
        state.sampler.shutdown();
        {
            let (lock, cvar) = &*state.inner;
            let _inner = guard(lock);
            cvar.notify_all();
        }
        let (done_lock, done_cvar) = &*state.done;
        let finished = guard(done_lock);
        if !*finished {
            let _ = done_cvar.wait_timeout(finished, Duration::from_millis(750));
        }
    }
}

#[tauri::command]
pub fn rgb_snapshot(
    app_state: State<'_, AppState>,
    state: State<'_, RgbState>,
) -> Result<RgbLiveSnapshot, String> {
    crate::core::catalog::require(&app_state, "rgb")?;
    let (lock, _) = &*state.inner;
    let inner = guard(lock);
    Ok(build_snapshot(&inner))
}

#[tauri::command]
pub fn rgb_save_config(
    app: AppHandle,
    app_state: State<'_, AppState>,
    state: State<'_, RgbState>,
    config: RgbConfig,
) -> Result<RgbLiveSnapshot, String> {
    crate::core::catalog::require(&app_state, "rgb")?;
    let mut norm = config.normalized();
    let (lock, cvar) = &*state.inner;
    let snap = {
        let mut inner = guard(lock);
        let link_changed = inner.config.openrgb.host != norm.openrgb.host
            || inner.config.openrgb.port != norm.openrgb.port
            || inner.config.openrgb.enabled != norm.openrgb.enabled
            || inner.config.openrgb.zone_sizes != norm.openrgb.zone_sizes;
        ensure_virtual_placements(&mut norm);
        inner.config = norm;
        let devices = build_device_list(&inner);
        ensure_all_placements(&mut inner.config, &devices);
        if link_changed {
            inner.rescan_requested = true;
        }
        save_config_file(&app_state.root, &inner.config)?;
        let snap = build_snapshot(&inner);
        cvar.notify_all();
        snap
    };
    let _ = app.emit("rgb-state", snap.clone());
    Ok(snap)
}

#[tauri::command]
pub fn rgb_set_master(
    app: AppHandle,
    app_state: State<'_, AppState>,
    state: State<'_, RgbState>,
    enabled: bool,
) -> Result<RgbLiveSnapshot, String> {
    crate::core::catalog::require(&app_state, "rgb")?;
    let (lock, cvar) = &*state.inner;
    let snap = {
        let mut inner = guard(lock);
        inner.config.master_enabled = enabled;
        if !enabled {
            inner.blackout_requested = true;
        }
        save_config_file(&app_state.root, &inner.config)?;
        let snap = build_snapshot(&inner);
        cvar.notify_all();
        snap
    };
    let _ = app.emit("rgb-state", snap.clone());
    Ok(snap)
}

#[tauri::command]
pub fn rgb_rescan(
    app_state: State<'_, AppState>,
    state: State<'_, RgbState>,
) -> Result<RgbLiveSnapshot, String> {
    crate::core::catalog::require(&app_state, "rgb")?;
    let (lock, cvar) = &*state.inner;
    let snap = {
        let mut inner = guard(lock);
        inner.rescan_requested = true;
        let snap = build_snapshot(&inner);
        cvar.notify_all();
        snap
    };
    Ok(snap)
}

#[tauri::command]
pub fn rgb_launch_openrgb(
    app: AppHandle,
    app_state: State<'_, AppState>,
    state: State<'_, RgbState>,
) -> Result<RgbLiveSnapshot, String> {
    crate::core::catalog::require(&app_state, "rgb")?;
    let (exe_opt, port) = {
        let (lock, _) = &*state.inner;
        let inner = guard(lock);
        (
            find_openrgb_exe(Some(&inner.root), inner.config.openrgb.exe_path.as_deref()),
            inner.config.openrgb.port,
        )
    };
    let exe = exe_opt.ok_or_else(|| {
        "OpenRGB.exe не найден. Нажмите «Установить OpenRGB» или укажите путь к нему.".to_string()
    })?;
    spawn_openrgb_server(&exe, port)?;
    let (lock, cvar) = &*state.inner;
    let snap = {
        let mut inner = guard(lock);
        inner.config.openrgb.enabled = true;
        inner.openrgb_starting_until = Some(Instant::now() + OPENRGB_STARTING_GRACE);
        inner.openrgb_error = None;
        inner.rescan_requested = true;
        let _ = save_config_file(&app_state.root, &inner.config);
        let snap = build_snapshot(&inner);
        cvar.notify_all();
        snap
    };
    let _ = app.emit("rgb-state", snap.clone());
    Ok(snap)
}

#[tauri::command]
pub async fn rgb_install_openrgb(app: AppHandle) -> Result<RgbLiveSnapshot, String> {
    let root = {
        let app_state = app.state::<AppState>();
        crate::core::catalog::require(&app_state, "rgb")?;
        app_state.root.clone()
    };
    let installed_exe = crate::shell::off_ui(move || install_openrgb_portable(&root)).await??;

    let state = app.state::<RgbState>();
    let port = {
        let (lock, _) = &*state.inner;
        guard(lock).config.openrgb.port
    };
    let spawn_res = spawn_openrgb_server(&installed_exe, port);

    let snap = {
        let (lock, cvar) = &*state.inner;
        let mut inner = guard(lock);
        inner.config.openrgb.enabled = true;
        match spawn_res {
            Ok(()) => {
                inner.openrgb_starting_until = Some(Instant::now() + OPENRGB_STARTING_GRACE);
                inner.openrgb_error = None;
            }
            Err(err) => {
                inner.openrgb_starting_until = None;
                inner.openrgb_error = Some(err);
            }
        }
        inner.rescan_requested = true;
        let _ = save_config_file(&inner.root, &inner.config);
        let snap = build_snapshot(&inner);
        cvar.notify_all();
        snap
    };
    let _ = app.emit("rgb-state", snap.clone());
    Ok(snap)
}

#[tauri::command]
pub fn rgb_preview_heartbeat(
    app_state: State<'_, AppState>,
    state: State<'_, RgbState>,
) -> Result<(), String> {
    crate::core::catalog::require(&app_state, "rgb")?;
    let (lock, cvar) = &*state.inner;
    let mut inner = guard(lock);
    inner.last_preview_heartbeat = Some(Instant::now());
    cvar.notify_all();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn preview_is_active_only_within_heartbeat_ttl() {
        let now = Instant::now();
        assert!(!is_preview_active(None, now));
        assert!(is_preview_active(Some(now - Duration::from_millis(1500)), now));
        assert!(!is_preview_active(Some(now - Duration::from_millis(3500)), now));
        assert!(!should_emit_preview(false, Some(now - Duration::from_millis(500)), now));
        assert!(should_emit_preview(true, Some(now - Duration::from_millis(500)), now));
    }

    #[test]
    fn roundtrips_config_to_disk_with_auto_placements() {
        let dir = std::env::temp_dir().join(format!("lumen-rgb-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut cfg = RgbConfig::default();
        cfg.master_brightness = 72;
        save_config_file(&dir, &cfg).unwrap();
        let loaded = load_config_file(&dir);
        assert_eq!(loaded.master_brightness, 72);
        assert!(!loaded.placements.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn maint_interval_polls_fast_while_openrgb_is_starting() {
        assert_eq!(
            openrgb_maint_interval(false, false, true, Duration::from_secs(20)),
            Duration::from_secs(1)
        );
        assert_eq!(
            openrgb_maint_interval(false, false, false, Duration::from_secs(20)),
            Duration::from_secs(20)
        );
        assert_eq!(
            openrgb_maint_interval(true, true, false, Duration::from_secs(20)),
            Duration::from_secs(3)
        );
        assert_eq!(
            openrgb_maint_interval(true, false, false, Duration::from_secs(20)),
            Duration::from_secs(15)
        );
    }

    #[test]
    fn auto_launch_respects_cooldown_and_max_attempts() {
        let now = Instant::now();
        assert!(should_attempt_auto_launch(true, false, 0, None, now));
        assert!(!should_attempt_auto_launch(false, false, 0, None, now));
        assert!(!should_attempt_auto_launch(true, true, 0, None, now));
        assert!(!should_attempt_auto_launch(
            true,
            false,
            1,
            Some(now - Duration::from_secs(10)),
            now
        ));
        assert!(should_attempt_auto_launch(
            true,
            false,
            1,
            Some(now - Duration::from_secs(31)),
            now
        ));
        assert!(!should_attempt_auto_launch(
            true,
            false,
            OPENRGB_MAX_AUTO_LAUNCH_ATTEMPTS,
            Some(now - Duration::from_secs(60)),
            now
        ));
    }
}
