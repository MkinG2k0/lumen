use std::path::Path;
use std::time::{Duration, Instant};

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, ShortcutState};

use crate::models::{Features, WindowPrefs};
use crate::paste::{input_anchor, remember_paste_target};
use crate::state::{guard, AppState};
use windows::Win32::Foundation::RECT;

pub fn load_prefs(root: &Path) -> WindowPrefs {
    std::fs::read(root.join("window.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_prefs(root: &Path, prefs: &WindowPrefs) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(prefs).map_err(|err| err.to_string())?;
    std::fs::write(root.join("window.json"), bytes).map_err(|err| err.to_string())
}

fn store_geometry(window: &WebviewWindow, prefs: &mut WindowPrefs) {
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    if let Ok(pos) = window.outer_position() {
        prefs.x = Some(pos.x as f64 / scale);
        prefs.y = Some(pos.y as f64 / scale);
    }
    if let Ok(size) = window.outer_size() {
        let width = size.width as f64 / scale;
        let height = size.height as f64 / scale;
        if width >= 200.0 && height >= 200.0 {
            prefs.w = Some(width);
            prefs.h = Some(height);
        }
    }
}

fn clamp_on_screen(window: &WebviewWindow, x: f64, y: f64, width: f64, height: f64) -> (f64, f64) {
    let Ok(monitors) = window.available_monitors() else {
        return (x, y);
    };
    let mut fallback: Option<(f64, f64, f64, f64)> = None;
    for monitor in monitors {
        let scale = monitor.scale_factor().max(0.5);
        let pos = monitor.position();
        let size = monitor.size();
        let left = pos.x as f64 / scale;
        let top = pos.y as f64 / scale;
        let right = left + size.width as f64 / scale;
        let bottom = top + size.height as f64 / scale;
        if fallback.is_none() {
            fallback = Some((left, top, right, bottom));
        }
        let cx = x + width / 2.0;
        let cy = y + 24.0;
        if cx >= left && cx < right && cy >= top && cy < bottom {
            let next_x = x.clamp(left, (right - width).max(left));
            let next_y = y.clamp(top, (bottom - height).max(top));
            return (next_x, next_y);
        }
    }
    let Some((left, top, right, bottom)) = fallback else {
        return (x, y);
    };
    (
        x.clamp(left, (right - width).max(left)),
        y.clamp(top, (bottom - height).max(top)),
    )
}

fn covers_monitor(window: &WebviewWindow) -> bool {
    let Ok(size) = window.outer_size() else {
        return false;
    };
    let Ok(monitors) = window.available_monitors() else {
        return false;
    };
    monitors.into_iter().any(|monitor| {
        let monitor_size = monitor.size();
        size.width + 8 >= monitor_size.width && size.height + 8 >= monitor_size.height
    })
}

fn restore(window: &WebviewWindow, prefs: &WindowPrefs) {
    let mut width = 460.0;
    let mut height = 640.0;
    if let (Some(saved_w), Some(saved_h)) = (prefs.w, prefs.h) {
        width = saved_w.clamp(420.0, 1600.0);
        height = saved_h.clamp(520.0, 1600.0);
        let _ = window.set_size(LogicalSize::new(width, height));
    } else if let Ok(size) = window.outer_size() {
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        width = size.width as f64 / scale;
        height = size.height as f64 / scale;
    }
    let (Some(x), Some(y)) = (prefs.x, prefs.y) else {
        return;
    };
    let (x, y) = clamp_on_screen(window, x, y, width, height);
    let _ = window.set_position(LogicalPosition::new(x, y));
}

fn arm_dismiss(state: &AppState) {
    let prefs = guard(&state.prefs).clone();
    let mode = guard(&state.open_mode).clone();
    *guard(&state.dismiss_on_blur) = !prefs.pinned && (prefs.close_outside || mode == "clipboard");
}

fn logical_size(window: &WebviewWindow) -> (f64, f64) {
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    window
        .outer_size()
        .map(|outer| (outer.width as f64 / scale, outer.height as f64 / scale))
        .unwrap_or((460.0, 640.0))
}

fn home_origin(window: &WebviewWindow, width: f64, height: f64) -> Option<(f64, f64)> {
    let cursor = window.cursor_position().ok()?;
    let monitors = window.available_monitors().ok()?;
    let monitor = monitors.into_iter().find(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        cursor.x >= pos.x as f64
            && cursor.x < pos.x as f64 + size.width as f64
            && cursor.y >= pos.y as f64
            && cursor.y < pos.y as f64 + size.height as f64
    })?;
    let scale = monitor.scale_factor().max(0.5);
    let monitor_size = monitor.size();
    let pos = monitor.position();
    let left = pos.x as f64 / scale;
    let top = pos.y as f64 / scale;
    let right = left + monitor_size.width as f64 / scale;
    let bottom = top + monitor_size.height as f64 / scale;
    let x = left + (monitor_size.width as f64 / scale - width) / 2.0;
    let y = top + 16.0;
    Some((
        x.clamp(left, (right - width).max(left)),
        y.clamp(top, (bottom - height).max(top)),
    ))
}

fn snap_home(window: &WebviewWindow) -> Option<(f64, f64)> {
    let (width, height) = logical_size(window);
    let (x, y) = home_origin(window, width, height)?;
    let _ = window.set_position(LogicalPosition::new(x, y));
    Some((x, y))
}

fn dock_home(window: &WebviewWindow, prefs: &WindowPrefs) {
    let (width, height) = match (prefs.w, prefs.h) {
        (Some(w), Some(h)) => {
            let width = w.clamp(420.0, 1600.0);
            let height = h.clamp(520.0, 1600.0);
            let _ = window.set_size(LogicalSize::new(width, height));
            (width, height)
        }
        _ => logical_size(window),
    };
    if let Some((x, y)) = home_origin(window, width, height) {
        let _ = window.set_position(LogicalPosition::new(x, y));
    } else {
        place(window);
    }
}

pub fn place(window: &WebviewWindow) {
    let Ok(cursor) = window.cursor_position() else {
        return;
    };
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    let monitor = monitors.into_iter().find(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        cursor.x >= pos.x as f64
            && cursor.x < pos.x as f64 + size.width as f64
            && cursor.y >= pos.y as f64
            && cursor.y < pos.y as f64 + size.height as f64
    });
    let Some(monitor) = monitor else {
        return;
    };
    let scale = monitor.scale_factor();
    let size = monitor.size();
    let pos = monitor.position();
    let width = 460.0_f64;
    let height = ((size.height as f64 / scale) - 48.0).clamp(520.0, 700.0);
    let x = pos.x as f64 / scale + (size.width as f64 / scale - width) / 2.0;
    let y = pos.y as f64 / scale + 16.0;
    let _ = window.set_size(LogicalSize::new(width, height));
    let _ = window.set_position(LogicalPosition::new(x, y));
}

pub fn place_near_input(window: &WebviewWindow) {
    let Some(anchor) = input_anchor() else {
        place_near_cursor(window);
        return;
    };
    place_near_rect(window, anchor);
}

fn place_near_rect(window: &WebviewWindow, anchor: RECT) {
    let center_x = (anchor.left + anchor.right) as f64 / 2.0;
    let center_y = (anchor.top + anchor.bottom) as f64 / 2.0;
    let Ok(monitors) = window.available_monitors() else {
        place(window);
        return;
    };
    let monitor = monitors.into_iter().find(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        center_x >= pos.x as f64
            && center_x < pos.x as f64 + size.width as f64
            && center_y >= pos.y as f64
            && center_y < pos.y as f64 + size.height as f64
    });
    let Some(monitor) = monitor else {
        place_near_cursor(window);
        return;
    };
    let scale = monitor.scale_factor();
    let size = monitor.size();
    let pos = monitor.position();
    let width = 420.0_f64;
    let height = ((size.height as f64 / scale) - 80.0).clamp(420.0, 560.0);
    let margin = 12.0;
    let gap = 8.0;
    let work_left = pos.x as f64 / scale;
    let work_top = pos.y as f64 / scale;
    let work_right = work_left + size.width as f64 / scale;
    let work_bottom = work_top + size.height as f64 / scale;
    let field_left = anchor.left as f64 / scale;
    let field_top = anchor.top as f64 / scale;
    let field_right = anchor.right as f64 / scale;
    let field_bottom = anchor.bottom as f64 / scale;
    let mut x = field_left;
    let mut y = field_bottom + gap;
    if y + height > work_bottom - margin {
        y = field_top - height - gap;
    }
    if y < work_top + margin {
        y = field_top;
        x = field_right + gap;
        if x + width > work_right - margin {
            x = field_left - width - gap;
        }
    }
    x = x.clamp(
        work_left + margin,
        (work_right - width - margin).max(work_left + margin),
    );
    y = y.clamp(
        work_top + margin,
        (work_bottom - height - margin).max(work_top + margin),
    );
    let _ = window.set_size(LogicalSize::new(width, height));
    let _ = window.set_position(LogicalPosition::new(x, y));
}

pub fn place_near_cursor(window: &WebviewWindow) {
    let Ok(cursor) = window.cursor_position() else {
        place(window);
        return;
    };
    let Ok(monitors) = window.available_monitors() else {
        place(window);
        return;
    };
    let monitor = monitors.into_iter().find(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        cursor.x >= pos.x as f64
            && cursor.x < pos.x as f64 + size.width as f64
            && cursor.y >= pos.y as f64
            && cursor.y < pos.y as f64 + size.height as f64
    });
    let Some(monitor) = monitor else {
        place(window);
        return;
    };
    let scale = monitor.scale_factor();
    let size = monitor.size();
    let pos = monitor.position();
    let width = 420.0_f64;
    let height = ((size.height as f64 / scale) - 80.0).clamp(420.0, 560.0);
    let margin = 12.0;
    let left = pos.x as f64 / scale;
    let top = pos.y as f64 / scale;
    let right = left + size.width as f64 / scale;
    let bottom = top + size.height as f64 / scale;
    let cursor_x = cursor.x / scale;
    let cursor_y = cursor.y / scale;
    let mut x = cursor_x + 14.0;
    let mut y = cursor_y + 18.0;
    if x + width > right - margin {
        x = cursor_x - width - 14.0;
    }
    if y + height > bottom - margin {
        y = cursor_y - height - 18.0;
    }
    x = x.clamp(left + margin, (right - width - margin).max(left + margin));
    y = y.clamp(top + margin, (bottom - height - margin).max(top + margin));
    let _ = window.set_size(LogicalSize::new(width, height));
    let _ = window.set_position(LogicalPosition::new(x, y));
}

pub fn hide_on_blur(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if guard(&state.prefs).pinned {
        return;
    }
    if !*guard(&state.dismiss_on_blur) || Instant::now() < *guard(&state.blur_after) {
        return;
    }
    if guard(&state.capture).is_some() {
        return;
    }
    *guard(&state.dismiss_on_blur) = false;
    hide_main(app);
}

pub fn remember(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if guard(&state.capture).is_some() || covers_monitor(&window) {
        return;
    }
    let mut prefs = guard(&state.prefs);
    store_geometry(&window, &mut prefs);
    let snapshot = prefs.clone();
    drop(prefs);
    let _ = write_prefs(&state.root, &snapshot);
}

pub fn hide_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Some(state) = app.try_state::<AppState>() {
        let capturing = guard(&state.capture).is_some();
        let pinned = guard(&state.prefs).pinned;
        let mode = guard(&state.open_mode).clone();
        if !capturing && (pinned || mode != "clipboard") {
            let mut prefs = guard(&state.prefs);
            store_geometry(&window, &mut prefs);
            let snapshot = prefs.clone();
            drop(prefs);
            let _ = write_prefs(&state.root, &snapshot);
        }
    }
    let _ = window.hide();
}

fn clipboard_blocked(app: &AppHandle, mode: &str) -> bool {
    mode == "clipboard"
        && app
            .try_state::<AppState>()
            .is_some_and(|state| !guard(&state.prefs).features.clipboard)
}

fn apply_feature(features: &mut Features, id: &str, value: bool) -> Result<(), String> {
    match id {
        "clipboard" => features.clipboard = value,
        "load" => features.load = value,
        "translate" => features.translate = value,
        "capture" => features.capture = value,
        "notes" => features.notes = value,
        "timer" => features.timer = value,
        "dropper" => features.dropper = value,
        "units" => features.units = value,
        "cursor" => features.cursor = value,
        "snippets" => features.snippets = value,
        "chat" => features.chat = value,
        _ => return Err("Неизвестная фича".into()),
    }
    Ok(())
}

pub fn open(app: &AppHandle, mode: &str) {
    let mode = if clipboard_blocked(app, mode) { "home" } else { mode };
    remember_paste_target(app);
    if let Some(state) = app.try_state::<AppState>() {
        *guard(&state.open_mode) = mode.to_string();
        *guard(&state.blur_after) = Instant::now() + Duration::from_millis(280);
        arm_dismiss(&state);
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let pinned = app
        .try_state::<AppState>()
        .is_some_and(|state| guard(&state.prefs).pinned);
    let saved = app.try_state::<AppState>().and_then(|state| {
        let prefs = guard(&state.prefs).clone();
        if prefs.x.is_some() && prefs.y.is_some() {
            Some(prefs)
        } else {
            None
        }
    });
    let visible = window.is_visible().unwrap_or(false);
    if mode == "clipboard" && !pinned {
        place_near_input(&window);
    } else if !visible || covers_monitor(&window) {
        let dock = !pinned && !covers_monitor(&window) && saved.is_some();
        if dock {
            if let Some(prefs) = saved.as_ref() {
                dock_home(&window, prefs);
            }
        } else if let Some(prefs) = saved {
            restore(&window, &prefs);
        } else {
            place(&window);
        }
    }
    let _ = window.unminimize();
    let _ = window.set_always_on_top(true);
    let _ = window.show();
    let _ = window.set_focus();
    let _ = app.emit("visor-open", mode);
}

pub fn toggle(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        hide_main(app);
    } else {
        open(app, "home");
    }
}

pub fn install_shortcuts(app: &AppHandle) {
    let result = app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                if shortcut.matches(Modifiers::ALT, Code::KeyX) {
                    toggle(app);
                } else if shortcut.matches(Modifiers::ALT, Code::KeyV) {
                    open(app, "clipboard");
                }
            })
            .build(),
    );
    if let Err(err) = result {
        if let Some(state) = app.try_state::<AppState>() {
            *guard(&state.shortcut_error) = Some(format!("Горячие клавиши не включились: {err}"));
        }
        return;
    }
    if let Err(err) = app
        .global_shortcut()
        .register("alt+x")
        .and_then(|_| app.global_shortcut().register("alt+v"))
    {
        if let Some(state) = app.try_state::<AppState>() {
            *guard(&state.shortcut_error) = Some(format!("Сочетание занято: {err}"));
        }
    }
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Показать", true, None::<&str>)?;
    let buffer = MenuItem::with_id(app, "clipboard", "Буфер", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &buffer, &quit])?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
    TrayIconBuilder::new()
        .icon(icon)
        .tooltip("Lumen  ·  Alt+X")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => open(app, "home"),
            "clipboard" => open(app, "clipboard"),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    hide_main(&app);
}

#[tauri::command]
pub fn show_window(app: AppHandle, mode: String) {
    open(&app, &mode);
}

#[tauri::command]
pub fn window_prefs(state: tauri::State<'_, AppState>) -> WindowPrefs {
    guard(&state.prefs).clone()
}

#[tauri::command]
pub fn set_autostart(state: tauri::State<'_, AppState>, value: bool) -> Result<WindowPrefs, String> {
    crate::autostart::apply(value)?;
    let mut prefs = guard(&state.prefs);
    prefs.autostart = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_close_outside(
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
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
pub fn set_pinned(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let capturing = guard(&state.capture).is_some();
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        prefs.pinned = value;
        if !capturing {
            if let Some(window) = app.get_webview_window("main") {
                if value {
                    store_geometry(&window, &mut prefs);
                } else if let Some((x, y)) = snap_home(&window) {
                    prefs.x = Some(x);
                    prefs.y = Some(y);
                }
            }
        }
        let snapshot = prefs.clone();
        write_prefs(&state.root, &snapshot)?;
        snapshot
    };
    arm_dismiss(&state);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_feature(
    state: tauri::State<'_, AppState>,
    id: String,
    value: bool,
) -> Result<WindowPrefs, String> {
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        apply_feature(&mut prefs.features, &id, value)?;
        let snapshot = prefs.clone();
        write_prefs(&state.root, &snapshot)?;
        snapshot
    };
    arm_dismiss(&state);
    Ok(snapshot)
}

#[tauri::command]
pub fn app_status(state: tauri::State<'_, AppState>) -> crate::models::AppStatus {
    crate::models::AppStatus {
        shortcut_error: guard(&state.shortcut_error).clone(),
    }
}
