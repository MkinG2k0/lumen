use std::path::Path;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use super::commands::normalize_ignored_ports;
use super::prefs::write_prefs;
use crate::core::models::{now_ms, PanelLayout, WindowPrefs};
use crate::core::state::{guard, AppState, PanelState};
use crate::features::devices::{config as peripherals_cfg, mouse_runtime};
use crate::features::panel::{layout as panel_layout, profiles as panel_profiles};
use crate::shell::dock::start_menu_catalog::{self, StartMenuPin};
use crate::shell::{autostart, dock, hotkeys, taskbar, winkey};

pub const CONFIG_FORMAT: &str = "lumen-config";
pub const CONFIG_VERSION: u32 = 1;
const MAX_IMPORT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBundle {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub exported_at: i64,
    pub prefs: WindowPrefs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peripherals: Option<peripherals_cfg::PeripheralsConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_layout: Option<PanelLayout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_profiles: Option<panel_profiles::ProfileFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_menu_pins: Option<Vec<StartMenuPin>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frontend: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportConfigResult {
    pub prefs: WindowPrefs,
    pub sections: Vec<String>,
    pub frontend: Option<Value>,
}

pub(crate) fn build_bundle(
    root: &Path,
    prefs: WindowPrefs,
    frontend: Option<Value>,
) -> Result<ConfigBundle, String> {
    let peripherals = std::fs::read(peripherals_cfg::config_path(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let panel_layout = std::fs::read(root.join("panel.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<PanelLayout>(&bytes).ok())
        .and_then(|raw| panel_layout::normalize(raw).ok());
    let panel_profiles = std::fs::read(root.join("profiles.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<panel_profiles::ProfileFile>(&bytes).ok());
    let start_menu_pins = std::fs::read(root.join("start-menu-pins.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<StartMenuPin>>(&bytes).ok())
        .map(start_menu_catalog::sanitize_pins);

    Ok(ConfigBundle {
        format: CONFIG_FORMAT.to_string(),
        version: CONFIG_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        exported_at: now_ms(),
        prefs,
        peripherals,
        panel_layout,
        panel_profiles,
        start_menu_pins,
        frontend,
    })
}

pub(crate) fn validate_bundle(raw_json: &str) -> Result<ConfigBundle, String> {
    if raw_json.len() > MAX_IMPORT_BYTES {
        return Err("Файл профиля слишком большой (максимум 4 МБ)".into());
    }
    let mut bundle: ConfigBundle =
        serde_json::from_str(raw_json).map_err(|err| format!("Некорректный JSON профиля: {err}"))?;
    if bundle.format != CONFIG_FORMAT {
        return Err("Этот файл не является профилем настроек Lumen".into());
    }
    if bundle.version != CONFIG_VERSION {
        return Err(format!("Неподдерживаемая версия профиля: {}", bundle.version));
    }

    bundle.prefs.sync_installed_invariant();
    bundle.prefs.dock = bundle.prefs.dock.clamped();
    bundle.prefs.sync_toolbar_clock_format();
    bundle.prefs.start_menu = bundle.prefs.start_menu.clamped();
    bundle.prefs.zones = bundle.prefs.zones.clamped();
    bundle.prefs.notifications = bundle.prefs.notifications.clamped();
    bundle.prefs.dictation = bundle.prefs.dictation.clamped();
    bundle.prefs.panel_ignored_ports = normalize_ignored_ports(bundle.prefs.panel_ignored_ports);
    hotkeys::validate_unique(&bundle.prefs)?;

    if let Some(layout) = bundle.panel_layout.take() {
        bundle.panel_layout = Some(panel_layout::normalize(layout)?);
    }
    if let Some(pins) = bundle.start_menu_pins.take() {
        bundle.start_menu_pins = Some(start_menu_catalog::sanitize_pins(pins));
    }
    Ok(bundle)
}

pub(crate) fn apply_bundle_to_disk(root: &Path, bundle: ConfigBundle) -> Result<ImportConfigResult, String> {
    let mut sections = vec!["Настройки и хоткеи".to_string()];
    write_prefs(root, &bundle.prefs)?;

    if let Some(ref cfg) = bundle.peripherals {
        peripherals_cfg::save(root, cfg)?;
        for id in cfg.devices.keys() {
            mouse_runtime::apply_saved_device_config(cfg.clone(), id);
        }
        sections.push("Устройства и мышь".to_string());
    }

    if let Some(ref layout) = bundle.panel_layout {
        panel_layout::store(root, layout)?;
        sections.push("Раскладка панели".to_string());
    }

    if let Some(ref profiles) = bundle.panel_profiles {
        let bytes = serde_json::to_vec_pretty(profiles).map_err(|err| err.to_string())?;
        std::fs::write(root.join("profiles.json"), bytes).map_err(|err| err.to_string())?;
        sections.push("Профили панели".to_string());
    }

    if let Some(ref pins) = bundle.start_menu_pins {
        start_menu_catalog::write_pins(root, pins)?;
        sections.push("Закрепления «Пуск»".to_string());
    }

    if bundle.frontend.is_some() {
        sections.push("Темы и порядок вкладок".to_string());
    }

    Ok(ImportConfigResult {
        prefs: bundle.prefs,
        sections,
        frontend: bundle.frontend,
    })
}

#[tauri::command]
pub fn export_config_bundle(
    state: State<'_, AppState>,
    frontend: Option<Value>,
) -> Result<String, String> {
    let prefs = guard(&state.prefs).clone();
    let bundle = build_bundle(&state.root, prefs, frontend)?;
    serde_json::to_string_pretty(&bundle).map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn export_config_save_dialog(content: String) -> Result<bool, String> {
    crate::shell::off_ui(move || save_json_dialog_blocking(&content)).await?
}

#[tauri::command]
pub async fn import_config_open_dialog() -> Result<Option<String>, String> {
    crate::shell::off_ui(open_json_dialog_blocking).await?
}

#[tauri::command]
pub async fn import_config_bundle(
    app: AppHandle,
    raw_json: String,
) -> Result<ImportConfigResult, String> {
    let bundle = validate_bundle(&raw_json)?;
    let handle = app.clone();
    let result = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let panel_layout = bundle.panel_layout.clone();
        let outcome = apply_bundle_to_disk(&state.root, bundle)?;
        *guard(&state.prefs) = outcome.prefs.clone();
        if let Some(layout) = panel_layout {
            if let Some(panel) = handle.try_state::<PanelState>() {
                *guard(&panel.layout) = layout;
                let mut rev = guard(&panel.rev);
                *rev = rev.saturating_add(1);
                panel.resync.store(true, Ordering::SeqCst);
            }
        }
        Ok::<_, String>(outcome)
    })
    .await??;

    let prefs = result.prefs.clone();
    let root_for_sync = app.state::<AppState>().root.clone();
    if autostart::can_register_current_exe() {
        let _ = autostart::apply(prefs.autostart);
    }
    crate::features::zones::sync(&app, &root_for_sync, crate::features::zones::is_active(&prefs));
    crate::features::audio::volume_osd::set_enabled(
        &app,
        prefs.is_active("audio") && prefs.audio_volume_osd,
    );
    crate::shell::system_notify::sync(
        &app,
        prefs.notifications.enabled && prefs.notifications.replace_system,
    );
    hotkeys::apply(&app);

    let main_handle = app.clone();
    let prefs_for_main = prefs.clone();
    let _ = crate::shell::run_on_main(&app, move || {
        let show = crate::shell::effective_taskbar_shown(&prefs_for_main);
        let block_menu = crate::shell::effective_block_win_menu(&prefs_for_main);
        let _ = taskbar::set_visible(&root_for_sync, show);
        crate::shell::start_guard::set_enabled(block_menu);
        let _ = winkey::set_blocked(block_menu);
        dock::sync(&main_handle, &prefs_for_main);
    })
    .await;

    let _ = app.emit("prefs-imported", &prefs);
    let _ = app.emit("dock-apps-changed", ());
    Ok(result)
}

fn save_json_dialog_blocking(content: &str) -> Result<bool, String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileSaveDialog, IFileSaveDialog, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT,
        SIGDN_FILESYSPATH,
    };

    const ERROR_CANCELLED_HRESULT: i32 = 0x8007_04C7u32 as i32;
    let payload = content.to_string();

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("lumen-export-dialog".into())
        .spawn(move || {
            let res = unsafe {
                let com_res = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let result = (|| -> Result<Option<String>, String> {
                    let dialog: IFileSaveDialog =
                        CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL)
                            .map_err(|e| format!("Не удалось открыть диалог сохранения: {e}"))?;
                    let opts = dialog.GetOptions().map_err(|e| e.to_string())?;
                    dialog
                        .SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)
                        .map_err(|e| e.to_string())?;
                    let ext: Vec<u16> = "json\0".encode_utf16().collect();
                    let _ = dialog.SetDefaultExtension(PCWSTR(ext.as_ptr()));
                    let name: Vec<u16> = "lumen-profile.json\0".encode_utf16().collect();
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
                if com_res.is_ok() {
                    CoUninitialize();
                }
                result
            };
            let _ = tx.send(res);
        })
        .map_err(|e| e.to_string())?;

    let path = rx
        .recv()
        .map_err(|_| "Диалог сохранения не ответил".to_string())??;
    let Some(path) = path else {
        return Ok(false);
    };
    std::fs::write(&path, payload.as_bytes())
        .map_err(|e| format!("Не удалось записать файл: {e}"))?;
    Ok(true)
}

fn open_json_dialog_blocking() -> Result<Option<String>, String> {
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
    std::thread::Builder::new()
        .name("lumen-import-dialog".into())
        .spawn(move || {
            let res = unsafe {
                let com_res = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let result = (|| -> Result<Option<String>, String> {
                    let dialog: IFileOpenDialog =
                        CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)
                            .map_err(|e| format!("Не удалось открыть выбор файла: {e}"))?;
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
                if com_res.is_ok() {
                    CoUninitialize();
                }
                result
            };
            let _ = tx.send(res);
        })
        .map_err(|e| e.to_string())?;

    let path = rx
        .recv()
        .map_err(|_| "Диалог выбора файла не ответил".to_string())??;
    let Some(path) = path else {
        return Ok(None);
    };
    let meta = std::fs::metadata(&path).map_err(|e| format!("Не удалось прочитать файл: {e}"))?;
    if meta.len() as usize > MAX_IMPORT_BYTES {
        return Err("Файл профиля слишком большой (максимум 4 МБ)".into());
    }
    let text =
        std::fs::read_to_string(&path).map_err(|e| format!("Не удалось прочитать файл: {e}"))?;
    Ok(Some(text))
}

#[cfg(test)]
mod tests {
    use super::{
        apply_bundle_to_disk, build_bundle, validate_bundle, CONFIG_FORMAT, CONFIG_VERSION,
    };
    use crate::core::models::WindowPrefs;

    #[test]
    fn roundtrip_bundle_preserves_prefs_and_skips_secrets() {
        let dir = std::env::temp_dir().join(format!(
            "lumen-bundle-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("grok.key"), b"secret-token").unwrap();
        std::fs::write(dir.join("ai.json"), b"{\"apiKey\":\"secret\"}").unwrap();

        let mut prefs = WindowPrefs::default();
        prefs.theme = "midnight".into();
        prefs.dock.height = 58;
        prefs.zones.gap = 8;

        let bundle = build_bundle(&dir, prefs, Some(serde_json::json!({ "navOrder": ["home"] })))
            .expect("build");
        let json = serde_json::to_string(&bundle).expect("serialize");
        assert!(!json.contains("secret-token"));
        assert!(!json.contains("apiKey"));

        let validated = validate_bundle(&json).expect("validate");
        assert_eq!(validated.format, CONFIG_FORMAT);
        assert_eq!(validated.version, CONFIG_VERSION);
        assert_eq!(validated.prefs.theme, "midnight");
        assert_eq!(validated.prefs.dock.height, 58);

        let target = dir.join("target");
        std::fs::create_dir_all(&target).unwrap();
        let outcome = apply_bundle_to_disk(&target, validated).expect("apply");
        assert!(outcome.sections.contains(&"Настройки и хоткеи".to_string()));
        assert!(target.join("window.json").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_foreign_or_conflicting_hotkey_bundles() {
        assert!(validate_bundle(r#"{"format":"other","version":1,"prefs":{}}"#).is_err());

        let mut prefs = WindowPrefs::default();
        prefs.hotkeys.insert("clipboard.open".into(), "alt+x".into());
        let bad = serde_json::json!({
            "format": CONFIG_FORMAT,
            "version": CONFIG_VERSION,
            "prefs": prefs,
        });
        assert!(validate_bundle(&bad.to_string()).is_err());
    }
}
