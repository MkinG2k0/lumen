use std::cell::Cell;
use std::path::Path;
use std::time::{Duration, Instant};

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    window::Color,
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize,
    WebviewWindow,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, ShortcutState};

use crate::models::{Features, WindowPrefs};
use crate::paste::{input_anchor, remember_paste_target};
use crate::state::{guard, AppState};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, HGDIOBJ, SetWindowRgn};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_NCDESTROY, WM_SIZING, WMSZ_BOTTOMLEFT,
    WMSZ_BOTTOMRIGHT, WMSZ_LEFT, WMSZ_RIGHT, WMSZ_TOPLEFT, WMSZ_TOPRIGHT,
};

const CARD_RADIUS: f64 = 18.0;
const CENTER_WIDTH_SUBCLASS: usize = 0x4C55_4D45; // LUME

struct CenterWidthCtx {
    app: AppHandle,
    center_x: Cell<i32>,
    sizing: Cell<bool>,
}

fn width_sizing_edge(edge: usize) -> bool {
    matches!(
        edge as u32,
        WMSZ_LEFT
            | WMSZ_RIGHT
            | WMSZ_TOPLEFT
            | WMSZ_TOPRIGHT
            | WMSZ_BOTTOMLEFT
            | WMSZ_BOTTOMRIGHT
    )
}

fn center_width_allowed(app: &AppHandle) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    !guard(&state.prefs).pinned && guard(&state.capture).is_none()
}

unsafe extern "system" fn center_width_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    let ctx = unsafe { &*(data as *const CenterWidthCtx) };
    match msg {
        WM_ENTERSIZEMOVE => {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
                ctx.center_x.set(rect.left.saturating_add(rect.right) / 2);
                ctx.sizing.set(true);
            }
        }
        WM_SIZING if ctx.sizing.get() && center_width_allowed(&ctx.app) => {
            if width_sizing_edge(wparam.0) {
                let rect = unsafe { &mut *(lparam.0 as *mut RECT) };
                let width = (rect.right - rect.left).max(1);
                let cx = ctx.center_x.get();
                rect.left = cx - width / 2;
                rect.right = rect.left + width;
            }
        }
        WM_EXITSIZEMOVE => {
            ctx.sizing.set(false);
        }
        WM_NCDESTROY => {
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(center_width_proc), CENTER_WIDTH_SUBCLASS);
                drop(Box::from_raw(data as *mut CenterWidthCtx));
            }
            return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

pub fn install_center_width_resize(window: &WebviewWindow) {
    let Ok(foreign) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(foreign.0);
    let ctx = Box::new(CenterWidthCtx {
        app: window.app_handle().clone(),
        center_x: Cell::new(0),
        sizing: Cell::new(false),
    });
    let data = Box::into_raw(ctx) as usize;
    let ok = unsafe {
        SetWindowSubclass(
            hwnd,
            Some(center_width_proc),
            CENTER_WIDTH_SUBCLASS,
            data,
        )
    };
    if !ok.as_bool() {
        unsafe {
            drop(Box::from_raw(data as *mut CenterWidthCtx));
        }
    }
}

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

pub fn fit_shape(window: &WebviewWindow, round: bool) {
    let _ = window.set_background_color(Some(if round {
        Color(16, 16, 18, 255)
    } else {
        Color(0, 0, 0, 0)
    }));
    let Ok(foreign) = window.hwnd() else {
        return;
    };
    let hwnd = windows::Win32::Foundation::HWND(foreign.0);
    if !round {
        unsafe {
            SetWindowRgn(hwnd, None, true);
        }
        return;
    }
    let Ok(size) = window.outer_size() else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    let radius = (CARD_RADIUS * scale).round() as i32;
    let width = size.width as i32;
    let height = size.height as i32;
    if width < 8 || height < 8 {
        return;
    }
    let region = unsafe { CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2) };
    if region.0.is_null() {
        return;
    }
    let applied = unsafe { SetWindowRgn(hwnd, Some(region), true) };
    if applied == 0 {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(region.0));
        }
    }
}

fn pull_inside(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    px: f64,
    py: f64,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    margin: f64,
) -> (f64, f64) {
    let min_x = left + margin;
    let max_x = (right - width - margin).max(min_x);
    let min_y = top + margin;
    let max_y = (bottom - height - margin).max(min_y);
    let x = if px < x {
        px.clamp(min_x, max_x)
    } else if px > x + width {
        (px - width).clamp(min_x, max_x)
    } else {
        x
    };
    let y = if py < y {
        py.clamp(min_y, max_y)
    } else if py > y + height {
        (py - height).clamp(min_y, max_y)
    } else {
        y
    };
    (x, y)
}

fn place_px(window: &WebviewWindow, x: f64, y: f64, width: f64, height: f64, scale: f64) {
    let _ = window.set_size(PhysicalSize::new(width * scale, height * scale));
    let _ = window.set_position(PhysicalPosition::new(x * scale, y * scale));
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
    let anchor_x = (field_left + field_right) / 2.0;
    let anchor_y = (field_top + field_bottom) / 2.0;
    let touches = anchor_x >= x - gap
        && anchor_x <= x + width + gap
        && anchor_y >= y - gap
        && anchor_y <= y + height + gap;
    if !touches {
        (x, y) = pull_inside(
            x,
            y,
            width,
            height,
            anchor_x,
            anchor_y,
            work_left,
            work_top,
            work_right,
            work_bottom,
            margin,
        );
    }
    place_px(window, x, y, width, height, scale.max(0.5));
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
    let mut x = cursor_x - 40.0;
    let mut y = cursor_y - 56.0;
    x = x.clamp(left + margin, (right - width - margin).max(left + margin));
    y = y.clamp(top + margin, (bottom - height - margin).max(top + margin));
    (x, y) = pull_inside(
        x, y, width, height, cursor_x, cursor_y, left, top, right, bottom, margin,
    );
    place_px(window, x, y, width, height, scale.max(0.5));
}

pub fn hide_on_blur(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if guard(&state.prefs).pinned {
        return;
    }
    if *guard(&state.hold_dismiss) {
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
        *guard(&state.hold_dismiss) = false;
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
        "chat" => features.chat = value,
        "dispatcher" => features.dispatcher = value,
        "devices" => features.devices = value,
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
    let _ = window.set_ignore_cursor_events(false);
    fit_shape(&window, true);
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
                let ctrl_shift = Modifiers::CONTROL | Modifiers::SHIFT;
                if shortcut.matches(Modifiers::ALT, Code::KeyX) {
                    toggle(app);
                } else if shortcut.matches(Modifiers::ALT, Code::KeyV) {
                    open(app, "clipboard");
                } else if shortcut.matches(ctrl_shift, Code::KeyT) {
                    crate::screen_translate::start_from_hotkey(
                        app,
                        crate::screen_translate::CaptureIntent::Overlay,
                    );
                } else if shortcut.matches(ctrl_shift, Code::KeyE) {
                    crate::screen_translate::start_from_hotkey(
                        app,
                        crate::screen_translate::CaptureIntent::Copy,
                    );
                } else if shortcut.matches(ctrl_shift, Code::KeyY) {
                    crate::screen_translate::repeat_last();
                } else if shortcut.matches(ctrl_shift, Code::KeyW) {
                    crate::screen_translate::toggle_watch(app);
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
    let keys = [
        "alt+x",
        "alt+v",
        "ctrl+shift+t",
        "ctrl+shift+e",
        "ctrl+shift+y",
        "ctrl+shift+w",
    ];
    for key in keys {
        if let Err(err) = app.global_shortcut().register(key) {
            if let Some(state) = app.try_state::<AppState>() {
                *guard(&state.shortcut_error) =
                    Some(format!("Сочетание занято ({key}): {err}. Закройте ScreenLingo, если он запущен."));
            }
            break;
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
pub fn hold_dismiss(state: tauri::State<'_, AppState>, hold: bool) {
    *guard(&state.hold_dismiss) = hold;
    if hold {
        *guard(&state.blur_after) = Instant::now() + Duration::from_secs(120);
    }
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    hide_main(&app);
}

#[tauri::command]
pub fn show_window(app: AppHandle, mode: String) {
    open(&app, &mode);
}

pub fn hide_studio(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("studio") {
        let _ = window.set_always_on_top(false);
        let _ = window.hide();
    }
}

#[tauri::command]
pub fn open_panel_studio(app: AppHandle) -> Result<(), String> {
    let Some(window) = app.get_webview_window("studio") else {
        return Err("Окно кастомизации не создалось".into());
    };
    let _ = window.unminimize();
    let _ = window.set_always_on_top(true);
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}

#[tauri::command]
pub fn close_panel_studio(app: AppHandle) {
    hide_studio(&app);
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
pub fn set_hotkey_hints(
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.hotkey_hints = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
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
