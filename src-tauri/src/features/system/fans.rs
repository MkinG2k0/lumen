use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::core::debug;
use crate::core::state::{guard, AppState};
use crate::features::system::hwmon::{self, HwMonSnapshot};

const FANS_FILE: &str = "fans.json";
const MAX_IMPORT_BYTES: usize = 4 * 1024 * 1024;
const CALIBRATION_STEPS: &[f64] = &[0.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0];

fn default_true() -> bool {
    true
}

fn default_version() -> String {
    "227".into()
}

fn default_hyst_val() -> f64 {
    2.0
}

fn default_resp_time() -> f64 {
    1.0
}

fn default_step() -> f64 {
    8.0
}

fn default_max_temp() -> f64 {
    90.0
}

fn default_min_temp() -> f64 {
    30.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TempSourceRef {
    #[serde(rename = "Identifier", default)]
    pub identifier: String,
    #[serde(rename = "IsHidden", default)]
    pub is_hidden: bool,
    #[serde(rename = "Name", default)]
    pub name: String,
    #[serde(rename = "NickName", default, skip_serializing_if = "Option::is_none")]
    pub nick_name: Option<String>,
    #[serde(rename = "SelectedTempSource", default, skip_serializing_if = "Option::is_none")]
    pub selected_temp_source: Option<Box<TempSourceRef>>,
    #[serde(rename = "SelectedTime", default, skip_serializing_if = "Option::is_none")]
    pub selected_time: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomSensorConfig {
    #[serde(rename = "Identifier", default)]
    pub identifier: String,
    #[serde(rename = "IsHidden", default)]
    pub is_hidden: bool,
    #[serde(rename = "Name", default)]
    pub name: String,
    #[serde(rename = "SelectedTempSource", default, skip_serializing_if = "Option::is_none")]
    pub selected_temp_source: Option<Box<TempSourceRef>>,
    #[serde(rename = "SelectedTime", default, skip_serializing_if = "Option::is_none")]
    pub selected_time: Option<u32>,
    #[serde(rename = "SelectedTempSources", default, skip_serializing_if = "Vec::is_empty")]
    pub selected_temp_sources: Vec<TempSourceRef>,
    #[serde(rename = "MixFunction", default, skip_serializing_if = "Option::is_none")]
    pub mix_function: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HysteresisConfig {
    #[serde(rename = "HysteresisValueDown", default = "default_hyst_val")]
    pub hysteresis_value_down: f64,
    #[serde(rename = "HysteresisValueUp", default = "default_hyst_val")]
    pub hysteresis_value_up: f64,
    #[serde(rename = "IgnoreHysteresisAtLimits", default = "default_true")]
    pub ignore_hysteresis_at_limits: bool,
    #[serde(rename = "ResponseTimeDown", default = "default_resp_time")]
    pub response_time_down: f64,
    #[serde(rename = "ResponseTimeUp", default = "default_resp_time")]
    pub response_time_up: f64,
}

impl Default for HysteresisConfig {
    fn default() -> Self {
        Self {
            hysteresis_value_down: 2.0,
            hysteresis_value_up: 2.0,
            ignore_hysteresis_at_limits: true,
            response_time_down: 1.0,
            response_time_up: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FanCurveConfig {
    #[serde(rename = "CommandMode", default)]
    pub command_mode: u8,
    #[serde(rename = "HysteresisConfig", default)]
    pub hysteresis_config: HysteresisConfig,
    #[serde(rename = "IsHidden", default)]
    pub is_hidden: bool,
    #[serde(rename = "MaximumCommand", default, skip_serializing_if = "Option::is_none")]
    pub maximum_command: Option<f64>,
    #[serde(rename = "MaximumTemperature", default = "default_max_temp")]
    pub maximum_temperature: f64,
    #[serde(rename = "MinimumTemperature", default = "default_min_temp")]
    pub minimum_temperature: f64,
    #[serde(rename = "MinimumFanSpeed", default, skip_serializing_if = "Option::is_none")]
    pub minimum_fan_speed: Option<f64>,
    #[serde(rename = "MaximumFanSpeed", default, skip_serializing_if = "Option::is_none")]
    pub maximum_fan_speed: Option<f64>,
    #[serde(rename = "Name", default)]
    pub name: String,
    #[serde(rename = "Points", default)]
    pub points: Vec<String>,
    #[serde(rename = "SelectedTempSource", default, skip_serializing_if = "Option::is_none")]
    pub selected_temp_source: Option<TempSourceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FanSensorConfig {
    #[serde(rename = "Identifier", default)]
    pub identifier: String,
    #[serde(rename = "IsHidden", default)]
    pub is_hidden: bool,
    #[serde(rename = "Name", default)]
    pub name: String,
    #[serde(rename = "NickName", default, skip_serializing_if = "Option::is_none")]
    pub nick_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FanControlEntry {
    #[serde(rename = "Calibration", default)]
    pub calibration: Vec<[f64; 2]>,
    #[serde(rename = "Enable", default)]
    pub enable: bool,
    #[serde(rename = "ForceApply", default)]
    pub force_apply: bool,
    #[serde(rename = "Identifier", default)]
    pub identifier: String,
    #[serde(rename = "IsHidden", default)]
    pub is_hidden: bool,
    #[serde(rename = "ManualControl", default)]
    pub manual_control: bool,
    #[serde(rename = "ManualControlValue", default)]
    pub manual_control_value: f64,
    #[serde(rename = "MinimumPercent", default)]
    pub minimum_percent: f64,
    #[serde(rename = "Name", default)]
    pub name: String,
    #[serde(rename = "NickName", default, skip_serializing_if = "Option::is_none")]
    pub nick_name: Option<String>,
    #[serde(rename = "PairedFanSensor", default)]
    pub paired_fan_sensor: Option<FanSensorConfig>,
    #[serde(rename = "SelectedCommandStepDown", default = "default_step")]
    pub selected_command_step_down: f64,
    #[serde(rename = "SelectedCommandStepUp", default = "default_step")]
    pub selected_command_step_up: f64,
    #[serde(rename = "SelectedFanCurve", default)]
    pub selected_fan_curve: Option<FanCurveConfig>,
    #[serde(rename = "SelectedOffset", default)]
    pub selected_offset: f64,
    #[serde(rename = "SelectedStart", default)]
    pub selected_start: f64,
    #[serde(rename = "SelectedStop", default)]
    pub selected_stop: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FanControlMain {
    #[serde(rename = "Controls", default)]
    pub controls: Vec<FanControlEntry>,
    #[serde(rename = "CustomSensors", default)]
    pub custom_sensors: Vec<CustomSensorConfig>,
    #[serde(rename = "Fahrenheit", default)]
    pub fahrenheit: bool,
    #[serde(rename = "FanCurves", default)]
    pub fan_curves: Vec<FanCurveConfig>,
    #[serde(rename = "FanSensors", default)]
    pub fan_sensors: Vec<FanSensorConfig>,
    #[serde(rename = "HideCalibration", default)]
    pub hide_calibration: bool,
    #[serde(rename = "HideFanSpeedCards", default)]
    pub hide_fan_speed_cards: bool,
    #[serde(rename = "ShowHiddenCards", default)]
    pub show_hidden_cards: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FanControlFile {
    #[serde(rename = "__VERSION__", default = "default_version")]
    pub version: String,
    #[serde(rename = "Main", default)]
    pub main: FanControlMain,
    #[serde(rename = "MasterEnabled", default = "default_true")]
    pub master_enabled: bool,
}

impl Default for FanControlFile {
    fn default() -> Self {
        Self {
            version: default_version(),
            main: FanControlMain::default(),
            master_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlLive {
    pub identifier: String,
    pub target_percent: Option<f64>,
    pub applied_percent: Option<f64>,
    pub rpm: Option<f64>,
    pub temp: Option<f64>,
    pub active_curve_name: Option<String>,
    pub calibrating: bool,
    pub calibration_progress: Option<f64>,
    pub software_active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FanSensorLive {
    pub identifier: String,
    pub rpm: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurveLive {
    pub name: String,
    pub temp: Option<f64>,
    pub accepted_temp: Option<f64>,
    pub output_percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomSensorLive {
    pub identifier: String,
    pub name: String,
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FansLiveSnapshot {
    pub config: FanControlFile,
    pub master_enabled: bool,
    pub connected: bool,
    pub elevated: bool,
    pub motherboard_detected: bool,
    pub ring0_open: bool,
    pub driver_status: Option<String>,
    pub controls: Vec<ControlLive>,
    pub fan_sensors: Vec<FanSensorLive>,
    pub curves: Vec<CurveLive>,
    pub custom_sensors: Vec<CustomSensorLive>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct CurveRuntime {
    accepted_temp: Option<f64>,
    pending_dir: i8,
    pending_since: Option<Instant>,
}

#[derive(Debug, Clone)]
struct ControlRuntime {
    applied: Option<f64>,
    running: bool,
    software_active: bool,
}

impl Default for ControlRuntime {
    fn default() -> Self {
        Self {
            applied: None,
            running: true,
            software_active: false,
        }
    }
}

#[derive(Debug, Clone)]
struct CalibrationTask {
    identifier: String,
    step_idx: usize,
    step_started: Instant,
    results: Vec<[f64; 2]>,
}

pub struct FansState {
    pub config: Mutex<FanControlFile>,
    pub live: Mutex<FansLiveSnapshot>,
    custom_buffers: Mutex<HashMap<String, VecDeque<(Instant, f64)>>>,
    curve_rt: Mutex<HashMap<String, CurveRuntime>>,
    control_rt: Mutex<HashMap<String, ControlRuntime>>,
    calibration: Mutex<Option<CalibrationTask>>,
}

pub fn config_path(root: &Path) -> PathBuf {
    root.join(FANS_FILE)
}

pub fn load_file(root: &Path) -> FanControlFile {
    let path = config_path(root);
    let Ok(bytes) = std::fs::read(&path) else {
        return FanControlFile::default();
    };
    let mut cfg: FanControlFile = serde_json::from_slice(&bytes).unwrap_or_default();
    normalize_config(&mut cfg);
    cfg
}

pub fn save_file(root: &Path, cfg: &FanControlFile) -> Result<(), String> {
    if let Some(parent) = config_path(root).parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(config_path(root), json).map_err(|e| e.to_string())
}

pub fn new_state(root: &Path) -> FansState {
    let cfg = load_file(root);
    let live = FansLiveSnapshot {
        master_enabled: cfg.master_enabled,
        config: cfg.clone(),
        connected: false,
        elevated: hwmon::is_process_elevated(),
        motherboard_detected: false,
        ring0_open: false,
        driver_status: None,
        controls: Vec::new(),
        fan_sensors: Vec::new(),
        curves: Vec::new(),
        custom_sensors: Vec::new(),
        last_error: None,
    };
    FansState {
        config: Mutex::new(cfg),
        live: Mutex::new(live),
        custom_buffers: Mutex::new(HashMap::new()),
        curve_rt: Mutex::new(HashMap::new()),
        control_rt: Mutex::new(HashMap::new()),
        calibration: Mutex::new(None),
    }
}

pub fn normalize_config(cfg: &mut FanControlFile) {
    let mut seen_curves: HashSet<String> = cfg
        .main
        .fan_curves
        .iter()
        .map(|c| c.name.to_ascii_lowercase())
        .collect();

    for ctrl in &mut cfg.main.controls {
        ctrl.manual_control_value = ctrl.manual_control_value.clamp(0.0, 100.0);
        ctrl.minimum_percent = ctrl.minimum_percent.clamp(0.0, 100.0);
        ctrl.selected_start = ctrl.selected_start.clamp(0.0, 100.0);
        ctrl.selected_stop = ctrl.selected_stop.clamp(0.0, 100.0);
        ctrl.selected_command_step_up = ctrl.selected_command_step_up.clamp(0.5, 100.0);
        ctrl.selected_command_step_down = ctrl.selected_command_step_down.clamp(0.5, 100.0);
        if let Some(ref embedded) = ctrl.selected_fan_curve {
            let key = embedded.name.to_ascii_lowercase();
            if !embedded.name.trim().is_empty() && !seen_curves.contains(&key) {
                seen_curves.insert(key);
                cfg.main.fan_curves.push(embedded.clone());
            }
        }
    }

    // Sync embedded curve snapshots on controls with main.fan_curves
    let by_name: HashMap<String, FanCurveConfig> = cfg
        .main
        .fan_curves
        .iter()
        .map(|c| (c.name.to_ascii_lowercase(), c.clone()))
        .collect();
    for ctrl in &mut cfg.main.controls {
        if let Some(ref embedded) = ctrl.selected_fan_curve {
            if let Some(master) = by_name.get(&embedded.name.to_ascii_lowercase()) {
                ctrl.selected_fan_curve = Some(master.clone());
            }
        }
    }
}

pub fn sync_hardware_into_config(cfg: &mut FanControlFile, snap: &HwMonSnapshot) -> bool {
    let mut changed = false;
    let existing_controls: HashSet<String> = cfg
        .main
        .controls
        .iter()
        .filter_map(|c| {
            hwmon::resolve_sensor_id_in(snap, &c.identifier)
                .map(|s| s.id.to_ascii_lowercase())
                .or_else(|| Some(c.identifier.to_ascii_lowercase()))
        })
        .collect();
    let existing_fans: HashSet<String> = cfg
        .main
        .fan_sensors
        .iter()
        .filter_map(|f| {
            hwmon::resolve_sensor_id_in(snap, &f.identifier)
                .map(|s| s.id.to_ascii_lowercase())
                .or_else(|| Some(f.identifier.to_ascii_lowercase()))
        })
        .collect();

    // Collect fan sensors by hardware_id + index for auto-pairing
    let mut fan_by_key: HashMap<(String, i32), FanSensorConfig> = HashMap::new();
    for hw in &snap.hardware {
        for s in &hw.sensors {
            if s.sensor_type == "Fan" {
                let fs = FanSensorConfig {
                    identifier: s.id.clone(),
                    is_hidden: s.default_hidden,
                    name: s.name.clone(),
                    nick_name: Some(s.name.clone()),
                };
                fan_by_key.insert((hw.id.clone(), s.index), fs.clone());
                if !existing_fans.contains(&s.id.to_ascii_lowercase()) {
                    cfg.main.fan_sensors.push(fs);
                    changed = true;
                }
            }
        }
    }

    for hw in &snap.hardware {
        for s in &hw.sensors {
            if s.sensor_type == "Control" || s.has_control {
                let id = s.control_id.as_deref().unwrap_or(&s.id);
                if existing_controls.contains(&id.to_ascii_lowercase())
                    || existing_controls.contains(&s.id.to_ascii_lowercase())
                {
                    continue;
                }
                let paired = fan_by_key.get(&(hw.id.clone(), s.index)).cloned();
                let display = if hw.hardware_type.starts_with("Gpu") {
                    format!("{} - {}", s.name, hw.name)
                } else {
                    s.name.clone()
                };
                cfg.main.controls.push(FanControlEntry {
                    calibration: Vec::new(),
                    enable: false,
                    force_apply: false,
                    identifier: id.to_string(),
                    is_hidden: s.default_hidden,
                    manual_control: false,
                    manual_control_value: 50.0,
                    minimum_percent: 0.0,
                    name: display.clone(),
                    nick_name: Some(display),
                    paired_fan_sensor: paired,
                    selected_command_step_down: 8.0,
                    selected_command_step_up: 8.0,
                    selected_fan_curve: None,
                    selected_offset: 0.0,
                    selected_start: 0.0,
                    selected_stop: 0.0,
                });
                changed = true;
            }
        }
    }
    changed
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        let mut last_tick = Instant::now();
        let mut was_enabled = false;
        let mut synced_once = false;

        loop {
            thread::sleep(Duration::from_millis(1000));
            let enabled = crate::core::catalog::enabled(&app, "fans");
            if !enabled {
                if was_enabled {
                    reset_all_runtime(&app);
                    was_enabled = false;
                }
                last_tick = Instant::now();
                continue;
            }
            was_enabled = true;

            let now = Instant::now();
            let dt_secs = now.duration_since(last_tick).as_secs_f64().clamp(0.2, 5.0);
            last_tick = now;

            let snap = hwmon::read_snapshot(&app);
            if snap.connected && !synced_once && !snap.hardware.is_empty() {
                synced_once = true;
                let state = app.state::<FansState>();
                let mut cfg = guard(&state.config);
                if cfg.main.controls.is_empty() && cfg.main.fan_sensors.is_empty() {
                    if sync_hardware_into_config(&mut cfg, &snap) {
                        if let Some(app_state) = app.try_state::<AppState>() {
                            let _ = save_file(&app_state.root, &cfg);
                        }
                    }
                }
            }

            tick_fans(&app, &snap, now, dt_secs);
        }
    });
}

fn reset_all_runtime(app: &AppHandle) {
    hwmon::reset_all_controls(app);
    if let Some(state) = app.try_state::<FansState>() {
        for rt in guard(&state.control_rt).values_mut() {
            rt.software_active = false;
            rt.applied = None;
        }
        *guard(&state.calibration) = None;
    }
}

fn tick_fans(app: &AppHandle, snap: &HwMonSnapshot, now: Instant, dt_secs: f64) {
    let Some(state) = app.try_state::<FansState>() else {
        return;
    };

    let mut cfg = guard(&state.config).clone();
    normalize_config(&mut cfg);

    // 1. Evaluate custom sensors (Time Average / Mix)
    let mut custom_vals: HashMap<String, f64> = HashMap::new();
    let mut custom_live = Vec::with_capacity(cfg.main.custom_sensors.len());
    {
        let mut buffers = guard(&state.custom_buffers);
        for cs in &cfg.main.custom_sensors {
            let val = eval_custom_sensor(cs, snap, &mut buffers, now);
            if let Some(v) = val {
                if !cs.identifier.is_empty() {
                    custom_vals.insert(cs.identifier.to_ascii_lowercase(), v);
                }
                if !cs.name.is_empty() {
                    custom_vals.insert(cs.name.to_ascii_lowercase(), v);
                }
            }
            custom_live.push(CustomSensorLive {
                identifier: cs.identifier.clone(),
                name: cs.name.clone(),
                value: val,
            });
        }
    }

    // 2. Evaluate all named curves with hysteresis + response time
    let mut curve_outputs: HashMap<String, (Option<f64>, Option<f64>)> = HashMap::new();
    let mut curve_live = Vec::with_capacity(cfg.main.fan_curves.len());
    {
        let mut rt_map = guard(&state.curve_rt);
        for curve in &cfg.main.fan_curves {
            let raw_temp = curve
                .selected_temp_source
                .as_ref()
                .and_then(|src| resolve_temp_source(src, snap, &custom_vals));
            let rt = rt_map.entry(curve.name.to_ascii_lowercase()).or_default();
            let accepted = update_curve_hysteresis(rt, curve, raw_temp, now);
            let output = accepted.map(|t| eval_curve_points(curve, t));
            curve_outputs.insert(curve.name.to_ascii_lowercase(), (accepted, output));
            curve_live.push(CurveLive {
                name: curve.name.clone(),
                temp: raw_temp,
                accepted_temp: accepted,
                output_percent: output,
            });
        }
    }

    // 3. Check active calibration step if any
    let mut active_cal_id: Option<String> = None;
    let mut active_cal_pct: Option<f64> = None;
    let mut active_cal_progress: Option<f64> = None;
    let mut finished_cal: Option<(String, Vec<[f64; 2]>)> = None;

    {
        let mut cal_guard = guard(&state.calibration);
        if let Some(ref mut task) = *cal_guard {
            active_cal_id = Some(task.identifier.clone());
            let total = CALIBRATION_STEPS.len();
            if task.step_idx < total {
                let pct = CALIBRATION_STEPS[task.step_idx];
                active_cal_pct = Some(pct);
                active_cal_progress = Some((task.step_idx as f64 / total as f64) * 100.0);
                if now.duration_since(task.step_started) >= Duration::from_millis(2200) {
                    let rpm = cfg
                        .main
                        .controls
                        .iter()
                        .find(|c| c.identifier.eq_ignore_ascii_case(&task.identifier))
                        .and_then(|c| c.paired_fan_sensor.as_ref())
                        .and_then(|fs| hwmon::resolve_sensor_id_in(snap, &fs.identifier))
                        .and_then(|s| s.value)
                        .unwrap_or(0.0)
                        .round();
                    task.results.push([pct, rpm]);
                    task.step_idx += 1;
                    task.step_started = now;
                    if task.step_idx >= total {
                        finished_cal = Some((task.identifier.clone(), task.results.clone()));
                    }
                }
            }
        }
        if finished_cal.is_some() {
            *cal_guard = None;
        }
    }

    if let Some((cal_id, results)) = finished_cal {
        let mut cfg_write = guard(&state.config);
        if let Some(ctrl) = cfg_write
            .main
            .controls
            .iter_mut()
            .find(|c| c.identifier.eq_ignore_ascii_case(&cal_id))
        {
            ctrl.calibration = results;
        }
        if let Some(app_state) = app.try_state::<AppState>() {
            let _ = save_file(&app_state.root, &cfg_write);
        }
        cfg = cfg_write.clone();
        active_cal_id = None;
        active_cal_pct = None;
        active_cal_progress = None;
    }

    // 4. Evaluate controls & send commands to hwmon
    let mut control_live = Vec::with_capacity(cfg.main.controls.len());
    let mut last_error: Option<String> = snap.error.clone();
    let can_write = snap.connected && (snap.elevated || snap.ring0_open);

    {
        let mut ctrl_rt = guard(&state.control_rt);
        for ctrl in &cfg.main.controls {
            let rt = ctrl_rt
                .entry(ctrl.identifier.to_ascii_lowercase())
                .or_default();

            let rpm = ctrl
                .paired_fan_sensor
                .as_ref()
                .and_then(|fs| hwmon::resolve_sensor_id_in(snap, &fs.identifier))
                .and_then(|s| s.value);

            let hw_ctrl_value = hwmon::resolve_sensor_id_in(snap, &ctrl.identifier).and_then(|s| s.value);

            let is_calibrating = active_cal_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(&ctrl.identifier));

            let active_curve_name = ctrl.selected_fan_curve.as_ref().map(|c| c.name.clone());
            let (curve_temp, curve_pct) = if let Some(ref name) = active_curve_name {
                curve_outputs
                    .get(&name.to_ascii_lowercase())
                    .copied()
                    .unwrap_or((None, None))
            } else {
                (None, None)
            };

            if is_calibrating {
                if let Some(cal_pct) = active_cal_pct {
                    if snap.connected {
                        if let Err(err) = hwmon::set_control(app, &ctrl.identifier, cal_pct) {
                            last_error = Some(err);
                        } else {
                            rt.applied = Some(cal_pct);
                            rt.software_active = true;
                        }
                    }
                    control_live.push(ControlLive {
                        identifier: ctrl.identifier.clone(),
                        target_percent: Some(cal_pct),
                        applied_percent: Some(cal_pct),
                        rpm,
                        temp: curve_temp,
                        active_curve_name,
                        calibrating: true,
                        calibration_progress: active_cal_progress,
                        software_active: rt.software_active,
                    });
                    continue;
                }
            }

            if !cfg.master_enabled || !ctrl.enable {
                if rt.software_active && snap.connected {
                    let _ = hwmon::reset_control(app, &ctrl.identifier);
                    rt.software_active = false;
                    rt.applied = None;
                }
                control_live.push(ControlLive {
                    identifier: ctrl.identifier.clone(),
                    target_percent: None,
                    applied_percent: hw_ctrl_value,
                    rpm,
                    temp: curve_temp,
                    active_curve_name,
                    calibrating: false,
                    calibration_progress: None,
                    software_active: false,
                });
                continue;
            }

            let raw_target = if ctrl.manual_control {
                Some(ctrl.manual_control_value.clamp(0.0, 100.0))
            } else {
                curve_pct.map(|p| (p + ctrl.selected_offset).clamp(0.0, 100.0))
            };

            let Some(raw) = raw_target else {
                if rt.software_active && snap.connected {
                    let _ = hwmon::reset_control(app, &ctrl.identifier);
                    rt.software_active = false;
                    rt.applied = None;
                }
                control_live.push(ControlLive {
                    identifier: ctrl.identifier.clone(),
                    target_percent: None,
                    applied_percent: hw_ctrl_value,
                    rpm,
                    temp: curve_temp,
                    active_curve_name,
                    calibrating: false,
                    calibration_progress: None,
                    software_active: false,
                });
                continue;
            };

            let target = apply_start_stop_and_min(rt, ctrl, raw);
            let next_applied = if ctrl.manual_control {
                target
            } else {
                apply_step_limit(rt.applied, target, ctrl, dt_secs)
            };
            rt.applied = Some(next_applied);

            if snap.connected {
                if let Err(err) = hwmon::set_control(app, &ctrl.identifier, next_applied) {
                    last_error = Some(err);
                } else {
                    rt.software_active = true;
                }
            }
            if ctrl.identifier.starts_with("/lpc/") && snap.connected {
                if !can_write {
                    last_error = Some(
                        "Для PWM-управления материнской платой требуются права администратора"
                            .into(),
                    );
                } else if !snap.ring0_open || !snap.motherboard_detected {
                    let extra = snap
                        .driver_status
                        .as_deref()
                        .map(|s| format!(" ({s})"))
                        .unwrap_or_default();
                    last_error = Some(format!(
                        "Драйвер платы (Ring0/SuperIO) не открыт{extra}. Нажмите «Перезапустить драйвер»."
                    ));
                }
            }

            control_live.push(ControlLive {
                identifier: ctrl.identifier.clone(),
                target_percent: Some((target * 10.0).round() / 10.0),
                applied_percent: Some((next_applied * 10.0).round() / 10.0),
                rpm,
                temp: curve_temp,
                active_curve_name,
                calibrating: false,
                calibration_progress: None,
                software_active: rt.software_active,
            });
        }
    }

    // 5. Read all FanSensors RPM
    let fan_sensors = cfg
        .main
        .fan_sensors
        .iter()
        .map(|fs| {
            let rpm = hwmon::resolve_sensor_id_in(snap, &fs.identifier).and_then(|s| s.value);
            FanSensorLive {
                identifier: fs.identifier.clone(),
                rpm,
            }
        })
        .collect();

    let live = FansLiveSnapshot {
        master_enabled: cfg.master_enabled,
        config: cfg,
        connected: snap.connected,
        elevated: snap.elevated,
        motherboard_detected: snap.motherboard_detected,
        ring0_open: snap.ring0_open,
        driver_status: snap.driver_status.clone(),
        controls: control_live,
        fan_sensors,
        curves: curve_live,
        custom_sensors: custom_live,
        last_error,
    };

    *guard(&state.live) = live.clone();
    let _ = app.emit("fans-tick", live);
}

fn eval_custom_sensor(
    cs: &CustomSensorConfig,
    snap: &HwMonSnapshot,
    buffers: &mut HashMap<String, VecDeque<(Instant, f64)>>,
    now: Instant,
) -> Option<f64> {
    if cs.identifier.starts_with("Time/") || cs.selected_time.is_some() {
        let src = cs.selected_temp_source.as_ref()?;
        let val = hwmon::resolve_sensor_id_in(snap, &src.identifier).and_then(|s| s.value)?;
        let window_secs = cs.selected_time.unwrap_or(10).clamp(1, 120) as u64;
        let key = if !cs.identifier.is_empty() {
            cs.identifier.to_ascii_lowercase()
        } else {
            cs.name.to_ascii_lowercase()
        };
        let buf = buffers.entry(key).or_default();
        buf.push_back((now, val));
        let cutoff = Duration::from_secs(window_secs);
        while let Some((t, _)) = buf.front() {
            if now.duration_since(*t) > cutoff && buf.len() > 1 {
                buf.pop_front();
            } else {
                break;
            }
        }
        let sum: f64 = buf.iter().map(|(_, v)| *v).sum();
        return Some((sum / buf.len() as f64 * 10.0).round() / 10.0);
    }

    // Mix sensor (Max / Average)
    if !cs.selected_temp_sources.is_empty() {
        let vals: Vec<f64> = cs
            .selected_temp_sources
            .iter()
            .filter_map(|src| hwmon::resolve_sensor_id_in(snap, &src.identifier).and_then(|s| s.value))
            .collect();
        if vals.is_empty() {
            return None;
        }
        if cs.mix_function.as_deref() == Some("Average") {
            let sum: f64 = vals.iter().sum();
            return Some((sum / vals.len() as f64 * 10.0).round() / 10.0);
        }
        return vals.into_iter().reduce(f64::max);
    }

    cs.selected_temp_source
        .as_ref()
        .and_then(|src| hwmon::resolve_sensor_id_in(snap, &src.identifier).and_then(|s| s.value))
}

fn resolve_temp_source(
    src: &TempSourceRef,
    snap: &HwMonSnapshot,
    custom_vals: &HashMap<String, f64>,
) -> Option<f64> {
    if !src.identifier.is_empty() {
        if let Some(&v) = custom_vals.get(&src.identifier.to_ascii_lowercase()) {
            return Some(v);
        }
    }
    if !src.name.is_empty() && src.identifier.starts_with("Time/") {
        if let Some(&v) = custom_vals.get(&src.name.to_ascii_lowercase()) {
            return Some(v);
        }
    }
    if let Some(val) = hwmon::resolve_sensor_id_in(snap, &src.identifier).and_then(|s| s.value) {
        return Some(val);
    }
    src.selected_temp_source
        .as_ref()
        .and_then(|inner| resolve_temp_source(inner, snap, custom_vals))
}

fn update_curve_hysteresis(
    rt: &mut CurveRuntime,
    curve: &FanCurveConfig,
    raw_temp: Option<f64>,
    now: Instant,
) -> Option<f64> {
    let raw = raw_temp?;
    let Some(accepted) = rt.accepted_temp else {
        rt.accepted_temp = Some(raw);
        rt.pending_dir = 0;
        rt.pending_since = None;
        return Some(raw);
    };

    let h = &curve.hysteresis_config;
    if h.ignore_hysteresis_at_limits
        && (raw <= curve.minimum_temperature || raw >= curve.maximum_temperature)
    {
        rt.accepted_temp = Some(raw);
        rt.pending_dir = 0;
        rt.pending_since = None;
        return Some(raw);
    }

    let delta = raw - accepted;
    if delta >= h.hysteresis_value_up.max(0.0) {
        if rt.pending_dir != 1 {
            rt.pending_dir = 1;
            rt.pending_since = Some(now);
        }
        let waited = rt
            .pending_since
            .map(|t| now.duration_since(t).as_secs_f64())
            .unwrap_or(0.0);
        if waited >= h.response_time_up.max(0.0) {
            rt.accepted_temp = Some(raw);
            rt.pending_dir = 0;
            rt.pending_since = None;
        }
    } else if delta <= -h.hysteresis_value_down.max(0.0) {
        if rt.pending_dir != -1 {
            rt.pending_dir = -1;
            rt.pending_since = Some(now);
        }
        let waited = rt
            .pending_since
            .map(|t| now.duration_since(t).as_secs_f64())
            .unwrap_or(0.0);
        if waited >= h.response_time_down.max(0.0) {
            rt.accepted_temp = Some(raw);
            rt.pending_dir = 0;
            rt.pending_since = None;
        }
    } else {
        rt.pending_dir = 0;
        rt.pending_since = None;
    }

    rt.accepted_temp
}

pub fn parse_curve_points(points: &[String]) -> Vec<(f64, f64)> {
    let mut parsed: Vec<(f64, f64)> = points
        .iter()
        .filter_map(|row| {
            let (t_str, p_str) = row.split_once(',')?;
            let t = t_str.trim().parse::<f64>().ok()?;
            let p = p_str.trim().parse::<f64>().ok()?;
            if t.is_finite() && p.is_finite() {
                Some((t, p.clamp(0.0, 100.0)))
            } else {
                None
            }
        })
        .collect();
    parsed.sort_by(|a, b| a.0.total_cmp(&b.0));
    parsed
}

pub fn eval_curve_points(curve: &FanCurveConfig, temp: f64) -> f64 {
    let pts = parse_curve_points(&curve.points);
    let raw = if !pts.is_empty() {
        if temp <= pts[0].0 {
            pts[0].1
        } else if temp >= pts[pts.len() - 1].0 {
            pts[pts.len() - 1].1
        } else {
            let mut result = pts[0].1;
            for pair in pts.windows(2) {
                let (t0, p0) = pair[0];
                let (t1, p1) = pair[1];
                if temp >= t0 && temp <= t1 {
                    if curve.command_mode == 1 {
                        result = p0;
                    } else {
                        let span = (t1 - t0).max(0.0001);
                        let frac = ((temp - t0) / span).clamp(0.0, 1.0);
                        result = p0 + (p1 - p0) * frac;
                    }
                    break;
                }
            }
            result
        }
    } else {
        let min_spd = curve.minimum_fan_speed.unwrap_or(0.0).clamp(0.0, 100.0);
        let max_spd = curve.maximum_fan_speed.unwrap_or(100.0).clamp(0.0, 100.0);
        let span = (curve.maximum_temperature - curve.minimum_temperature).max(0.0001);
        let frac = ((temp - curve.minimum_temperature) / span).clamp(0.0, 1.0);
        min_spd + (max_spd - min_spd) * frac
    };

    let cap = curve.maximum_command.unwrap_or(100.0).clamp(0.0, 100.0);
    (raw.clamp(0.0, cap) * 10.0).round() / 10.0
}

fn apply_start_stop_and_min(rt: &mut ControlRuntime, ctrl: &FanControlEntry, raw: f64) -> f64 {
    if ctrl.selected_start > 0.0 || ctrl.selected_stop > 0.0 {
        if rt.running {
            if raw <= ctrl.selected_stop {
                rt.running = false;
                return 0.0;
            }
        } else if raw >= ctrl.selected_start {
            rt.running = true;
        } else {
            return 0.0;
        }
    } else {
        rt.running = true;
    }
    raw.max(ctrl.minimum_percent).clamp(0.0, 100.0)
}

fn apply_step_limit(
    current: Option<f64>,
    target: f64,
    ctrl: &FanControlEntry,
    dt_secs: f64,
) -> f64 {
    let Some(cur) = current else {
        return target;
    };
    let diff = target - cur;
    if diff > 0.0 {
        let max_up = (ctrl.selected_command_step_up.max(0.5)) * dt_secs;
        (cur + diff.min(max_up)).clamp(0.0, 100.0)
    } else if diff < 0.0 {
        let max_down = (ctrl.selected_command_step_down.max(0.5)) * dt_secs;
        (cur + diff.max(-max_down)).clamp(0.0, 100.0)
    } else {
        target
    }
}

fn require_fans(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    crate::core::catalog::require(&state, "fans")
}

#[tauri::command]
pub fn fans_snapshot(app: AppHandle) -> Result<FansLiveSnapshot, String> {
    require_fans(&app)?;
    let state = app.state::<FansState>();
    let live = guard(&state.live).clone();
    Ok(live)
}

#[tauri::command]
pub fn fans_save_config(app: AppHandle, mut config: FanControlFile) -> Result<FansLiveSnapshot, String> {
    require_fans(&app)?;
    normalize_config(&mut config);
    let state = app.state::<FansState>();
    *guard(&state.config) = config.clone();
    if let Some(app_state) = app.try_state::<AppState>() {
        save_file(&app_state.root, &config)?;
    }
    let snap = hwmon::read_snapshot(&app);
    tick_fans(&app, &snap, Instant::now(), 1.0);
    let live = guard(&state.live).clone();
    Ok(live)
}

#[tauri::command]
pub fn fans_set_master(app: AppHandle, enabled: bool) -> Result<FansLiveSnapshot, String> {
    require_fans(&app)?;
    let state = app.state::<FansState>();
    let mut cfg = guard(&state.config);
    cfg.master_enabled = enabled;
    if let Some(app_state) = app.try_state::<AppState>() {
        save_file(&app_state.root, &cfg)?;
    }
    drop(cfg);
    if !enabled {
        reset_all_runtime(&app);
    }
    let snap = hwmon::read_snapshot(&app);
    tick_fans(&app, &snap, Instant::now(), 1.0);
    let live = guard(&state.live).clone();
    Ok(live)
}

#[tauri::command]
pub fn fans_sync_hardware(app: AppHandle) -> Result<FansLiveSnapshot, String> {
    require_fans(&app)?;
    let snap = hwmon::read_snapshot(&app);
    let state = app.state::<FansState>();
    {
        let mut cfg = guard(&state.config);
        sync_hardware_into_config(&mut cfg, &snap);
        normalize_config(&mut cfg);
        if let Some(app_state) = app.try_state::<AppState>() {
            save_file(&app_state.root, &cfg)?;
        }
    }
    tick_fans(&app, &snap, Instant::now(), 1.0);
    let live = guard(&state.live).clone();
    Ok(live)
}

#[tauri::command]
pub fn fans_calibrate_start(app: AppHandle, identifier: String) -> Result<(), String> {
    require_fans(&app)?;
    let state = app.state::<FansState>();
    let mut cal = guard(&state.calibration);
    *cal = Some(CalibrationTask {
        identifier,
        step_idx: 0,
        step_started: Instant::now(),
        results: Vec::new(),
    });
    debug::note("info", "запущена калибровка вентилятора");
    Ok(())
}

#[tauri::command]
pub fn fans_calibrate_cancel(app: AppHandle) -> Result<(), String> {
    require_fans(&app)?;
    let state = app.state::<FansState>();
    *guard(&state.calibration) = None;
    Ok(())
}

#[tauri::command]
pub fn fans_import_json(app: AppHandle, raw_json: String) -> Result<FansLiveSnapshot, String> {
    require_fans(&app)?;
    if raw_json.len() > MAX_IMPORT_BYTES {
        return Err("Файл конфигурации слишком большой".into());
    }
    let mut imported: FanControlFile = serde_json::from_str(&raw_json)
        .map_err(|e| format!("Некорректный JSON FanControl: {e}"))?;
    imported.master_enabled = true;
    normalize_config(&mut imported);

    let state = app.state::<FansState>();
    *guard(&state.config) = imported.clone();
    guard(&state.curve_rt).clear();
    guard(&state.control_rt).clear();
    guard(&state.custom_buffers).clear();

    if let Some(app_state) = app.try_state::<AppState>() {
        save_file(&app_state.root, &imported)?;
    }
    let snap = hwmon::read_snapshot(&app);
    tick_fans(&app, &snap, Instant::now(), 1.0);
    let live = guard(&state.live).clone();
    Ok(live)
}

#[tauri::command]
pub async fn fans_import_dialog(app: AppHandle) -> Result<Option<FansLiveSnapshot>, String> {
    require_fans(&app)?;
    crate::shell::off_ui(move || {
        let path = open_json_dialog()?;
        let Some(path) = path else {
            return Ok(None);
        };
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| format!("Не удалось прочитать файл: {e}"))?;
        fans_import_json(app, raw).map(Some)
    })
    .await?
}

#[tauri::command]
pub async fn fans_export_dialog(app: AppHandle) -> Result<bool, String> {
    require_fans(&app)?;
    let json = {
        let state = app.state::<FansState>();
        let cfg = guard(&state.config).clone();
        serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?
    };
    crate::shell::off_ui(move || save_json_dialog(&json)).await?
}

fn open_json_dialog() -> Result<Option<String>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH,
    };

    const ERROR_CANCELLED_HRESULT: i32 = 0x8007_04C7u32 as i32;
    let (tx, rx) = std::sync::mpsc::channel();
    thread::Builder::new()
        .name("lumen-fans-import".into())
        .spawn(move || {
            let res = unsafe {
                let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let inner = (|| -> Result<Option<String>, String> {
                    let dialog: IFileOpenDialog =
                        CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)
                            .map_err(|e| format!("Диалог открытия файла: {e}"))?;
                    let opts = dialog.GetOptions().map_err(|e| e.to_string())?;
                    dialog
                        .SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)
                        .map_err(|e| e.to_string())?;
                    let ext: Vec<u16> = "json\0".encode_utf16().collect();
                    let _ = dialog.SetDefaultExtension(PCWSTR(ext.as_ptr()));
                    match dialog.Show(None) {
                        Ok(()) => {}
                        Err(err) if err.code().0 == ERROR_CANCELLED_HRESULT => return Ok(None),
                        Err(err) => return Err(format!("Ошибка выбора файла: {err}")),
                    }
                    let item = dialog.GetResult().map_err(|e| e.to_string())?;
                    let raw_ptr = item
                        .GetDisplayName(SIGDN_FILESYSPATH)
                        .map_err(|e| e.to_string())?;
                    let chosen = raw_ptr.to_string().map_err(|e| e.to_string());
                    CoTaskMemFree(Some(raw_ptr.0 as *const std::ffi::c_void));
                    chosen.map(Some)
                })();
                if com.is_ok() {
                    CoUninitialize();
                }
                inner
            };
            let _ = tx.send(res);
        })
        .map_err(|e| e.to_string())?;
    rx.recv()
        .map_err(|_| "Диалог не ответил".to_string())?
}

fn save_json_dialog(content: &str) -> Result<bool, String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileSaveDialog, IFileSaveDialog, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, SIGDN_FILESYSPATH,
    };

    const ERROR_CANCELLED_HRESULT: i32 = 0x8007_04C7u32 as i32;
    let (tx, rx) = std::sync::mpsc::channel();
    thread::Builder::new()
        .name("lumen-fans-export".into())
        .spawn(move || {
            let res = unsafe {
                let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let inner = (|| -> Result<Option<String>, String> {
                    let dialog: IFileSaveDialog =
                        CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL)
                            .map_err(|e| format!("Диалог сохранения: {e}"))?;
                    let opts = dialog.GetOptions().map_err(|e| e.to_string())?;
                    dialog
                        .SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)
                        .map_err(|e| e.to_string())?;
                    let ext: Vec<u16> = "json\0".encode_utf16().collect();
                    let _ = dialog.SetDefaultExtension(PCWSTR(ext.as_ptr()));
                    let name: Vec<u16> = "lumen-fans.json\0".encode_utf16().collect();
                    let _ = dialog.SetFileName(PCWSTR(name.as_ptr()));
                    match dialog.Show(None) {
                        Ok(()) => {}
                        Err(err) if err.code().0 == ERROR_CANCELLED_HRESULT => return Ok(None),
                        Err(err) => return Err(format!("Ошибка выбора файла: {err}")),
                    }
                    let item = dialog.GetResult().map_err(|e| e.to_string())?;
                    let raw_ptr = item
                        .GetDisplayName(SIGDN_FILESYSPATH)
                        .map_err(|e| e.to_string())?;
                    let chosen = raw_ptr.to_string().map_err(|e| e.to_string());
                    CoTaskMemFree(Some(raw_ptr.0 as *const std::ffi::c_void));
                    chosen.map(Some)
                })();
                if com.is_ok() {
                    CoUninitialize();
                }
                inner
            };
            let _ = tx.send(res);
        })
        .map_err(|e| e.to_string())?;
    let Some(path) = rx.recv().map_err(|_| "Диалог не ответил".to_string())?? else {
        return Ok(false);
    };
    std::fs::write(&path, content.as_bytes()).map_err(|e| format!("Ошибка записи: {e}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::{
        apply_start_stop_and_min, apply_step_limit, eval_curve_points, normalize_config,
        update_curve_hysteresis, ControlRuntime, CurveRuntime, FanControlEntry, FanControlFile,
        FanCurveConfig, HysteresisConfig,
    };
    use std::time::{Duration, Instant};

    #[test]
    fn parses_fancontrol_json_and_ignores_extra_fields() {
        let sample = r##"{
          "__VERSION__": "227",
          "Main": {
            "PrimaryColor": "#FF1C1C1C",
            "Controls": [
              {
                "Calibration": [[0, 804], [100, 1916]],
                "Enable": true,
                "Identifier": "/lpc/nct6687d/control/0",
                "Name": "CPU Fan",
                "NickName": "CPU Fan",
                "ManualControl": false,
                "ManualControlValue": 50,
                "MinimumPercent": 0,
                "SelectedCommandStepDown": 8,
                "SelectedCommandStepUp": 8,
                "SelectedFanCurve": {
                  "CommandMode": 0,
                  "HysteresisConfig": {
                    "HysteresisValueDown": 2,
                    "HysteresisValueUp": 2,
                    "IgnoreHysteresisAtLimits": true,
                    "ResponseTimeDown": 3,
                    "ResponseTimeUp": 3
                  },
                  "MaximumCommand": 80,
                  "MaximumTemperature": 90,
                  "MinimumTemperature": 45,
                  "Name": "CPU",
                  "Points": ["45,15", "90,80"],
                  "SelectedTempSource": {
                    "Identifier": "Time/Time Average",
                    "Name": "Time Average",
                    "SelectedTempSource": {
                      "Identifier": "/lpc/nct6687d/temperature/0",
                      "Name": "CPU"
                    },
                    "SelectedTime": 10
                  }
                }
              }
            ],
            "CustomSensors": [
              {
                "Identifier": "Time/Time Average",
                "Name": "Time Average",
                "SelectedTempSource": {
                  "Identifier": "/lpc/nct6687d/temperature/0",
                  "Name": "CPU"
                },
                "SelectedTime": 10
              }
            ],
            "FanCurves": [
              {
                "Name": "max",
                "MinimumTemperature": 35,
                "MaximumTemperature": 70,
                "MinimumFanSpeed": 99,
                "MaximumFanSpeed": 100
              }
            ],
            "FanSensors": []
          },
          "Sensors": { "SensorCount": 69 }
        }"##;

        let mut parsed: FanControlFile = serde_json::from_str(sample).unwrap();
        normalize_config(&mut parsed);
        assert_eq!(parsed.main.controls.len(), 1);
        assert_eq!(parsed.main.custom_sensors.len(), 1);
        // Embedded "CPU" curve was registered in main.fan_curves automatically
        assert_eq!(parsed.main.fan_curves.len(), 2);
        let max_curve = parsed
            .main
            .fan_curves
            .iter()
            .find(|c| c.name == "max")
            .unwrap();
        assert_eq!(eval_curve_points(max_curve, 52.5), 99.5);
    }

    #[test]
    fn evaluates_point_curve_linear_and_stepped() {
        let mut curve = FanCurveConfig {
            command_mode: 0,
            hysteresis_config: HysteresisConfig::default(),
            is_hidden: false,
            maximum_command: Some(80.0),
            maximum_temperature: 90.0,
            minimum_temperature: 45.0,
            minimum_fan_speed: None,
            maximum_fan_speed: None,
            name: "CPU".into(),
            points: vec!["45,20".into(), "75,50".into(), "90,90".into()],
            selected_temp_source: None,
        };
        assert_eq!(eval_curve_points(&curve, 40.0), 20.0);
        assert_eq!(eval_curve_points(&curve, 60.0), 35.0);
        // Capped by MaximumCommand = 80
        assert_eq!(eval_curve_points(&curve, 90.0), 80.0);

        curve.command_mode = 1;
        assert_eq!(eval_curve_points(&curve, 60.0), 20.0);
    }

    #[test]
    fn hysteresis_and_start_stop_work() {
        let curve = FanCurveConfig {
            command_mode: 0,
            hysteresis_config: HysteresisConfig {
                hysteresis_value_down: 2.0,
                hysteresis_value_up: 2.0,
                ignore_hysteresis_at_limits: true,
                response_time_down: 1.0,
                response_time_up: 1.0,
            },
            is_hidden: false,
            maximum_command: Some(100.0),
            maximum_temperature: 80.0,
            minimum_temperature: 30.0,
            minimum_fan_speed: None,
            maximum_fan_speed: None,
            name: "GPU".into(),
            points: vec!["45,30".into(), "80,80".into()],
            selected_temp_source: None,
        };
        let mut rt = CurveRuntime::default();
        let t0 = Instant::now();
        assert_eq!(update_curve_hysteresis(&mut rt, &curve, Some(50.0), t0), Some(50.0));
        // Inside hysteresis band (51 < 50 + 2)
        assert_eq!(
            update_curve_hysteresis(&mut rt, &curve, Some(51.0), t0 + Duration::from_secs(2)),
            Some(50.0)
        );
        // Above band (53 >= 50 + 2), held for 1.2s -> updates
        assert_eq!(
            update_curve_hysteresis(&mut rt, &curve, Some(53.0), t0 + Duration::from_secs(2)),
            Some(50.0)
        );
        assert_eq!(
            update_curve_hysteresis(&mut rt, &curve, Some(53.0), t0 + Duration::from_secs(4)),
            Some(53.0)
        );

        let mut ctrl_rt = ControlRuntime::default();
        let ctrl = FanControlEntry {
            calibration: vec![],
            enable: true,
            force_apply: false,
            identifier: "/lpc/nct6687d/control/7".into(),
            is_hidden: false,
            manual_control: false,
            manual_control_value: 0.0,
            minimum_percent: 20.0,
            name: "Bottom".into(),
            nick_name: None,
            paired_fan_sensor: None,
            selected_command_step_down: 5.0,
            selected_command_step_up: 10.0,
            selected_fan_curve: None,
            selected_offset: 0.0,
            selected_start: 35.0,
            selected_stop: 25.0,
        };
        assert_eq!(apply_start_stop_and_min(&mut ctrl_rt, &ctrl, 24.0), 0.0);
        assert!(!ctrl_rt.running);
        assert_eq!(apply_start_stop_and_min(&mut ctrl_rt, &ctrl, 30.0), 0.0);
        assert_eq!(apply_start_stop_and_min(&mut ctrl_rt, &ctrl, 36.0), 36.0);
        assert!(ctrl_rt.running);
        assert_eq!(apply_step_limit(Some(20.0), 50.0, &ctrl, 1.0), 30.0);
    }

    #[test]
    fn evaluates_aaaa_style_curves_and_custom_sensor_for_cpu_pump_and_gpu() {
        use super::{eval_custom_sensor, resolve_temp_source};
        use crate::features::system::hwmon::{HwNode, HwSensor};
        use std::collections::{HashMap, VecDeque};

        let sample = r##"{
          "__VERSION__": "227",
          "Main": {
            "Controls": [
              {
                "Enable": true,
                "Identifier": "/lpc/nct6687d/control/0",
                "Name": "CPU Fan",
                "PairedFanSensor": { "Identifier": "/lpc/nct6687d/fan/0", "Name": "CPU Fan" },
                "SelectedFanCurve": {
                  "Name": "CPU",
                  "Points": ["45,15", "90,80"],
                  "SelectedTempSource": {
                    "Identifier": "Time/Time Average",
                    "Name": "Time Average",
                    "SelectedTempSource": { "Identifier": "/lpc/nct6687d/temperature/0", "Name": "CPU" },
                    "SelectedTime": 10
                  }
                }
              },
              {
                "Enable": true,
                "Identifier": "/lpc/nct6687d/control/1",
                "Name": "Pump Fan",
                "PairedFanSensor": { "Identifier": "/lpc/nct6687d/fan/1", "Name": "Pump Fan" },
                "SelectedFanCurve": {
                  "Name": "PUMP",
                  "Points": ["45,15", "90,80"],
                  "SelectedTempSource": { "Identifier": "/lpc/nct6687d/temperature/0", "Name": "CPU" }
                }
              },
              {
                "Enable": true,
                "Identifier": "/lpc/nct6687d/control/7",
                "Name": "System Fan #6",
                "NickName": "bottom",
                "PairedFanSensor": { "Identifier": "/lpc/nct6687d/fan/7", "Name": "System Fan #6" },
                "SelectedFanCurve": {
                  "Name": "GPU",
                  "Points": ["45,30", "80,80"],
                  "SelectedTempSource": { "Identifier": "NVApiWrapper/0-AD103-A/sensor/0", "Name": "GPU" }
                }
              }
            ],
            "CustomSensors": [
              {
                "Identifier": "Time/Time Average",
                "Name": "Time Average",
                "SelectedTempSource": { "Identifier": "/lpc/nct6687d/temperature/0", "Name": "CPU" },
                "SelectedTime": 10
              }
            ],
            "FanCurves": [
              {
                "Name": "CPU",
                "Points": ["45,15", "90,80"],
                "SelectedTempSource": { "Identifier": "Time/Time Average", "Name": "Time Average" }
              },
              {
                "Name": "PUMP",
                "Points": ["45,15", "90,80"],
                "SelectedTempSource": { "Identifier": "/lpc/nct6687d/temperature/0", "Name": "CPU" }
              },
              {
                "Name": "GPU",
                "Points": ["45,30", "80,80"],
                "SelectedTempSource": { "Identifier": "NVApiWrapper/0-AD103-A/sensor/0", "Name": "GPU" }
              }
            ],
            "FanSensors": []
          }
        }"##;

        let mut cfg: FanControlFile = serde_json::from_str(sample).unwrap();
        normalize_config(&mut cfg);

        let snap = crate::features::system::hwmon::HwMonSnapshot {
            ts: 1,
            connected: true,
            elevated: true,
            helper_found: true,
            motherboard_detected: true,
            ring0_open: true,
            driver_status: None,
            error: None,
            hardware: vec![
                HwNode {
                    id: "/lpc/nct6687d".into(),
                    parent_id: Some("/motherboard".into()),
                    name: "Nuvoton NCT6687D".into(),
                    hardware_type: "SuperIO".into(),
                    sensors: vec![
                        HwSensor {
                            id: "/lpc/nct6687d/temperature/0".into(),
                            hardware_id: "/lpc/nct6687d".into(),
                            hardware_name: "Nuvoton NCT6687D".into(),
                            hardware_type: "SuperIO".into(),
                            name: "CPU".into(),
                            sensor_type: "Temperature".into(),
                            unit: "°C".into(),
                            index: 0,
                            default_hidden: false,
                            value: Some(45.0),
                            min: Some(45.0),
                            max: Some(45.0),
                            avg: Some(45.0),
                            sample_count: 1,
                            has_control: false,
                            control_id: None,
                            control_min: None,
                            control_max: None,
                            control_mode: None,
                            software_value: None,
                        },
                    ],
                },
                HwNode {
                    id: "/gpu-nvidia/0".into(),
                    parent_id: None,
                    name: "RTX 4080 SUPER".into(),
                    hardware_type: "GpuNvidia".into(),
                    sensors: vec![HwSensor {
                        id: "/gpu-nvidia/0/temperature/0".into(),
                        hardware_id: "/gpu-nvidia/0".into(),
                        hardware_name: "RTX 4080 SUPER".into(),
                        hardware_type: "GpuNvidia".into(),
                        name: "GPU Core".into(),
                        sensor_type: "Temperature".into(),
                        unit: "°C".into(),
                        index: 0,
                        default_hidden: false,
                        value: Some(35.0),
                        min: Some(35.0),
                        max: Some(35.0),
                        avg: Some(35.0),
                        sample_count: 1,
                        has_control: false,
                        control_id: None,
                        control_min: None,
                        control_max: None,
                        control_mode: None,
                        software_value: None,
                    }],
                },
            ],
        };

        let mut buffers: HashMap<String, VecDeque<(Instant, f64)>> = HashMap::new();
        let mut custom_vals = HashMap::new();
        let now = Instant::now();
        for cs in &cfg.main.custom_sensors {
            let v = eval_custom_sensor(cs, &snap, &mut buffers, now).unwrap();
            custom_vals.insert(cs.identifier.to_ascii_lowercase(), v);
        }
        for curve in &cfg.main.fan_curves {
            let t = resolve_temp_source(curve.selected_temp_source.as_ref().unwrap(), &snap, &custom_vals);
            assert!(t.is_some(), "curve {} failed to resolve temp", curve.name);
            let pct = eval_curve_points(curve, t.unwrap());
            if curve.name == "GPU" {
                assert_eq!(pct, 30.0);
            } else {
                assert_eq!(pct, 15.0);
            }
        }
    }
}
