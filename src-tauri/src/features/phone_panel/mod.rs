pub mod model;
pub mod power_watch;
pub mod screen;
pub mod server;
pub mod telemetry;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager};

use crate::core::state::{guard, AppState};
use crate::features::phone_companion;
use crate::shell::off_ui;

use self::model::{
    generate_panel_token, preset_gaming_hud, preset_pc_monitor, preset_portrait_desk,
    sanitize_config, PhonePanelClientInfo, PhonePanelConfig, PhonePanelStatus,
    DEFAULT_PHONE_PANEL_PORT,
};
use self::telemetry::PhonePanelTelemetry;

pub(crate) struct ActiveClient {
    pub id: String,
    pub ip: String,
    pub label: String,
    pub viewport: String,
    pub connected_at: Instant,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelNoticePayload {
    pub seq: u64,
    pub title: String,
    pub body: String,
    pub source: Option<String>,
    pub tone: String,
}

pub struct PhonePanelState {
    pub config: Mutex<PhonePanelConfig>,
    pub bound_port: Mutex<u16>,
    pub running: AtomicBool,
    pub config_rev: AtomicU64,
    pub next_client_seq: AtomicU64,
    pub notice_seq: AtomicU64,
    pub(crate) last_notice: Mutex<Option<PanelNoticePayload>>,
    pub(crate) clients: Mutex<HashMap<String, ActiveClient>>,
    pub(crate) power_epoch: AtomicU64,
    pub(crate) woken_in_epoch: Mutex<HashMap<String, u64>>,
    pub stop: AtomicBool,
}

impl PhonePanelState {
    pub fn bump_rev(&self) -> u64 {
        self.config_rev.fetch_add(1, Ordering::SeqCst) + 1
    }
}

pub fn new_state(root: &Path) -> PhonePanelState {
    let cfg = model::load(root);
    let port = cfg.port;
    PhonePanelState {
        config: Mutex::new(cfg),
        bound_port: Mutex::new(port),
        running: AtomicBool::new(false),
        config_rev: AtomicU64::new(1),
        next_client_seq: AtomicU64::new(1),
        notice_seq: AtomicU64::new(0),
        last_notice: Mutex::new(None),
        clients: Mutex::new(HashMap::new()),
        power_epoch: AtomicU64::new(1),
        woken_in_epoch: Mutex::new(HashMap::new()),
        stop: AtomicBool::new(false),
    }
}

pub fn push_notice_to_panels(
    app: &AppHandle,
    title: String,
    body: String,
    source: Option<String>,
    tone: String,
) -> bool {
    let Some(state) = app.try_state::<PhonePanelState>() else {
        return false;
    };
    let has_clients = !guard(&state.clients).is_empty();
    let seq = state.notice_seq.fetch_add(1, Ordering::SeqCst) + 1;
    *guard(&state.last_notice) = Some(PanelNoticePayload {
        seq,
        title,
        body,
        source,
        tone,
    });
    has_clients
}

pub fn spawn(app: AppHandle) {
    let srv_app = app.clone();
    thread::Builder::new()
        .name("lumen-phone-panel-http".into())
        .spawn(move || server::run_server_loop(srv_app))
        .ok();
    power_watch::spawn(app);
}

pub fn shutdown(app: &AppHandle) {
    power_watch::shutdown(app);
    if let Some(state) = app.try_state::<PhonePanelState>() {
        state.stop.store(true, Ordering::Relaxed);
    }
}

pub fn on_usb_device_seen(app: &AppHandle, device_id: &str) {
    power_watch::on_usb_device_seen(app, device_id);
}

pub fn has_active_clients(app: &AppHandle) -> bool {
    let Some(state) = app.try_state::<PhonePanelState>() else {
        return false;
    };
    let active = !guard(&state.clients).is_empty();
    active
}

pub fn needs_fps(app: &AppHandle) -> bool {
    if !crate::core::catalog::enabled(app, "phone_panel") {
        return false;
    }
    let Some(state) = app.try_state::<PhonePanelState>() else {
        return false;
    };
    if guard(&state.clients).is_empty() {
        return false;
    }
    let cfg = guard(&state.config);
    cfg.enabled && cfg.has_widget_kind("fps")
}

fn build_urls(hosts: &[String], port: u16, token: &str, require_token: bool) -> Vec<String> {
    let suffix = if require_token && !token.trim().is_empty() {
        format!("?t={}", token.trim())
    } else {
        String::new()
    };
    if hosts.is_empty() {
        return vec![format!("http://127.0.0.1:{port}/{suffix}")];
    }
    hosts
        .iter()
        .map(|h| format!("http://{h}:{port}/{suffix}"))
        .collect()
}

pub fn build_status(app: &AppHandle) -> PhonePanelStatus {
    let hosts = phone_companion::detect_pc_lan_ipv4s();
    let pc_name = phone_companion::current_pc_name();

    let Some(state) = app.try_state::<PhonePanelState>() else {
        let cfg = PhonePanelConfig::default();
        let urls = build_urls(&hosts, DEFAULT_PHONE_PANEL_PORT, &cfg.token, cfg.require_token);
        let url = urls.first().cloned().unwrap_or_default();
        let active = cfg.active_profile();
        return PhonePanelStatus {
            running: false,
            enabled: cfg.enabled,
            port: DEFAULT_PHONE_PANEL_PORT,
            url,
            urls,
            pc_name,
            token: cfg.token.clone(),
            require_token: cfg.require_token,
            clients: Vec::new(),
            active_profile_id: active.id.clone(),
            active_profile_name: active.name.clone(),
        };
    };

    let cfg = guard(&state.config).clone();
    let port = {
        let p = *guard(&state.bound_port);
        if p == 0 {
            cfg.port
        } else {
            p
        }
    };
    let running = state.running.load(Ordering::Relaxed);
    let urls = build_urls(&hosts, port, &cfg.token, cfg.require_token);
    let url = urls.first().cloned().unwrap_or_default();
    let mut clients: Vec<PhonePanelClientInfo> = guard(&state.clients)
        .values()
        .map(|c| PhonePanelClientInfo {
            id: c.id.clone(),
            ip: c.ip.clone(),
            label: c.label.clone(),
            viewport: c.viewport.clone(),
            connected_secs: c.connected_at.elapsed().as_secs(),
        })
        .collect();
    clients.sort_by(|a, b| a.id.cmp(&b.id));
    let active = cfg.active_profile();

    PhonePanelStatus {
        running,
        enabled: cfg.enabled,
        port,
        url,
        urls,
        pc_name,
        token: cfg.token.clone(),
        require_token: cfg.require_token,
        clients,
        active_profile_id: active.id.clone(),
        active_profile_name: active.name.clone(),
    }
}

#[tauri::command]
pub async fn phone_panel_status(app: AppHandle) -> Result<PhonePanelStatus, String> {
    off_ui(move || Ok(build_status(&app))).await?
}

#[tauri::command]
pub async fn phone_panel_get_config(app: AppHandle) -> Result<PhonePanelConfig, String> {
    off_ui(move || {
        let state = app
            .try_state::<PhonePanelState>()
            .ok_or_else(|| "PhonePanelState не инициализирован".to_string())?;
        let cfg = guard(&state.config).clone();
        Ok(cfg)
    })
    .await?
}

#[tauri::command]
pub async fn phone_panel_save_config(
    app: AppHandle,
    config: PhonePanelConfig,
) -> Result<PhonePanelConfig, String> {
    off_ui(move || {
        let root = app.state::<AppState>().root.clone();
        let clean = sanitize_config(config);
        model::save(&root, &clean)?;
        if let Some(state) = app.try_state::<PhonePanelState>() {
            *guard(&state.config) = clean.clone();
            state.bump_rev();
        }
        let _ = app.emit("phone-panel:config-changed", clean.clone());
        Ok(clean)
    })
    .await?
}

#[tauri::command]
pub async fn phone_panel_regenerate_token(app: AppHandle) -> Result<PhonePanelStatus, String> {
    off_ui(move || {
        let root = app.state::<AppState>().root.clone();
        if let Some(state) = app.try_state::<PhonePanelState>() {
            let mut cfg = guard(&state.config);
            cfg.token = generate_panel_token();
            let snapshot = cfg.clone();
            drop(cfg);
            model::save(&root, &snapshot)?;
            state.bump_rev();
            let _ = app.emit("phone-panel:config-changed", snapshot);
        }
        Ok(build_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_panel_reset_preset(
    app: AppHandle,
    preset_id: String,
) -> Result<PhonePanelConfig, String> {
    off_ui(move || {
        let root = app.state::<AppState>().root.clone();
        let fresh = match preset_id.as_str() {
            "pc-monitor" => preset_pc_monitor(),
            "portrait-desk" => preset_portrait_desk(),
            _ => preset_gaming_hud(),
        };
        let state = app
            .try_state::<PhonePanelState>()
            .ok_or_else(|| "PhonePanelState не инициализирован".to_string())?;
        let snapshot = {
            let mut cfg = guard(&state.config);
            if let Some(slot) = cfg.profiles.iter_mut().find(|p| p.id == fresh.id) {
                *slot = fresh.clone();
            } else {
                cfg.profiles.push(fresh.clone());
            }
            cfg.active_profile_id = fresh.id.clone();
            cfg.clone()
        };
        model::save(&root, &snapshot)?;
        state.bump_rev();
        let _ = app.emit("phone-panel:config-changed", snapshot.clone());
        Ok(snapshot)
    })
    .await?
}

#[tauri::command]
pub async fn phone_panel_telemetry(app: AppHandle) -> Result<PhonePanelTelemetry, String> {
    off_ui(move || Ok(telemetry::collect(&app, true))).await?
}

#[tauri::command]
pub async fn phone_panel_open_on_device(
    app: AppHandle,
    device_id: Option<String>,
) -> Result<String, String> {
    off_ui(move || {
        let status = build_status(&app);
        if status.url.is_empty() {
            return Err("Не удалось определить адрес локальной сети ПК".into());
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let target_url = match device_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(did) => {
                let sep = if status.url.contains('?') { '&' } else { '?' };
                format!("{}{sep}d={}&_r={ts}", status.url, urlencoding::encode(did))
            }
            None => {
                let sep = if status.url.contains('?') { '&' } else { '?' };
                format!("{}{sep}_r={ts}", status.url)
            }
        };
        let opened_name =
            phone_companion::open_panel_on_device_blocking(&app, device_id.as_deref(), &target_url)?;
        crate::shell::notify::show(
            &app,
            crate::shell::notify::NoticeRequest::success(
                "Панель отправлена на телефон",
                &opened_name,
            )
            .with_source("Экран телефона"),
        );
        Ok(opened_name)
    })
    .await?
}

#[tauri::command]
pub async fn phone_panel_monitors(
    app: AppHandle,
) -> Result<screen::PanelMonitorsSnapshot, String> {
    off_ui(move || {
        let pref = app
            .try_state::<PhonePanelState>()
            .map(|s| guard(&s.config).screen_monitor_id.clone())
            .unwrap_or_default();
        Ok(screen::build_monitors_snapshot(&pref))
    })
    .await?
}

#[tauri::command]
pub async fn phone_panel_install_vdd(app: AppHandle) -> Result<String, String> {
    off_ui(move || {
        let root = app.state::<AppState>().root.clone();
        screen::install_virtual_display_driver(&root)
    })
    .await?
}

#[tauri::command]
pub async fn phone_panel_open_display_settings() -> Result<(), String> {
    off_ui(screen::open_windows_display_settings).await?
}

#[tauri::command]
pub async fn phone_panel_set_monitor_scale(
    app: AppHandle,
    monitor_id: Option<String>,
    scale_percent: u32,
) -> Result<screen::PanelMonitorsSnapshot, String> {
    off_ui(move || {
        let pref = app
            .try_state::<PhonePanelState>()
            .map(|s| guard(&s.config).screen_monitor_id.clone())
            .unwrap_or_default();
        let target_id = monitor_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                let mons = screen::list_monitors();
                screen::pick_target_monitor(&mons, &pref).map(|m| m.id)
            })
            .ok_or_else(|| "Монитор не найден".to_string())?;
        let _ = screen::set_monitor_dpi_scale(&target_id, scale_percent)?;
        Ok(screen::build_monitors_snapshot(&pref))
    })
    .await?
}
