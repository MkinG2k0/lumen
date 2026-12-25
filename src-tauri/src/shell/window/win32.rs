use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{window::Color, AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewWindow};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, SetWindowRgn,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_MOUSEACTIVATE,
    WM_NCDESTROY, WM_SIZING, WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT, WMSZ_LEFT, WMSZ_RIGHT,
    WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WS_EX_NOACTIVATE,
};

use super::geometry::{
    center_on_cursor, decide_clipboard_place, header_on_cursor, near_cursor, near_field,
    place_in_bounds, prefs_size, window_fixed_size, ClipPlace, AUDIO_HEADER_OFFSET,
};
use crate::core::models::WindowPrefs;
use crate::core::state::{guard, AppState, CaptureState};

const CENTER_WIDTH_SUBCLASS: usize = 0x4C55_4D45; // LUME
const CLIP_SUBCLASS: usize = 0x4C55_434C; // LUCL
const MA_NOACTIVATE: isize = 3;

struct CenterWidthCtx {
    app: AppHandle,
    center_x: Cell<i32>,
    sizing: Cell<bool>,
}

fn width_sizing_edge(edge: usize) -> bool {
    matches!(
        edge as u32,
        WMSZ_LEFT | WMSZ_RIGHT | WMSZ_TOPLEFT | WMSZ_TOPRIGHT | WMSZ_BOTTOMLEFT | WMSZ_BOTTOMRIGHT
    )
}

pub(crate) fn capture_open(app: &AppHandle) -> bool {
    app.try_state::<CaptureState>()
        .is_some_and(|state| guard(&state.session).is_some())
        || app
            .try_state::<crate::features::screenshot::ScreenshotState>()
            .is_some_and(|state| guard(&state.session).is_some())
}

fn center_width_allowed(app: &AppHandle) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    !guard(&state.prefs).pinned && !capture_open(app)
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
    let ok =
        unsafe { SetWindowSubclass(hwnd, Some(center_width_proc), CENTER_WIDTH_SUBCLASS, data) };
    if !ok.as_bool() {
        unsafe {
            drop(Box::from_raw(data as *mut CenterWidthCtx));
        }
    }
}

pub fn clamp_on_screen(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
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

pub fn covers_monitor(window: &WebviewWindow) -> bool {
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

pub(crate) fn set_outer_pos(window: &WebviewWindow, x: i32, y: i32) {
    let _ = window.set_position(PhysicalPosition::new(x, y));
    if let Ok(foreign) = window.hwnd() {
        unsafe {
            let _ = SetWindowPos(
                HWND(foreign.0),
                None,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

pub fn restore(window: &WebviewWindow, prefs: &WindowPrefs) {
    let (width, height) = prefs_size(prefs);
    let _ = window.set_size(LogicalSize::new(width, height));
    let (Some(x), Some(y)) = (prefs.x, prefs.y) else {
        return;
    };
    let (x, y) = clamp_on_screen(window, x, y, width, height);
    let scale = window
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor())
        .or_else(|| window.scale_factor().ok())
        .unwrap_or(1.0)
        .max(0.5);
    set_outer_pos(
        window,
        (x * scale).round() as i32,
        (y * scale).round() as i32,
    );
}

pub(crate) fn apply_fixed_size(window: &WebviewWindow) {
    let (width, height) = window_fixed_size(window);
    let _ = window.set_size(LogicalSize::new(width, height));
}

pub fn monitor_under_cursor(window: &WebviewWindow) -> Option<tauri::Monitor> {
    let Ok(monitors) = window.available_monitors() else {
        return None;
    };
    let monitors: Vec<_> = monitors.into_iter().collect();
    if monitors.is_empty() {
        return None;
    }
    if let Ok(cursor) = window.cursor_position() {
        if let Some(hit) = monitors.iter().find(|monitor| {
            let pos = monitor.position();
            let size = monitor.size();
            cursor.x >= pos.x as f64
                && cursor.x < pos.x as f64 + size.width as f64
                && cursor.y >= pos.y as f64
                && cursor.y < pos.y as f64 + size.height as f64
        }) {
            return Some(hit.clone());
        }
    }
    window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.into_iter().next())
}

fn window_placement_prefs(window: &WebviewWindow) -> (String, String, u32) {
    window
        .app_handle()
        .try_state::<AppState>()
        .map(|state| {
            let prefs = guard(&state.prefs);
            (
                prefs.window_position.clone(),
                prefs.window_monitor.clone(),
                prefs.window_margin,
            )
        })
        .unwrap_or_else(|| ("top-center".into(), "cursor".into(), 16))
}

fn target_monitor(window: &WebviewWindow, monitor_pref: &str) -> Option<tauri::Monitor> {
    if monitor_pref == "primary" {
        return window
            .primary_monitor()
            .ok()
            .flatten()
            .or_else(|| monitor_under_cursor(window));
    }
    monitor_under_cursor(window)
}

fn monitor_work_area(monitor: &tauri::Monitor) -> (f64, f64, f64, f64) {
    let pos = monitor.position();
    let size = monitor.size();
    let center = POINT {
        x: pos.x + (size.width as i32) / 2,
        y: pos.y + (size.height as i32) / 2,
    };
    work_bounds(center).unwrap_or((
        pos.x as f64,
        pos.y as f64,
        pos.x as f64 + size.width as f64,
        pos.y as f64 + size.height as f64,
    ))
}

fn place_on_monitor(
    window: &WebviewWindow,
    monitor: &tauri::Monitor,
    position: &str,
    margin: u32,
) {
    let scale = monitor.scale_factor().max(0.5);
    let (area_left, area_top, area_right, area_bottom) = monitor_work_area(monitor);
    let (width, height) = window_fixed_size(window);
    let width_px = width * scale;
    let height_px = height * scale;
    let margin_px = f64::from(margin) * scale;
    let (x, y) = place_in_bounds(
        area_left,
        area_top,
        area_right - area_left,
        area_bottom - area_top,
        width_px,
        height_px,
        position,
        margin_px,
    );
    let _ = window.set_size(LogicalSize::new(width, height));
    set_outer_pos(window, x.round() as i32, y.round() as i32);
}

pub(crate) fn place_on_current_monitor(
    window: &WebviewWindow,
    position: &str,
    monitor_pref: &str,
    margin: u32,
) {
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| target_monitor(window, monitor_pref));
    let Some(monitor) = monitor else {
        return;
    };
    place_on_monitor(window, &monitor, position, margin);
}

pub fn place(window: &WebviewWindow) {
    let (position, monitor_pref, margin) = window_placement_prefs(window);
    if position == "cursor" {
        place_centered_on_cursor(window);
        return;
    }
    let Some(monitor) = target_monitor(window, &monitor_pref) else {
        return;
    };
    place_on_monitor(window, &monitor, &position, margin);
}

/// Ставит окно над полем ввода (физический RECT с экрана). Не влезло сверху — снизу.
pub fn place_near_anchor(window: &WebviewWindow, anchor: &RECT) -> bool {
    let Ok(monitors) = window.available_monitors() else {
        return false;
    };
    let mid_x = (anchor.left + anchor.right) as f64 / 2.0;
    let mid_y = (anchor.top + anchor.bottom) as f64 / 2.0;
    let monitor = monitors.into_iter().find(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        mid_x >= pos.x as f64
            && mid_x < pos.x as f64 + size.width as f64
            && mid_y >= pos.y as f64
            && mid_y < pos.y as f64 + size.height as f64
    });
    let Some(monitor) = monitor else {
        return false;
    };
    let scale = monitor.scale_factor().max(0.5);
    let mon_pos = monitor.position();
    let mon_size = monitor.size();
    let mon_left = mon_pos.x as f64 / scale;
    let mon_top = mon_pos.y as f64 / scale;
    let mon_width = mon_size.width as f64 / scale;
    let mon_height = mon_size.height as f64 / scale;

    let (width, height) = window_fixed_size(window);
    let (x, y) = near_field(
        mon_left,
        mon_top,
        mon_width,
        mon_height,
        anchor.left as f64 / scale,
        anchor.top as f64 / scale,
        anchor.right as f64 / scale,
        anchor.bottom as f64 / scale,
        width,
        height,
    );

    let _ = window.set_size(LogicalSize::new(width, height));
    set_outer_pos(
        window,
        (x * scale).round() as i32,
        (y * scale).round() as i32,
    );
    true
}

pub fn defer_boot_place(window: WebviewWindow, boot: &AtomicBool, anchor: Option<RECT>) {
    if !boot.swap(false, Ordering::SeqCst) {
        return;
    }
    let app = window.app_handle().clone();
    std::thread::spawn(move || {
        for delay_ms in [16u64, 64, 160] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            let win = window.clone();
            let _ = app.run_on_main_thread(move || {
                if !win.is_visible().unwrap_or(false) {
                    return;
                }
                if win.label() == "clipboard" {
                    place_clipboard(&win, anchor.as_ref());
                } else {
                    place(&win);
                }
            });
        }
    });
}

std::thread_local! {
    static FITTING: Cell<bool> = const { Cell::new(false) };
    static SHAPE: Cell<(isize, i32, i32, u8)> = const { Cell::new((0, 0, 0, 0)) };
}

pub fn fit_shape(window: &WebviewWindow, round: bool) {
    let nested = FITTING.with(|flag| {
        if flag.get() {
            return true;
        }
        flag.set(true);
        false
    });
    if nested {
        return;
    }
    apply_shape(window, round);
    FITTING.with(|flag| flag.set(false));
}

pub fn apply_shape(window: &WebviewWindow, round: bool) {
    let Ok(foreign) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(foreign.0);
    let Ok(size) = window.outer_size() else {
        return;
    };
    let width = size.width as i32;
    let height = size.height as i32;
    if width < 8 || height < 8 {
        return;
    }
    let key = (hwnd.0 as isize, width, height, u8::from(round));
    if SHAPE.with(|slot| slot.get()) == key {
        return;
    }
    let _ = window.set_background_color(Some(Color(0, 0, 0, 0)));
    unsafe {
        SetWindowRgn(hwnd, None, false);
    }
    SHAPE.with(|slot| slot.set(key));
}

pub(crate) fn place_overlay(
    window: &WebviewWindow,
    width: f64,
    height: f64,
    position: &str,
    monitor_pref: &str,
    margin: u32,
) {
    let Some(monitor) = target_monitor(window, monitor_pref) else {
        return;
    };
    let scale = monitor.scale_factor().max(0.5);
    let (area_left, area_top, area_right, area_bottom) = monitor_work_area(&monitor);
    let width_px = width * scale;
    let height_px = height * scale;
    let margin_px = f64::from(margin) * scale;
    let (x, y) = place_in_bounds(
        area_left,
        area_top,
        area_right - area_left,
        area_bottom - area_top,
        width_px,
        height_px,
        position,
        margin_px,
    );
    set_outer_pos(window, x.round() as i32, y.round() as i32);
}

fn monitor_work_rect(cursor: POINT) -> Option<RECT> {
    unsafe {
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        if monitor.is_invalid() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        Some(info.rcWork)
    }
}

pub(crate) fn show_clip_window(window: &WebviewWindow) {
    let _ = window.set_ignore_cursor_events(false);
    // Окно не становится активным: выделение в поле не сбрасывается.
    let _ = window.set_focusable(false);
    fit_shape(window, true);
    show_noactivate_topmost(window);
}

/// Показывает прозрачное оверлей-окно без GDI-обрезки `SetWindowRgn`, чтобы
/// скруглённые бордеры и тень рендерились WebView2 чисто и без ступенек.
pub(crate) fn show_overlay_window(window: &WebviewWindow) {
    let _ = window.set_ignore_cursor_events(false);
    let _ = window.set_focusable(false);
    let _ = window.set_background_color(Some(Color(0, 0, 0, 0)));
    show_noactivate_topmost(window);
}

fn show_noactivate_topmost(window: &WebviewWindow) {
    let Ok(foreign) = window.hwnd() else {
        let _ = window.show();
        return;
    };
    let hwnd = HWND(foreign.0);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = ex | WS_EX_NOACTIVATE.0 as isize;
        if next != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
        install_clip_subclass(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

fn install_clip_subclass(hwnd: HWND) {
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(clip_keep_focus_proc), CLIP_SUBCLASS, 0);
    }
}

unsafe extern "system" fn clip_keep_focus_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE);
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

pub(crate) fn cursor_in_clip(window: &WebviewWindow) -> bool {
    let Ok(foreign) = window.hwnd() else {
        return true;
    };
    unsafe {
        let mut rect = RECT::default();
        let mut pt = POINT::default();
        if GetWindowRect(HWND(foreign.0), &mut rect).is_err() || GetCursorPos(&mut pt).is_err() {
            return true;
        }
        pt.x >= rect.left && pt.x < rect.right && pt.y >= rect.top && pt.y < rect.bottom
    }
}

pub(crate) fn place_clipboard(window: &WebviewWindow, anchor: Option<&RECT>) {
    match decide_clipboard_place(anchor.is_some()) {
        ClipPlace::NearAnchor => match anchor {
            Some(rect) if place_near_anchor(window, rect) => {}
            _ => place_near_cursor(window),
        },
        ClipPlace::NearCursor => place_near_cursor(window),
    }
}

fn place_near_cursor(window: &WebviewWindow) {
    let Some(monitor) = monitor_under_cursor(window) else {
        return;
    };
    let scale = monitor.scale_factor().max(0.5);
    let mon_pos = monitor.position();
    let mon_size = monitor.size();
    let mon_left = mon_pos.x as f64 / scale;
    let mon_top = mon_pos.y as f64 / scale;
    let mon_width = mon_size.width as f64 / scale;
    let mon_height = mon_size.height as f64 / scale;
    let (width, height) = window_fixed_size(window);
    let (cursor_x, cursor_y) = window.cursor_position().map(|point| (point.x, point.y)).map_or(
        (mon_left + mon_width / 2.0, mon_top + mon_height / 2.0),
        |(x, y)| (x / scale, y / scale),
    );
    let (x, y) = near_cursor(
        mon_left, mon_top, mon_width, mon_height, cursor_x, cursor_y, width, height,
    );
    let _ = window.set_size(LogicalSize::new(width, height));
    set_outer_pos(
        window,
        (x * scale).round() as i32,
        (y * scale).round() as i32,
    );
}

pub(crate) fn place_audio_at_cursor(window: &WebviewWindow) {
    place_on_cursor(window, Some(AUDIO_HEADER_OFFSET));
}

fn place_centered_on_cursor(window: &WebviewWindow) {
    place_on_cursor(window, None);
}

fn place_on_cursor(window: &WebviewWindow, header_offset: Option<f64>) {
    let Some(monitor) = monitor_under_cursor(window) else {
        return;
    };
    let scale = monitor.scale_factor().max(0.5);
    let (width, height) = window_fixed_size(window);
    let width_px = width * scale;
    let height_px = height * scale;
    let mon_pos = monitor.position();
    let mon_size = monitor.size();
    let (cursor_x, cursor_y) = window.cursor_position().map(|point| (point.x, point.y)).map_or(
        (
            mon_pos.x as f64 + mon_size.width as f64 / 2.0,
            mon_pos.y as f64 + mon_size.height as f64 / 2.0,
        ),
        |(x, y)| (x, y),
    );
    let (area_left, area_top, area_right, area_bottom) =
        work_bounds(POINT {
            x: cursor_x.round() as i32,
            y: cursor_y.round() as i32,
        })
        .unwrap_or((
            mon_pos.x as f64,
            mon_pos.y as f64,
            mon_pos.x as f64 + mon_size.width as f64,
            mon_pos.y as f64 + mon_size.height as f64,
        ));
    let (x, y) = match header_offset {
        Some(offset) => header_on_cursor(
            area_left,
            area_top,
            area_right,
            area_bottom,
            cursor_x,
            cursor_y,
            width_px,
            height_px,
            offset * scale,
        ),
        None => center_on_cursor(
            area_left,
            area_top,
            area_right,
            area_bottom,
            cursor_x,
            cursor_y,
            width_px,
            height_px,
        ),
    };
    let _ = window.set_size(LogicalSize::new(width, height));
    set_outer_pos(window, x.round() as i32, y.round() as i32);
}

fn work_bounds(cursor: POINT) -> Option<(f64, f64, f64, f64)> {
    let work = monitor_work_rect(cursor)?;
    Some((
        work.left as f64,
        work.top as f64,
        work.right as f64,
        work.bottom as f64,
    ))
}
