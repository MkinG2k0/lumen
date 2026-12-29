//! One read-only LAN session for the built-in feature and optional physical panel.
mod mqtt;
mod telemetry;
mod transport;

use std::io::Write;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::core::secrets::{protect_string, unprotect_string};
use crate::core::state::{guard, AppState, PanelState};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use telemetry::PrintNow;

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct BambuConfig {
    host: String,
    serial: String,
    code: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BambuLink {
    host: String,
    serial: String,
    has_code: bool,
}

impl BambuConfig {
    fn public(&self) -> BambuLink {
        BambuLink {
            host: self.host.clone(),
            serial: self.serial.clone(),
            has_code: !self.code.is_empty(),
        }
    }
    fn address(&self) -> Result<SocketAddr, &'static str> {
        let ip: IpAddr = self
            .host
            .parse()
            .map_err(|_| "Укажите локальный IP-адрес принтера")?;
        let local = match ip {
            IpAddr::V4(v) => v.is_private() || v.is_link_local(),
            IpAddr::V6(v) => v.segments()[0] & 0xfe00 == 0xfc00,
        };
        if !local {
            return Err("Поддерживается только частный IP-адрес принтера");
        }
        if self.serial.is_empty()
            || self.serial.len() > 64
            || !self
                .serial
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("Проверьте серийный номер принтера");
        }
        if self.code.is_empty()
            || self.code.len() > 64
            || !self.code.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err("Укажите код доступа LAN");
        }
        Ok(SocketAddr::new(ip, 8883))
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BambuSnapshot {
    connection: &'static str,
    message: Option<&'static str>,
    updated_at: Option<u64>,
    print: Option<PrintNow>,
}
impl BambuSnapshot {
    fn status(connection: &'static str, message: Option<&'static str>) -> Self {
        Self {
            connection,
            message,
            updated_at: None,
            print: None,
        }
    }
}

struct Runtime {
    config: BambuConfig,
    generation: u64,
    value: BambuSnapshot,
}
pub struct BambuState {
    runtime: Mutex<Runtime>,
}
impl BambuState {
    pub fn new(root: &Path) -> Self {
        let config = load(root);
        let initial =
            if config.code.is_empty() || config.host.is_empty() || config.serial.is_empty() {
                "unconfigured"
            } else {
                "connecting"
            };
        Self {
            runtime: Mutex::new(Runtime {
                config,
                generation: 0,
                value: BambuSnapshot::status(initial, None),
            }),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn wanted(app: &AppHandle) -> bool {
    crate::core::catalog::enabled(app, "bambu")
        || (crate::core::catalog::enabled(app, "panel")
            && app
                .try_state::<PanelState>()
                .is_some_and(|s| guard(&s.live).linked))
}
fn current(app: &AppHandle, generation: u64) -> bool {
    wanted(app)
        && app
            .try_state::<BambuState>()
            .is_some_and(|s| guard(&s.runtime).generation == generation)
}

fn panel_snapshot(app: &AppHandle, value: &BambuSnapshot) {
    if let Some(state) = app.try_state::<PanelState>() {
        let mut live = guard(&state.live);
        let print = value.print.as_ref();
        live.print_pct = print.and_then(|p| p.pct);
        live.print_left = print.and_then(|p| p.left);
        live.print_name = print
            .map(|p| p.name.chars().take(40).collect())
            .unwrap_or_default();
        live.print_state = print
            .map(|p| p.state.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "off".into());
        live.print_nozzle = print.and_then(|p| p.nozzle);
        live.print_bed = print.and_then(|p| p.bed);
        live.print_error = print.is_some_and(PrintNow::error);
    }
}
fn publish(app: &AppHandle, generation: u64, value: BambuSnapshot) {
    let Some(state) = app.try_state::<BambuState>() else {
        return;
    };
    let mut runtime = guard(&state.runtime);
    if runtime.generation != generation {
        return;
    }
    panel_snapshot(app, &value);
    runtime.value = value;
}
pub fn spawn(app: AppHandle) {
    thread::Builder::new()
        .name("lumen-bambu".into())
        .spawn(move || run(app))
        .ok();
}
fn run(app: AppHandle) {
    loop {
        let Some(state) = app.try_state::<BambuState>() else {
            return;
        };
        let (cfg, generation) = {
            let r = guard(&state.runtime);
            (r.config.clone(), r.generation)
        };
        if !wanted(&app) {
            publish(&app, generation, BambuSnapshot::status("disabled", None));
            thread::sleep(Duration::from_secs(1));
            continue;
        }
        if cfg.host.is_empty() || cfg.serial.is_empty() || cfg.code.is_empty() {
            publish(
                &app,
                generation,
                BambuSnapshot::status("unconfigured", None),
            );
            thread::sleep(Duration::from_secs(1));
            continue;
        }
        if let Err(message) = cfg.address() {
            publish(
                &app,
                generation,
                BambuSnapshot::status("error", Some(message)),
            );
            thread::sleep(Duration::from_secs(1));
            continue;
        }
        publish(&app, generation, BambuSnapshot::status("connecting", None));
        if let Err(message) = transport::session(
            &cfg,
            || current(&app, generation),
            |value| publish(&app, generation, value),
        ) {
            if current(&app, generation) {
                publish(
                    &app,
                    generation,
                    BambuSnapshot::status("offline", Some(message)),
                );
                // Interrupt retry promptly on changed config or feature disabled.
                for _ in 0..5 {
                    if !current(&app, generation) {
                        break;
                    }
                    thread::sleep(Duration::from_secs(1));
                }
            }
        }
    }
}

fn path_of(root: &Path) -> PathBuf {
    root.join("bambu.json")
}
fn load(root: &Path) -> BambuConfig {
    let mut cfg: BambuConfig = std::fs::read(path_of(root))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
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
    // Existing DPAPI-protected file, reused by both views.
    let bytes = serde_json::to_vec_pretty(&disk).map_err(|e| e.to_string())?;
    let candidate = root.join(format!("bambu-{}-{}.tmp", std::process::id(), now_ms()));
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&candidate)
        .map_err(|_| "Не удалось создать файл настроек принтера".to_string())?;
    let result = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| std::fs::rename(&candidate, path_of(root)));
    if result.is_err() {
        let _ = std::fs::remove_file(candidate);
    }
    result.map_err(|_| "Не удалось сохранить настройки принтера".into())
}
#[tauri::command]
pub fn bambu_get(state: State<'_, BambuState>) -> BambuLink {
    guard(&state.runtime).config.public()
}
#[tauri::command]
pub fn bambu_save(
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, BambuState>,
    host: String,
    serial: String,
    code: String,
) -> Result<BambuLink, String> {
    let mut r = guard(&runtime.runtime);
    let host = host.trim().to_owned();
    let serial = serial.trim().to_owned();
    let mut code = code.trim().to_owned();
    if code.is_empty() && host == r.config.host && serial == r.config.serial {
        code = r.config.code.clone();
    }
    let next = BambuConfig { host, serial, code };
    next.address().map_err(str::to_owned)?;
    save(&state.root, &next)?;
    r.config = next;
    r.generation = r.generation.wrapping_add(1);
    r.value = BambuSnapshot::status("connecting", None);
    panel_snapshot(&app, &r.value);
    Ok(r.config.public())
}
#[tauri::command]
pub fn bambu_status(app: AppHandle, state: State<'_, BambuState>) -> BambuSnapshot {
    if !crate::core::catalog::enabled(&app, "bambu") {
        return BambuSnapshot::status("disabled", None);
    }
    guard(&state.runtime).value.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_only_private_ip_and_safe_topic() {
        let mut cfg = BambuConfig {
            host: "192.168.1.50".into(),
            serial: "01P00A".into(),
            code: "12345678".into(),
        };
        assert!(cfg.address().is_ok());
        cfg.host = "8.8.8.8".into();
        assert!(cfg.address().is_err());
        cfg.host = "10.0.0.1".into();
        cfg.serial = "#/+".into();
        assert!(cfg.address().is_err());
    }
    #[test]
    fn code_is_protected_on_disk_and_not_returned_to_ui() {
        let root = std::env::temp_dir().join(format!("lumen-bambu-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let cfg = BambuConfig {
            host: "192.168.1.50".into(),
            serial: "01P00A".into(),
            code: "12345678".into(),
        };
        save(&root, &cfg).unwrap();
        let raw = std::fs::read_to_string(path_of(&root)).unwrap();
        assert!(raw.contains("dpapi:") && !raw.contains("12345678"));
        assert_eq!(load(&root).code, cfg.code);
        let public = serde_json::to_string(&cfg.public()).unwrap();
        assert!(public.contains("hasCode") && !public.contains("12345678"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
