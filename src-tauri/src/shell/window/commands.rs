use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::{
    window::Color, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

use super::geometry::{clamp_clipboard_size, clamp_size, prefs_size};
use super::lifecycle::{
    arm_dismiss, hide_audio, hide_clipboard, hide_main, hide_phone_panel_studio, hide_studio,
    is_known_mode, open, open_audio, open_clipboard, reload_labeled,
};
use super::prefs::{apply_geometry, read_geometry, write_prefs};
use super::win32::{capture_open, clamp_on_screen, fit_shape, place, place_on_current_monitor};
use crate::core::debug;
use crate::core::models::{
    clamp_window_margin, normalize_audio_volume_osd_side, normalize_audio_volume_osd_style,
    normalize_clipboard_layout, normalize_theme, normalize_window_monitor,
    normalize_window_position, AppStatus, Features, UpsLink, WindowPrefs,
};
use crate::core::state::{guard, AppState, PanelState};
use crate::shell::{autostart, dock, hotkeys, taskbar, winkey};

#[derive(Debug, Deserialize)]
pub struct WelcomeFlag {
    pub id: String,
    pub on: bool,
}

fn apply_feature(features: &mut Features, id: &str, value: bool) -> Result<(), String> {
    features.set_flag(id, value)
}

pub(crate) fn normalize_ignored_ports(ports: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for raw in ports {
        let port = raw.trim().to_ascii_uppercase();
        if port.is_empty() || out.contains(&port) {
            continue;
        }
        out.push(port);
        if out.len() >= 16 {
            break;
        }
    }
    out
}

#[tauri::command]
pub fn hold_dismiss(state: State<'_, AppState>, hold: bool) {
    *guard(&state.hold_dismiss) = hold;
    if hold {
        *guard(&state.blur_after) = Instant::now() + Duration::from_secs(120);
        return;
    }
    *guard(&state.blur_after) = Instant::now() + Duration::from_millis(200);
    arm_dismiss(&state);
}

#[tauri::command]
pub async fn reload_window(window: WebviewWindow) -> Result<(), String> {
    let app = window.app_handle().clone();
    let label = window.label().to_string();
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        let Some(win) = handle.get_webview_window(&label) else {
            return Err("Окно не найдено".into());
        };
        reload_labeled(&label, &win)
    })
    .await?
}

#[tauri::command]
pub async fn hide_window(app: AppHandle, label: Option<String>) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || match label.as_deref() {
        Some("clipboard") => hide_clipboard(&handle),
        Some("audio") => hide_audio(&handle),
        Some("notice") => crate::shell::notify::hide_immediate(&handle),
        _ => hide_main(&handle),
    })
    .await
}

/// Полный выход: снимает хуки и возвращает Windows, как пункт «Выход» в трее.
#[tauri::command]
pub async fn quit_app(app: AppHandle) -> Result<(), String> {
    debug::note("info", "quit");
    let shutdown_handle = app.clone();
    crate::shell::run_on_main(&app, move || crate::shell::shutdown_all(&shutdown_handle)).await?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn popup_ready(_app: AppHandle, _label: String) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub async fn show_window(app: AppHandle, mode: String) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || open(&handle, &mode)).await
}

/// Компактный попап буфера (Alt+V). Не путать с show_window("clipboard") — тот открывает main.
#[tauri::command]
pub async fn open_clipboard_popup(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || open_clipboard(&handle)).await
}

#[tauri::command]
pub async fn open_audio_popup(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || open_audio(&handle)).await
}

#[tauri::command]
pub fn set_audio_follow_plug(
    app: AppHandle,
    state: State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.audio_follow_plug = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    drop(prefs);
    let _ = app.emit("audio-follow", value);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_audio_volume_osd(app: AppHandle, value: bool) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    let snapshot = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let mut prefs = guard(&state.prefs);
        prefs.audio_volume_osd = value;
        let snapshot = prefs.clone();
        write_prefs(&state.root, &snapshot)?;
        drop(prefs);
        crate::features::audio::volume_osd::set_enabled(&handle, value);
        Ok::<_, String>(snapshot)
    })
    .await??;
    let _ = app.emit("audio-volume-osd", value);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_audio_volume_osd_style(
    app: AppHandle,
    value: String,
) -> Result<WindowPrefs, String> {
    let normalized = normalize_audio_volume_osd_style(&value);
    let handle = app.clone();
    let norm_for_save = normalized.clone();
    let (enabled, snapshot) = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let mut prefs = guard(&state.prefs);
        prefs.audio_volume_osd_style = norm_for_save;
        let enabled = prefs.audio_volume_osd;
        let snapshot = prefs.clone();
        write_prefs(&state.root, &snapshot)?;
        Ok::<_, String>((enabled, snapshot))
    })
    .await??;
    let _ = app.emit("audio-volume-osd-style", &normalized);
    if enabled {
        crate::features::audio::volume_osd::preview(&app);
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_audio_volume_osd_side(
    app: AppHandle,
    value: String,
) -> Result<WindowPrefs, String> {
    let normalized = normalize_audio_volume_osd_side(&value);
    let handle = app.clone();
    let norm_for_save = normalized.clone();
    let (enabled, snapshot) = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let mut prefs = guard(&state.prefs);
        prefs.audio_volume_osd_side = norm_for_save;
        let enabled = prefs.audio_volume_osd;
        let snapshot = prefs.clone();
        write_prefs(&state.root, &snapshot)?;
        Ok::<_, String>((enabled, snapshot))
    })
    .await??;
    let _ = app.emit("audio-volume-osd-side", &normalized);
    if enabled {
        crate::features::audio::volume_osd::preview(&app);
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn open_panel_studio(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        let window = if let Some(existing) = handle.get_webview_window("studio") {
            existing
        } else {
            let built = WebviewWindowBuilder::new(&handle, "studio", WebviewUrl::App("index.html".into()))
                .title("Кастомизация экрана")
                .inner_size(1680.0, 1000.0)
                .min_inner_size(1280.0, 800.0)
                .resizable(true)
                .maximizable(true)
                .decorations(true)
                .transparent(false)
                .visible(false)
                .center()
                .background_color(Color(0x10, 0x10, 0x12, 0xFF))
                .build()
                .map_err(|err| format!("Окно кастомизации не создалось: {err}"))?;
            let close_handle = handle.clone();
            built.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    hide_studio(&close_handle);
                }
            });
            built
        };
        let _ = window.unminimize();
        let _ = window.set_always_on_top(false);
        let _ = window.maximize();
        let _ = window.show();
        let _ = window.set_focus();
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn close_panel_studio(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || hide_studio(&handle)).await
}

#[tauri::command]
pub async fn open_phone_panel_studio(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        let window = if let Some(existing) = handle.get_webview_window("phone-panel-studio") {
            existing
        } else {
            let built = WebviewWindowBuilder::new(
                &handle,
                "phone-panel-studio",
                WebviewUrl::App("index.html".into()),
            )
            .title("Конструктор экрана телефона")
            .inner_size(1440.0, 900.0)
            .min_inner_size(1100.0, 720.0)
            .resizable(true)
            .maximizable(true)
            .decorations(true)
            .transparent(false)
            .visible(false)
            .center()
            .background_color(Color(0x10, 0x10, 0x12, 0xFF))
            .build()
            .map_err(|err| format!("Окно конструктора не создалось: {err}"))?;
            let close_handle = handle.clone();
            built.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    hide_phone_panel_studio(&close_handle);
                }
            });
            built
        };
        let _ = window.unminimize();
        let _ = window.set_always_on_top(false);
        let _ = window.maximize();
        let _ = window.show();
        let _ = window.set_focus();
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn close_phone_panel_studio(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || hide_phone_panel_studio(&handle)).await
}

#[tauri::command]
pub fn window_prefs(state: State<'_, AppState>) -> WindowPrefs {
    guard(&state.prefs).clone()
}

#[tauri::command]
pub fn set_autostart(state: State<'_, AppState>, value: bool) -> Result<WindowPrefs, String> {
    autostart::apply(value)?;
    let mut prefs = guard(&state.prefs);
    prefs.autostart = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_close_outside(state: State<'_, AppState>, value: bool) -> Result<WindowPrefs, String> {
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        prefs.close_outside = value;
        let snapshot = prefs.clone();
        write_prefs(&state.root, &snapshot)?;
        snapshot
    };
    arm_dismiss(&state);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_remember_last_mode(
    state: State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.remember_last_mode = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_last_mode(state: State<'_, AppState>, mode: String) -> Result<WindowPrefs, String> {
    if !is_known_mode(&mode) {
        return Err(format!("Неизвестный раздел: {mode}"));
    }
    debug::note("info", format!("last-mode {mode} →"));
    let mut prefs = guard(&state.prefs);
    if prefs.last_mode == mode {
        debug::note("info", format!("last-mode {mode} same"));
        return Ok(prefs.clone());
    }
    prefs.last_mode = mode.clone();
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    debug::note("info", format!("last-mode {mode} saved"));
    Ok(snapshot)
}

#[tauri::command]
pub fn set_hotkey_hints(state: State<'_, AppState>, value: bool) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.hotkey_hints = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_hotkey(
    app: AppHandle,
    action: String,
    value: String,
) -> Result<WindowPrefs, String> {
    if !hotkeys::known_action(&action) {
        return Err("Неизвестное действие хоткея".into());
    }
    let normalized = hotkeys::normalize(&value);
    let default_norm = hotkeys::normalize(hotkeys::default_hotkey(&action));
    let handle = app.clone();
    let snapshot = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let snapshot = {
            let mut prefs = guard(&state.prefs);
            let previous = if normalized == default_norm {
                prefs.hotkeys.remove(&action)
            } else {
                prefs.hotkeys.insert(action.clone(), normalized)
            };
            if let Err(err) = hotkeys::validate_unique(&prefs) {
                match previous {
                    Some(old) => {
                        prefs.hotkeys.insert(action, old);
                    }
                    None => {
                        prefs.hotkeys.remove(&action);
                    }
                }
                return Err(err);
            }
            prefs.clone()
        };
        write_prefs(&state.root, &snapshot)?;
        Ok(snapshot)
    })
    .await??;
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || hotkeys::apply(&handle)).await?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_theme(
    app: AppHandle,
    state: State<'_, AppState>,
    value: String,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.theme = normalize_theme(&value);
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    drop(prefs);
    let _ = app.emit("theme-changed", &snapshot.theme);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_clipboard_layout(
    state: State<'_, AppState>,
    value: String,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.clipboard_layout = normalize_clipboard_layout(&value);
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_clipboard_close_on_paste(
    state: State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.clipboard_close_on_paste = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_clipboard_show_save_button(
    state: State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.clipboard_show_save_button = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_clipboard_save_dir(
    state: State<'_, AppState>,
    value: Option<String>,
) -> Result<WindowPrefs, String> {
    let normalized = value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_default();
    if !normalized.is_empty() {
        std::fs::create_dir_all(&normalized)
            .map_err(|e| format!("Не удалось использовать эту папку: {e}"))?;
    }
    let mut prefs = guard(&state.prefs);
    prefs.clipboard_save_dir = normalized;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_window_size(
    app: AppHandle,
    width: f64,
    height: f64,
) -> Result<WindowPrefs, String> {
    let (width, height) = clamp_size(width, height);
    debug::note("info", format!("size {width:.0}×{height:.0} →"));
    let (root, snapshot) = {
        let state = app.state::<AppState>();
        let mut prefs = guard(&state.prefs);
        prefs.w = Some(width);
        prefs.h = Some(height);
        (state.root.clone(), prefs.clone())
    };
    let handle = app.clone();
    let snap_for_ui = snapshot.clone();
    crate::shell::run_on_main(&app, move || {
        if let Some(window) = handle.get_webview_window("main") {
            debug::note("info", format!("size {width:.0}×{height:.0} → set_size"));
            let _ = window.set_size(LogicalSize::new(width, height));
            debug::note("info", format!("size {width:.0}×{height:.0} set_size"));
            if snap_for_ui.pinned {
                if let (Some(x), Some(y)) = (snap_for_ui.x, snap_for_ui.y) {
                    let (x, y) = clamp_on_screen(&window, x, y, width, height);
                    let _ = window.set_position(LogicalPosition::new(x, y));
                }
            } else if snap_for_ui.window_position == "cursor" {
                if let Some((x, y)) = read_geometry(&window) {
                    let (cx, cy) = clamp_on_screen(&window, x, y, width, height);
                    let _ = window.set_position(LogicalPosition::new(cx, cy));
                }
            } else {
                place_on_current_monitor(
                    &window,
                    &snap_for_ui.window_position,
                    &snap_for_ui.window_monitor,
                    snap_for_ui.window_margin,
                );
            }
            debug::note("info", format!("size {width:.0}×{height:.0} → fit"));
            fit_shape(&window, true);
            debug::note("info", format!("size {width:.0}×{height:.0} fit"));
        }
    })
    .await?;
    let snap_for_disk = snapshot.clone();
    crate::shell::off_ui(move || write_prefs(&root, &snap_for_disk)).await??;
    debug::note("info", format!("size {width:.0}×{height:.0} saved"));
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_clipboard_size(
    app: AppHandle,
    width: f64,
    height: f64,
) -> Result<WindowPrefs, String> {
    let (width, height) = clamp_clipboard_size(width, height);
    let (root, snapshot) = {
        let state = app.state::<AppState>();
        let mut prefs = guard(&state.prefs);
        prefs.clipboard_w = Some(width);
        prefs.clipboard_h = Some(height);
        (state.root.clone(), prefs.clone())
    };
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        if let Some(window) = handle.get_webview_window("clipboard") {
            let _ = window.set_size(LogicalSize::new(width, height));
            fit_shape(&window, true);
        }
    })
    .await?;
    let snap_for_disk = snapshot.clone();
    crate::shell::off_ui(move || write_prefs(&root, &snap_for_disk)).await??;
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_window_placement(
    app: AppHandle,
    position: String,
    monitor: String,
    margin: u32,
) -> Result<WindowPrefs, String> {
    let position = normalize_window_position(&position);
    let monitor = normalize_window_monitor(&monitor);
    let margin = clamp_window_margin(margin);
    let (root, snapshot) = {
        let state = app.state::<AppState>();
        let mut prefs = guard(&state.prefs);
        prefs.window_position = position;
        prefs.window_monitor = monitor;
        prefs.window_margin = margin;
        (state.root.clone(), prefs.clone())
    };
    let handle = app.clone();
    let snap_for_ui = snapshot.clone();
    crate::shell::run_on_main(&app, move || {
        if !snap_for_ui.pinned {
            if let Some(window) = handle.get_webview_window("main") {
                if window.is_visible().unwrap_or(false) {
                    place(&window);
                    fit_shape(&window, true);
                }
            }
        }
    })
    .await?;
    let snap_for_disk = snapshot.clone();
    crate::shell::off_ui(move || write_prefs(&root, &snap_for_disk)).await??;
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_pinned(app: AppHandle, value: bool) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    let (root, snapshot) = crate::shell::run_on_main(&app, move || {
        let capturing = capture_open(&handle);
        let window = handle.get_webview_window("main");
        // Сначала читаем геометрию окна без блокировки state.prefs, чтобы не ловить deadlock.
        let pos = if !capturing {
            window.as_ref().and_then(read_geometry)
        } else {
            None
        };
        let state = handle.state::<AppState>();
        let (root, snapshot) = {
            let mut prefs = guard(&state.prefs);
            prefs.pinned = value;
            if !capturing {
                // Без закрепа не двигаем — FancyZones. Только запоминаем текущую точку.
                apply_geometry(pos, &mut prefs);
            }
            (state.root.clone(), prefs.clone())
        };
        if !capturing && snapshot.pinned {
            if let Some(window) = window.as_ref() {
                let (width, height) = prefs_size(&snapshot);
                let _ = window.set_size(LogicalSize::new(width, height));
                if let (Some(x), Some(y)) = (snapshot.x, snapshot.y) {
                    let (x, y) = clamp_on_screen(window, x, y, width, height);
                    let _ = window.set_position(LogicalPosition::new(x, y));
                }
            }
        }
        arm_dismiss(&state);
        (root, snapshot)
    })
    .await?;
    let snap_for_disk = snapshot.clone();
    crate::shell::off_ui(move || write_prefs(&root, &snap_for_disk)).await??;
    Ok(snapshot)
}

pub(crate) fn affected_feature_ids(id: &str, added: Vec<String>) -> Vec<String> {
    let mut ids = added;
    if !ids.iter().any(|item| item == id) {
        ids.push(id.to_string());
    }
    ids
}

pub(crate) fn side_effect_matches(ids: Option<&[String]>, target: &str) -> bool {
    ids.is_none_or(|list| list.iter().any(|item| item == target))
}

fn sync_feature_side_effects(
    app: &AppHandle,
    root: &std::path::Path,
    snapshot: &WindowPrefs,
    ids: Option<&[String]>,
) {
    if side_effect_matches(ids, "zones") {
        crate::features::zones::sync(app, root, crate::features::zones::is_active(snapshot));
    }
    if side_effect_matches(ids, "taskbar") {
        if let Err(err) =
            taskbar::set_visible(root, crate::shell::effective_taskbar_shown(snapshot))
        {
            debug::note("error", format!("панель задач: {err}"));
        }
        let block_menu = crate::shell::effective_block_win_menu(snapshot);
        if let Err(err) = winkey::set_blocked(block_menu) {
            debug::note("error", format!("меню Win: {err}"));
        }
        if block_menu {
            dock::start_menu::warmup(app.clone());
        }
        let handle = app.clone();
        let snap = snapshot.clone();
        crate::shell::post_to_main(app, move || {
            dock::sync(&handle, &snap);
            if !block_menu {
                dock::start_menu::hide_immediate(&handle);
            }
        });
    }
    if ids.is_some_and(|list| list.iter().any(|item| item == "sensors")) {
        let handle = app.clone();
        let snap = snapshot.clone();
        crate::shell::post_to_main(app, move || {
            dock::sync(&handle, &snap);
        });
    }
    if side_effect_matches(ids, "translate") && !snapshot.features.on("translate") {
        crate::features::translate::overlay_win::hide();
    }
    if side_effect_matches(ids, "clipboard") && !snapshot.features.on("clipboard") {
        let handle = app.clone();
        crate::shell::post_to_main(app, move || {
            hide_clipboard(&handle);
            super::lifecycle::destroy_popup_now(&handle, "clipboard");
        });
    }
    if side_effect_matches(ids, "audio") && !snapshot.features.on("audio") {
        let handle = app.clone();
        crate::shell::post_to_main(app, move || {
            hide_audio(&handle);
            super::lifecycle::destroy_popup_now(&handle, "audio");
        });
    }
    if side_effect_matches(ids, "capture") && !snapshot.features.on("capture") {
        let handle = app.clone();
        crate::shell::post_to_main(app, move || {
            crate::features::screenshot::cancel_overlay(&handle);
        });
    }
    if side_effect_matches(ids, "hud") {
        crate::features::system::hud::sync_feature(app, snapshot.is_active("hud"));
    }
    if side_effect_matches(ids, "dictation") && !snapshot.is_active("dictation") {
        crate::features::dictation::disable(app);
    }
    let handle = app.clone();
    crate::shell::post_to_main(app, move || hotkeys::apply(&handle));
}

#[tauri::command]
pub async fn finish_welcome(
    app: AppHandle,
    features: Vec<WelcomeFlag>,
) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let snapshot = {
            let mut prefs = guard(&state.prefs);
            for feature in &features {
                if feature.on {
                    crate::core::extensions::install(&mut prefs, &feature.id)?;
                } else {
                    apply_feature(&mut prefs.features, &feature.id, false)?;
                }
            }
            prefs.sync_installed_invariant();
            prefs.welcomed = true;
            prefs.clone()
        };
        write_prefs(&state.root, &snapshot)?;
        arm_dismiss(&state);
        sync_feature_side_effects(&handle, &state.root, &snapshot, None);
        Ok::<_, String>(snapshot)
    })
    .await?
}

#[tauri::command]
pub async fn set_feature(app: AppHandle, id: String, value: bool) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let (snapshot, affected) = {
            let mut prefs = guard(&state.prefs);
            let affected = if value {
                let added = crate::core::extensions::install(&mut prefs, &id)?;
                affected_feature_ids(&id, added)
            } else {
                apply_feature(&mut prefs.features, &id, false)?;
                prefs.sync_installed_invariant();
                vec![id.clone()]
            };
            (prefs.clone(), affected)
        };
        write_prefs(&state.root, &snapshot)?;
        arm_dismiss(&state);
        sync_feature_side_effects(&handle, &state.root, &snapshot, Some(&affected));
        Ok::<_, String>(snapshot)
    })
    .await?
}

#[tauri::command]
pub async fn install_extension(app: AppHandle, id: String) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let (snapshot, affected) = {
            let mut prefs = guard(&state.prefs);
            let added = crate::core::extensions::install(&mut prefs, &id)?;
            let affected = affected_feature_ids(&id, added);
            (prefs.clone(), affected)
        };
        write_prefs(&state.root, &snapshot)?;
        arm_dismiss(&state);
        sync_feature_side_effects(&handle, &state.root, &snapshot, Some(&affected));
        Ok::<_, String>(snapshot)
    })
    .await?
}

#[tauri::command]
pub async fn uninstall_extension(app: AppHandle, id: String) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let snapshot = {
            let mut prefs = guard(&state.prefs);
            crate::core::extensions::uninstall(&mut prefs, &id)?;
            prefs.clone()
        };
        write_prefs(&state.root, &snapshot)?;
        arm_dismiss(&state);
        let affected = [id];
        sync_feature_side_effects(&handle, &state.root, &snapshot, Some(&affected));
        Ok::<_, String>(snapshot)
    })
    .await?
}

#[tauri::command]
pub fn get_extension_setting(
    state: State<'_, AppState>,
    ext_id: String,
    key: String,
    public_only: Option<bool>,
) -> Option<serde_json::Value> {
    let prefs = guard(&state.prefs);
    if public_only.unwrap_or(true) {
        crate::core::extensions::read_public_setting(&prefs, &ext_id, &key)
    } else {
        crate::core::extensions::read_setting(&prefs, &ext_id, &key)
    }
}

#[tauri::command]
pub fn set_extension_setting(
    app: AppHandle,
    state: State<'_, AppState>,
    ext_id: String,
    key: String,
    value: serde_json::Value,
) -> Result<WindowPrefs, String> {
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        crate::core::extensions::write_setting(&mut prefs, &ext_id, &key, value.clone())?;
        prefs.clone()
    };
    write_prefs(&state.root, &snapshot)?;
    if ext_id == "dictation" && key == "doubleTapLock" {
        crate::features::dictation::hotkey::set_double_tap_lock(snapshot.dictation.double_tap_lock);
    }
    let _ = app.emit(
        "extension-setting-changed",
        serde_json::json!({
            "extId": ext_id,
            "key": key,
            "value": value,
        }),
    );
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_taskbar_shown(app: AppHandle, value: bool) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    let snapshot = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let (before, eff_before, eff_next) = {
            let prefs = guard(&state.prefs);
            (
                prefs.taskbar_shown,
                crate::shell::effective_taskbar_shown(&prefs),
                !prefs.features.on("taskbar") || value,
            )
        };
        taskbar::set_visible(&state.root, eff_next)?;
        let snapshot = {
            let mut prefs = guard(&state.prefs);
            prefs.taskbar_shown = value;
            prefs.clone()
        };
        if let Err(err) = write_prefs(&state.root, &snapshot) {
            let _ = taskbar::set_visible(&state.root, eff_before);
            guard(&state.prefs).taskbar_shown = before;
            return Err(err);
        }
        Ok(snapshot)
    })
    .await??;
    let handle = app.clone();
    let snap_for_sync = snapshot.clone();
    crate::shell::run_on_main(&app, move || dock::sync(&handle, &snap_for_sync)).await?;
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_win_menu(app: AppHandle, value: bool) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    let (eff_next, snapshot) = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let (before, eff_before, eff_next) = {
            let prefs = guard(&state.prefs);
            (
                prefs.win_menu,
                crate::shell::effective_block_win_menu(&prefs),
                prefs.features.on("taskbar") && !value,
            )
        };
        if eff_before != eff_next {
            winkey::set_blocked(eff_next)?;
        }
        let snapshot = {
            let mut prefs = guard(&state.prefs);
            prefs.win_menu = value;
            prefs.clone()
        };
        if let Err(err) = write_prefs(&state.root, &snapshot) {
            if eff_before != eff_next {
                let _ = winkey::set_blocked(eff_before);
            }
            guard(&state.prefs).win_menu = before;
            return Err(err);
        }
        Ok::<_, String>((eff_next, snapshot))
    })
    .await??;
    if !eff_next {
        let handle = app.clone();
        crate::shell::post_to_main(&app, move || dock::start_menu::close(&handle));
    } else {
        dock::start_menu::warmup(app.clone());
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn pick_obsidian_folder() -> Result<Option<String>, String> {
    crate::shell::off_ui(crate::features::screenshot::pick_folder_dialog_blocking).await?
}

#[tauri::command]
pub fn set_obsidian_path(state: State<'_, AppState>, path: String) -> Result<WindowPrefs, String> {
    let trimmed = path.trim().to_string();
    if !trimmed.is_empty() {
        let root = std::path::Path::new(&trimmed);
        if !root.is_dir() {
            return Err(format!("Папка не найдена: {trimmed}"));
        }
    }
    let mut prefs = guard(&state.prefs);
    prefs.obsidian_path = trimmed;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_obsidian_append_last(
    state: State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.obsidian_append_last = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_ups_link(
    app: AppHandle,
    state: State<'_, AppState>,
    link: UpsLink,
) -> Result<WindowPrefs, String> {
    let normalized = crate::features::ups::normalize_ups_link(link)?;
    let poll_ms = normalized.poll_ms;
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        prefs.ups = normalized;
        let snapshot = prefs.clone();
        write_prefs(&state.root, &snapshot)?;
        snapshot
    };
    let _ = app.emit("ups-link", poll_ms);
    crate::features::ups::wake(&app);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_ups_show_temperature(
    state: State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.ups_show_temperature = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_load_color_apps(
    state: State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.load_color_apps = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_panel_ignored_ports(
    app: AppHandle,
    state: State<'_, AppState>,
    ports: Vec<String>,
) -> Result<WindowPrefs, String> {
    let normalized = normalize_ignored_ports(ports);
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        prefs.panel_ignored_ports = normalized;
        let snapshot = prefs.clone();
        write_prefs(&state.root, &snapshot)?;
        snapshot
    };
    if let Some(panel) = app.try_state::<PanelState>() {
        panel.resync.store(true, Ordering::SeqCst);
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn app_status(state: State<'_, AppState>) -> AppStatus {
    AppStatus {
        shortcut_error: guard(&state.shortcut_error).clone(),
    }
}

pub(crate) fn clear_data_dir(root: &std::path::Path) -> Result<(), String> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("Не удалось открыть папку данных: {err}")),
    };
    let mut first_error: Option<String> = None;
    for entry in entries {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let res = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if let Err(err) = res {
            if err.kind() != std::io::ErrorKind::NotFound && first_error.is_none() {
                first_error = Some(format!("Не удалось удалить {}: {err}", path.display()));
            }
        }
    }
    if let Some(err) = first_error {
        return Err(err);
    }
    Ok(())
}

#[tauri::command]
pub async fn reset_all_data(app: AppHandle) -> Result<(), String> {
    let _ = crate::shell::off_ui(|| autostart::apply(false)).await;
    let shutdown_handle = app.clone();
    crate::shell::run_on_main(&app, move || crate::shell::shutdown_all(&shutdown_handle)).await?;
    let clear_handle = app.clone();
    crate::shell::off_ui(move || {
        let state = clear_handle.state::<AppState>();
        clear_data_dir(&state.root)?;
        *guard(&state.prefs) = WindowPrefs::default();
        Ok::<_, String>(())
    })
    .await??;
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        handle.restart();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        affected_feature_ids, clear_data_dir, normalize_ignored_ports, side_effect_matches,
    };
    use crate::core::models::WindowPrefs;

    #[test]
    fn clear_data_dir_removes_files_and_nested_dirs() {
        let dir = std::env::temp_dir().join(format!(
            "lumen-clear-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("window.json"), b"{}").unwrap();
        std::fs::write(dir.join("images").join("clip.png"), b"png").unwrap();

        clear_data_dir(&dir).unwrap();

        assert!(dir.exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_data_dir_ignores_missing_dir() {
        let dir = std::env::temp_dir().join("lumen-clear-nonexistent-dir-999999");
        clear_data_dir(&dir).unwrap();
    }

    #[test]
    fn panel_ignored_ports_are_trimmed_uppercased_deduped_and_capped() {
        let mut raw = vec![
            " com3 ".to_string(),
            "".to_string(),
            "   ".to_string(),
            "COM3".to_string(),
            "com10".to_string(),
        ];
        for i in 1..=20 {
            raw.push(format!("com{}", 100 + i));
        }
        let normalized = normalize_ignored_ports(raw);
        assert_eq!(normalized.len(), 16);
        assert_eq!(normalized[0], "COM3");
        assert_eq!(normalized[1], "COM10");
        assert_eq!(normalized[2], "COM101");
        assert_eq!(normalized[15], "COM114");
    }

    #[test]
    fn install_debug_and_second_extension_scopes_side_effects() {
        let mut prefs = WindowPrefs::default();
        let added_debug = crate::core::extensions::install(&mut prefs, "debug").unwrap();
        assert_eq!(added_debug, vec!["debug".to_string()]);
        let affected_debug = affected_feature_ids("debug", added_debug);
        assert_eq!(affected_debug, vec!["debug".to_string()]);
        assert!(side_effect_matches(Some(&affected_debug), "debug"));
        assert!(!side_effect_matches(Some(&affected_debug), "taskbar"));
        assert!(!side_effect_matches(Some(&affected_debug), "zones"));
        assert!(!side_effect_matches(Some(&affected_debug), "hud"));

        let added_notes = crate::core::extensions::install(&mut prefs, "notes").unwrap();
        assert_eq!(added_notes, vec!["notes".to_string()]);
        let affected_notes = affected_feature_ids("notes", added_notes);
        assert!(side_effect_matches(Some(&affected_notes), "notes"));
        assert!(!side_effect_matches(Some(&affected_notes), "taskbar"));
        assert!(!side_effect_matches(Some(&affected_notes), "zones"));
        assert!(!side_effect_matches(Some(&affected_notes), "hud"));

        assert!(prefs.is_active("debug"));
        assert!(prefs.is_active("notes"));
        assert!(side_effect_matches(None, "taskbar"));
    }
}
