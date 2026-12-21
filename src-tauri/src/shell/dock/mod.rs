//! Свой тулбар на месте панели Windows.
//! Окно `dock` показывается только когда панель Windows скрыта и тулбар включён.
//! Это не окно: без подписи, не в панели задач и не сворачивается по Win+D.
//! Календарь, сеть и звук здесь только значки: выезжающие панели не делаем.

pub mod commands;
pub mod editor;
pub mod flyout;
pub mod icons;
pub mod lang;
pub mod layout;
pub mod modules;
pub mod notifications;
pub mod pins;
pub mod preview_win;
pub mod profiles;
pub mod quick;
pub mod reveal_overlay;
pub mod start_menu;
pub mod start_menu_catalog;
pub mod tray;
pub mod tray_drag;
pub mod win32;
pub mod windows;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{window::Color, AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub(crate) use icons::icon_at;
pub(crate) use win32::{parent_pid, process_path};

use crate::core::models::{DockPrefs, WindowPrefs};
use layout::dock_visible;
use win32::{arm_hotzone, hide_dock_window, place_dock, remembered_size, settle, show_placed};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DockAppWindow {
    pub hwnd: String,
    pub title: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockApp {
    pub hwnd: String,
    pub title: String,
    pub icon: String,
    pub active: bool,
    /// Ярлык закреплённой кнопки без открытого окна.
    #[serde(default)]
    pub launch: String,
    /// Устойчивый ключ для порядка кнопок (`pin:<id>`, `group:<key>` или `hwnd:<id>`).
    #[serde(default)]
    pub order_key: String,
    /// Все окна в группе (в порядке открытия).
    #[serde(default)]
    pub windows: Vec<DockAppWindow>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockTray {
    pub id: String,
    pub tip: String,
    pub icon: String,
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockAppMenuInfo {
    pub order_key: String,
    pub title: String,
    pub icon: String,
    pub running: bool,
    pub pinned: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub can_launch: bool,
    pub can_run_as_admin: bool,
    pub can_open_location: bool,
    pub can_pin: bool,
    #[serde(default)]
    pub window_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockSnapshot {
    pub apps: Vec<DockApp>,
    pub tray: Vec<DockTray>,
    pub lang: String,
    pub online: bool,
    pub volume: u8,
    pub muted: bool,
    pub mic_available: bool,
    pub mic_muted: bool,
    pub accent: String,
    pub fullscreen: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockLive {
    pub(crate) taskbar_shown: bool,
    pub(crate) dock: DockPrefs,
    pub(crate) shell_layout: Option<serde_json::Value>,
    pub(crate) sensors_enabled: bool,
    pub(crate) phone_enabled: bool,
    pub(crate) media_enabled: bool,
    pub(crate) prayer_enabled: bool,
    pub(crate) weather_enabled: bool,
    pub(crate) ups_enabled: bool,
    pub(crate) fullscreen: bool,
}

pub(crate) static ORDER: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub(crate) static SHOWN: AtomicBool = AtomicBool::new(false);
pub(crate) static EPOCH: AtomicU64 = AtomicU64::new(0);
pub(crate) static REVEALED: AtomicBool = AtomicBool::new(true);
pub(crate) static SLIDE_GEN: AtomicU64 = AtomicU64::new(0);
pub(crate) static HIDE_GEN: AtomicU64 = AtomicU64::new(0);
pub(crate) static ARMED: AtomicBool = AtomicBool::new(false);
pub(crate) static DOCK_HWND: AtomicIsize = AtomicIsize::new(0);
pub(crate) static RESTORING: AtomicBool = AtomicBool::new(false);
pub(crate) static APP_DRAGGING: AtomicBool = AtomicBool::new(false);

pub(crate) const APPS_LABEL: &str = "dock";
pub(crate) const TOOLS_LABEL: &str = "dock-tools";
pub(crate) const SENSORS_LABEL: &str = "dock-sensors";
pub(crate) const FLYOUT_LABEL: &str = "dock-flyout";
pub(crate) const START_LABEL: &str = "start-menu";

#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) w: i32,
    pub(crate) h: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct Placed {
    pub(crate) scale: f64,
    pub(crate) logical_w: f64,
    pub(crate) logical_h: f64,
    pub(crate) rest_x: i32,
    pub(crate) rest_y: i32,
    pub(crate) rest_w: i32,
    pub(crate) rest_h: i32,
    pub(crate) margin_px: i32,
    pub(crate) peek_px: i32,
    pub(crate) mon_x: i32,
    pub(crate) mon_y: i32,
    pub(crate) mon_w: i32,
    pub(crate) mon_h: i32,
    pub(crate) zone_px: i32,
    pub(crate) zone_width_pct: u32,
    /// 0 низ, 1 верх, 2 лево, 3 право.
    pub(crate) edge: u8,
    pub(crate) bounds: Bounds,
}

pub(crate) fn placed_map() -> &'static Mutex<HashMap<String, Placed>> {
    static MAP: OnceLock<Mutex<HashMap<String, Placed>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn place_seqs() -> &'static Mutex<HashMap<String, u64>> {
    static MAP: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn hwnd_labels() -> &'static Mutex<HashMap<isize, String>> {
    static MAP: OnceLock<Mutex<HashMap<isize, String>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn placed_get(label: &str) -> Option<Placed> {
    placed_map()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .get(label)
        .copied()
}

pub(crate) fn placed_set(label: &str, slot: Placed) {
    placed_map()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .insert(label.to_string(), slot);
}

pub(crate) fn placed_remove(label: &str) {
    placed_map()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .remove(label);
}

fn ensure_sensors_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(existing) = app.get_webview_window(SENSORS_LABEL) {
        return Some(existing);
    }
    let win = WebviewWindowBuilder::new(app, SENSORS_LABEL, WebviewUrl::App("index.html?dock=1".into()))
        .title("")
        .inner_size(380.0, 52.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(false)
        .visible(false)
        .shadow(false)
        .disable_drag_drop_handler()
        .build()
        .ok()?;
    let _ = win.set_background_color(Some(Color(0, 0, 0, 0)));
    let handle = app.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Some(window) = handle.get_webview_window(SENSORS_LABEL) {
                let _ = window.hide();
            }
        }
    });
    Some(win)
}

pub(crate) fn sensors_dock_visible(prefs: &WindowPrefs) -> bool {
    let taskbar_shown = crate::shell::effective_taskbar_shown(prefs);
    dock_visible(taskbar_shown, prefs.dock.enabled)
        && prefs.dock.sensors
        && prefs.features.on("sensors")
}

pub(crate) fn icon_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Clone, Debug)]
pub(crate) struct TrayTarget {
    pub(crate) hwnd: usize,
    pub(crate) callback: u32,
    pub(crate) uid: u32,
    pub(crate) version: u32,
    pub(crate) pref_key: String,
    pub(crate) guid: Option<String>,
    pub(crate) exe_path: Option<String>,
    pub(crate) uia_tip: Option<String>,
    pub(crate) uia_overflow: bool,
}

pub(crate) fn tray_slot() -> &'static Mutex<HashMap<String, TrayTarget>> {
    static CACHE: OnceLock<Mutex<HashMap<String, TrayTarget>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Clone, Debug)]
pub(crate) struct AppTarget {
    pub(crate) order_key: String,
    pub(crate) hwnd: Option<usize>,
    pub(crate) hwnds: Vec<usize>,
    pub(crate) title: String,
    pub(crate) icon: String,
    pub(crate) exe_path: Option<String>,
    pub(crate) lnk_path: Option<String>,
    pub(crate) pinned: bool,
    pub(crate) custom_pin: bool,
}

pub(crate) fn app_slot() -> &'static Mutex<HashMap<String, AppTarget>> {
    static CACHE: OnceLock<Mutex<HashMap<String, AppTarget>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn sync(app: &AppHandle, prefs: &WindowPrefs) {
    if !ARMED.swap(true, Ordering::SeqCst) && prefs.dock.auto_hide {
        REVEALED.store(false, Ordering::SeqCst);
    }
    let taskbar_shown = crate::shell::effective_taskbar_shown(prefs);
    let show = dock_visible(taskbar_shown, prefs.dock.enabled) && !editor::is_open();
    let fresh = show && !SHOWN.swap(true, Ordering::SeqCst);
    if !show && SHOWN.swap(false, Ordering::SeqCst) {
        EPOCH.fetch_add(1, Ordering::SeqCst);
    }
    if show {
        tray::ensure_started();
        if !prefs.dock.preview {
            preview_win::hide_now();
        }
    } else {
        preview_win::hide_now();
        tray_drag::cancel();
        APP_DRAGGING.store(false, Ordering::SeqCst);
        tray::stop();
        flyout::close_immediate(app);
    }
    let has_shell_layout = prefs.shell_layout.is_some();
    let show_sensors =
        !has_shell_layout && show && prefs.dock.sensors && prefs.features.on("sensors");
    for label in [APPS_LABEL, TOOLS_LABEL] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        if show {
            let (width, _) = remembered_size(label, prefs.dock.height);
            let height = prefs.dock.height as f64;
            if place_dock(&window, &prefs.dock, width, height, prefs.shell_layout.as_ref()).is_some() {
                show_placed(app, &window);
            }
        } else {
            hide_dock_window(&window);
        }
    }
    if show_sensors {
        if let Some(window) = ensure_sensors_window(app) {
            let (width, _) = remembered_size(SENSORS_LABEL, prefs.dock.height);
            let height = prefs.dock.height as f64;
            if place_dock(&window, &prefs.dock, width, height, prefs.shell_layout.as_ref()).is_some() {
                show_placed(app, &window);
            }
        }
    } else if let Some(window) = app.get_webview_window(SENSORS_LABEL) {
        placed_remove(SENSORS_LABEL);
        hide_dock_window(&window);
        let _ = window.destroy();
    }
    modules::sync_toolbar_modules(app, prefs, show);
    if !prefs.dock.auto_hide {
        reveal_overlay::hide();
    }
    if fresh {
        let epoch = EPOCH.fetch_add(1, Ordering::SeqCst) + 1;
        settle(app.clone(), epoch);
    }
    arm_hotzone(app);
    if show && prefs.dock.auto_hide {
        reveal_overlay::raise_if_visible();
    }
    let live = DockLive {
        taskbar_shown,
        dock: prefs.dock.clone(),
        shell_layout: prefs.shell_layout.clone(),
        sensors_enabled: prefs.features.on("sensors"),
        phone_enabled: prefs.features.on("phone"),
        media_enabled: prefs.features.on("media"),
        prayer_enabled: prefs.features.on("prayer"),
        weather_enabled: prefs.features.on("weather"),
        ups_enabled: prefs.features.on("ups"),
        fullscreen: win32::foreground_covers(),
    };
    let _ = app.emit("dock-prefs", &live);
    for label in [APPS_LABEL, TOOLS_LABEL, SENSORS_LABEL, FLYOUT_LABEL, START_LABEL] {
        if let Some(dock) = app.get_webview_window(label) {
            let _ = dock.emit("dock-prefs", &live);
        }
    }
    for mod_label in modules::all_active_module_labels() {
        if let Some(dock) = app.get_webview_window(&mod_label) {
            let _ = dock.emit("dock-prefs", &live);
        }
    }
}
