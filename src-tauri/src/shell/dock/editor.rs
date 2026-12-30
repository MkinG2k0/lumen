//! Полноэкранный оверлей-редактор тулбара и меню «Пуск» (`dock-editor`).

pub(crate) mod native_preview;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{
    window::Color, AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindowBuilder,
};

use super::win32::dock_monitor;
use super::{
    flyout, modules, preview_win, reveal_overlay, start_menu, APPS_LABEL, EPOCH, HIDE_GEN,
    SENSORS_LABEL, SHOWN, SLIDE_GEN, TOOLS_LABEL,
};
use crate::core::models::{DockPrefs, PrayerPrefs, StartMenuPrefs, WeatherPrefs, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::shell::window;

pub const EDITOR_LABEL: &str = "dock-editor";

static EDITOR_OPEN: AtomicBool = AtomicBool::new(false);

pub fn is_open() -> bool {
    EDITOR_OPEN.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellEditorBoot {
    pub dock: DockPrefs,
    pub start_menu: StartMenuPrefs,
    pub shell_layout: Option<serde_json::Value>,
    pub prayer: PrayerPrefs,
    pub weather: WeatherPrefs,
    pub monitor_width: f64,
    pub monitor_height: f64,
    pub monitor_scale: f64,
    pub features: HashMap<String, bool>,
}

fn target_monitor_geometry(app: &AppHandle, monitor_pref: &str) -> (i32, i32, u32, u32, f64) {
    let probe = app
        .get_webview_window(EDITOR_LABEL)
        .or_else(|| app.get_webview_window(APPS_LABEL))
        .or_else(|| app.get_webview_window("main"));
    if let Some(win) = probe {
        if let Some(mon) = dock_monitor(&win, monitor_pref) {
            let pos = mon.position();
            let size = mon.size();
            let scale = mon.scale_factor().max(0.5);
            return (pos.x, pos.y, size.width.max(320), size.height.max(240), scale);
        }
    }
    (0, 0, 1920, 1080, 1.0)
}

#[tauri::command]
pub fn dock_editor_boot(app: AppHandle, state: State<'_, AppState>) -> ShellEditorBoot {
    let prefs = guard(&state.prefs).clone();
    let (_, _, mw, mh, scale) = target_monitor_geometry(&app, &prefs.dock.monitor);
    let mut features = HashMap::new();
    for (id, on) in prefs.features.rows() {
        features.insert(id, on);
    }
    ShellEditorBoot {
        dock: prefs.dock,
        start_menu: prefs.start_menu,
        shell_layout: prefs.shell_layout,
        prayer: prefs.prayer,
        weather: prefs.weather,
        monitor_width: (mw as f64 / scale).round(),
        monitor_height: (mh as f64 / scale).round(),
        monitor_scale: scale,
        features,
    }
}

#[tauri::command]
pub async fn dock_editor_open(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || -> Result<(), String> {
        let state = handle.state::<AppState>();
        let prefs_snapshot = guard(&state.prefs).clone();
        let (mx, my, mw, mh, _scale) = target_monitor_geometry(&handle, &prefs_snapshot.dock.monitor);

        EDITOR_OPEN.store(true, Ordering::SeqCst);
        native_preview::clear_sources();
        SHOWN.store(false, Ordering::SeqCst);
        EPOCH.fetch_add(1, Ordering::SeqCst);
        SLIDE_GEN.fetch_add(1, Ordering::SeqCst);
        HIDE_GEN.fetch_add(1, Ordering::SeqCst);

        // Полностью скрываем живые окна тулбара, оверлеев и «Пуска» на время редактирования
        flyout::close_immediate(&handle);
        preview_win::hide_now();
        reveal_overlay::hide();
        start_menu::hide_immediate(&handle);
        modules::hide_all_modules(&handle);
        super::native_bar::sync(&handle, &prefs_snapshot, false);
        for label in [APPS_LABEL, TOOLS_LABEL, SENSORS_LABEL] {
            if let Some(win) = handle.get_webview_window(label) {
                let _ = win.hide();
            }
        }

        let win = if let Some(existing) = handle.get_webview_window(EDITOR_LABEL) {
            existing
        } else {
            let built = WebviewWindowBuilder::new(
                &handle,
                EDITOR_LABEL,
                WebviewUrl::App("index.html?dock-editor=1".into()),
            )
            .title("Конструктор тулбара и меню «Пуск»")
            .decorations(false)
            .transparent(true)
            .background_color(Color(0, 0, 0, 0))
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .focusable(true)
            .visible(false)
            .build()
            .map_err(|e| format!("Не удалось открыть редактор: {e}"))?;

            let close_handle = handle.clone();
            built.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    close_inner(&close_handle);
                }
            });
            built
        };

        let _ = win.set_background_color(Some(Color(0, 0, 0, 0)));
        let _ = win.set_size(PhysicalSize::new(mw, mh));
        let _ = win.set_position(PhysicalPosition::new(mx, my));
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.emit("dock-editor-opened", ());
        Ok(())
    })
    .await?
}

pub(crate) fn close_inner(app: &AppHandle) {
    EDITOR_OPEN.store(false, Ordering::SeqCst);
    native_preview::clear_sources();
    if let Some(win) = app.get_webview_window(EDITOR_LABEL) {
        let _ = win.hide();
        let _ = win.destroy();
    }
    if let Some(state) = app.try_state::<AppState>() {
        let prefs = guard(&state.prefs).clone();
        super::sync(app, &prefs);
    }
}

#[tauri::command]
pub async fn dock_editor_close(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        close_inner(&handle);
    })
    .await
}

#[tauri::command]
pub async fn set_shell_layout(
    app: AppHandle,
    shell_layout: serde_json::Value,
    dock: Option<DockPrefs>,
    start_menu: Option<StartMenuPrefs>,
    prayer_show_in_toolbar: Option<bool>,
    weather_show_in_toolbar: Option<bool>,
) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    let snapshot = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let snapshot = {
            let mut prefs = guard(&state.prefs);
            prefs.shell_layout = Some(shell_layout);
            if let Some(next_dock) = dock {
                prefs.dock = next_dock.clamped();
            }
            if let Some(next_sm) = start_menu {
                prefs.start_menu = next_sm.clamped();
            }
            if let Some(show_prayer) = prayer_show_in_toolbar {
                prefs.prayer.show_in_toolbar = show_prayer;
            }
            if let Some(show_weather) = weather_show_in_toolbar {
                prefs.weather.show_in_toolbar = show_weather;
            }
            prefs.clone()
        };
        window::write_prefs(&state.root, &snapshot)?;
        Ok::<WindowPrefs, String>(snapshot)
    })
    .await??;

    let emit_app = app.clone();
    let emit_snap = snapshot.clone();
    crate::shell::run_on_main(&app, move || {
        let _ = emit_app.emit("shell-layout", &emit_snap.shell_layout);
        let _ = emit_app.emit("start-menu-prefs", &emit_snap.start_menu);
        if let Some(sm) = emit_app.get_webview_window(super::START_LABEL) {
            let _ = sm.emit("start-menu-prefs", &emit_snap.start_menu);
            let _ = sm.emit("shell-layout", &emit_snap.shell_layout);
        }
        if !is_open() {
            super::sync(&emit_app, &emit_snap);
        }
    })
    .await?;

    Ok(snapshot)
}
