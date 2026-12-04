use std::cell::Cell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::models::{Features, WindowPrefs};
use crate::paste::{input_anchor, remember_paste_target};
use crate::state::{guard, AppState, CaptureState};
use serde::Deserialize;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    window::Color,
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, WebviewWindow,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint, SetWindowRgn, HGDIOBJ,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNOACTIVATE, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_MOUSEACTIVATE, WM_NCDESTROY,
    WM_SIZING,
    WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT, WMSZ_LEFT, WMSZ_RIGHT, WMSZ_TOPLEFT, WMSZ_TOPRIGHT,
    WS_EX_NOACTIVATE,
};

const CARD_RADIUS: f64 = 18.0;
const CENTER_WIDTH_SUBCLASS: usize = 0x4C55_4D45; // LUME
const CLIP_SUBCLASS: usize = 0x4C55_434C; // LUCL
const MA_NOACTIVATE: isize = 3;
const DEFAULT_W: f64 = 460.0;
const DEFAULT_H: f64 = 640.0;
const MIN_W: f64 = 420.0;
const MIN_H: f64 = 520.0;
const MAX_W: f64 = 1200.0;
const MAX_H: f64 = 1200.0;
/// Компактный буфер как Win+V — отдельное окно, не main.
const CLIP_W: f64 = 360.0;
const CLIP_H: f64 = 480.0;
const AUDIO_W: f64 = 380.0;
const AUDIO_H: f64 = 480.0;
const COPIED_W: f64 = 280.0;
const COPIED_H: f64 = 112.0;
static COPIED_GEN: AtomicU64 = AtomicU64::new(0);
/// После первого show WebView2/DPI на Windows могут сбросить позицию — добиваем отложенно.
static MAIN_PLACE_BOOT: AtomicBool = AtomicBool::new(true);
static CLIP_PLACE_BOOT: AtomicBool = AtomicBool::new(true);
static CLIP_WATCH: AtomicU64 = AtomicU64::new(0);
static AUDIO_PLACE_BOOT: AtomicBool = AtomicBool::new(true);
static AUDIO_WATCH: AtomicU64 = AtomicU64::new(0);

fn clamp_size(width: f64, height: f64) -> (f64, f64) {
    (width.clamp(MIN_W, MAX_W), height.clamp(MIN_H, MAX_H))
}

fn prefs_size(prefs: &WindowPrefs) -> (f64, f64) {
    clamp_size(prefs.w.unwrap_or(DEFAULT_W), prefs.h.unwrap_or(DEFAULT_H))
}

/// Куда ставить main при `open` — без HWND, чтобы фиксировать контракт тестами.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenPlace {
    /// Закреплённое: вернуть сохранённые x/y.
    Restore,
    /// Центр сверху монитора под курсором.
    Place,
    /// Уже видно без закрепа: только размер.
    SizeOnly,
    /// Закреплённое и уже видно: не трогать.
    Leave,
}

/// Компактное окно буфера (Alt+V) — рядом с полем или центр монитора.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipPlace {
    NearAnchor,
    NearCursor,
}

fn decide_open_place(pinned: bool, visible: bool, covers: bool, has_saved: bool) -> OpenPlace {
    if pinned {
        if !visible || covers {
            if has_saved {
                OpenPlace::Restore
            } else {
                OpenPlace::Place
            }
        } else {
            OpenPlace::Leave
        }
    } else if !visible || covers {
        OpenPlace::Place
    } else {
        OpenPlace::SizeOnly
    }
}

fn decide_clipboard_place(has_anchor: bool) -> ClipPlace {
    if has_anchor {
        ClipPlace::NearAnchor
    } else {
        ClipPlace::NearCursor
    }
}

fn dismiss_armed(pinned: bool, close_outside: bool, _mode: &str) -> bool {
    !pinned && close_outside
}

fn clamp_in_monitor(
    mon_left: f64,
    mon_top: f64,
    mon_width: f64,
    mon_height: f64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    let right = mon_left + mon_width;
    let bottom = mon_top + mon_height;
    (
        x.clamp(mon_left, (right - width).max(mon_left)),
        y.clamp(mon_top, (bottom - height).max(mon_top)),
    )
}

fn center_top(
    mon_left: f64,
    mon_top: f64,
    mon_width: f64,
    mon_height: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    let x = mon_left + (mon_width - width) / 2.0;
    let y = mon_top + 16.0;
    clamp_in_monitor(
        mon_left, mon_top, mon_width, mon_height, x, y, width, height,
    )
}

const INPUT_GAP: f64 = 10.0;

/// Окно у левого края поля: снизу, иначе сверху.
fn near_field(
    mon_left: f64,
    mon_top: f64,
    mon_width: f64,
    mon_height: f64,
    field_left: f64,
    field_top: f64,
    _field_right: f64,
    field_bottom: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    let mon_right = mon_left + mon_width;
    let mon_bottom = mon_top + mon_height;
    let mut x = field_left;
    let above = field_top - height - INPUT_GAP;
    let below = field_bottom + INPUT_GAP;
    let mut y = if below + height <= mon_bottom {
        below
    } else if above >= mon_top {
        above
    } else {
        below.min((mon_bottom - height).max(mon_top))
    };
    x = x.clamp(mon_left, (mon_right - width).max(mon_left));
    y = y.clamp(mon_top, (mon_bottom - height).max(mon_top));
    (x, y)
}

/// Центр окна на курсоре. Вылезло за рабочую область — сдвиг к ближайшему краю, целиком внутри.
fn center_on_cursor(
    area_left: f64,
    area_top: f64,
    area_right: f64,
    area_bottom: f64,
    cursor_x: f64,
    cursor_y: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    clamp_in_monitor(
        area_left,
        area_top,
        area_right - area_left,
        area_bottom - area_top,
        cursor_x - width / 2.0,
        cursor_y - height / 2.0,
        width,
        height,
    )
}

/// Окно у курсора, если поле не выбрано. Не влезло справа или снизу — в другую сторону.
fn near_cursor(
    mon_left: f64,
    mon_top: f64,
    mon_width: f64,
    mon_height: f64,
    cursor_x: f64,
    cursor_y: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    let mon_right = mon_left + mon_width;
    let mon_bottom = mon_top + mon_height;
    let x = if cursor_x + INPUT_GAP + width <= mon_right {
        cursor_x + INPUT_GAP
    } else {
        cursor_x - INPUT_GAP - width
    };
    let y = if cursor_y + INPUT_GAP + height <= mon_bottom {
        cursor_y + INPUT_GAP
    } else {
        cursor_y - INPUT_GAP - height
    };
    clamp_in_monitor(
        mon_left, mon_top, mon_width, mon_height, x, y, width, height,
    )
}

fn window_fixed_size(window: &WebviewWindow) -> (f64, f64) {
    if window.label() == "clipboard" {
        return (CLIP_W, CLIP_H);
    }
    if window.label() == "audio" {
        return (AUDIO_W, AUDIO_H);
    }
    window
        .app_handle()
        .try_state::<AppState>()
        .map(|state| prefs_size(&guard(&state.prefs)))
        .unwrap_or((DEFAULT_W, DEFAULT_H))
}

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

fn capture_open(app: &AppHandle) -> bool {
    app.try_state::<CaptureState>()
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

/// Раньше `features.taskbar` прятал панель Windows. Теперь это флаг экрана,
/// а видимость панели лежит в `taskbarShown`.
fn adopt_taskbar_screen(prefs: &mut WindowPrefs, legacy: bool) -> bool {
    if !legacy {
        return false;
    }
    prefs.taskbar_shown = prefs.features.on("taskbar");
    prefs.features.set_flag("taskbar", true).ok();
    true
}

pub fn load_prefs(root: &Path) -> WindowPrefs {
    let raw = std::fs::read(root.join("window.json")).ok();
    let value = match raw.as_ref() {
        Some(bytes) => match serde_json::from_slice::<serde_json::Value>(bytes) {
            Ok(item) => Some(item),
            Err(err) => {
                crate::debug::note("error", format!("window.json: {err}"));
                None
            }
        },
        None => None,
    };
    let parsed = match value.as_ref() {
        Some(item) => match serde_json::from_value::<WindowPrefs>(item.clone()) {
            Ok(prefs) => Some(prefs),
            Err(err) => {
                crate::debug::note("error", format!("window.json: {err}"));
                None
            }
        },
        None => None,
    };
    // Битый файл не затираем дефолтом 460×640 — иначе сохранённый размер пропадает.
    let broken = raw.is_some() && parsed.is_none();
    let mut prefs = parsed.clone().unwrap_or_default();
    let legacy = parsed.is_some()
        && value
            .as_ref()
            .is_some_and(|item| item.get("taskbarShown").is_none());
    let migrated = adopt_taskbar_screen(&mut prefs, legacy);
    let (width, height) = prefs_size(&prefs);
    let theme = crate::models::normalize_theme(&prefs.theme);
    let clipboard_layout = crate::models::normalize_clipboard_layout(&prefs.clipboard_layout);
    let mutated = migrated
        || prefs.w != Some(width)
        || prefs.h != Some(height)
        || prefs.theme != theme
        || prefs.clipboard_layout != clipboard_layout;
    prefs.w = Some(width);
    prefs.h = Some(height);
    prefs.theme = theme;
    prefs.clipboard_layout = clipboard_layout;
    if mutated && !broken {
        let _ = write_prefs(root, &prefs);
    }
    prefs
}

pub(crate) fn write_prefs(root: &Path, prefs: &WindowPrefs) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(prefs).map_err(|err| err.to_string())?;
    std::fs::write(root.join("window.json"), bytes).map_err(|err| err.to_string())
}

fn store_geometry(window: &WebviewWindow, prefs: &mut WindowPrefs) {
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    if let Ok(pos) = window.outer_position() {
        prefs.x = Some(pos.x as f64 / scale);
        prefs.y = Some(pos.y as f64 / scale);
    }
    // Size is fixed in settings — do not overwrite w/h from live window.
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

fn set_outer_pos(window: &WebviewWindow, x: i32, y: i32) {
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

fn restore(window: &WebviewWindow, prefs: &WindowPrefs) {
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

fn arm_dismiss(state: &AppState) {
    let prefs = guard(&state.prefs).clone();
    let mode = guard(&state.open_mode).clone();
    *guard(&state.dismiss_on_blur) = dismiss_armed(prefs.pinned, prefs.close_outside, &mode);
}

fn apply_fixed_size(window: &WebviewWindow) {
    let (width, height) = window_fixed_size(window);
    let _ = window.set_size(LogicalSize::new(width, height));
}

fn monitor_under_cursor(window: &WebviewWindow) -> Option<tauri::Monitor> {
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

pub fn place(window: &WebviewWindow) {
    let Some(monitor) = monitor_under_cursor(window) else {
        return;
    };
    // Физические координаты монитора + scale монитора — не window.scale_factor():
    // до первого show на Windows scale окна часто ещё 1.0 → LogicalPosition уезжает влево.
    let scale = monitor.scale_factor().max(0.5);
    let mon_pos = monitor.position();
    let mon_size = monitor.size();
    let mon_left = mon_pos.x as f64 / scale;
    let mon_top = mon_pos.y as f64 / scale;
    let mon_width = mon_size.width as f64 / scale;
    let mon_height = mon_size.height as f64 / scale;
    let (width, height) = window_fixed_size(window);
    let (x, y) = center_top(mon_left, mon_top, mon_width, mon_height, width, height);
    let _ = window.set_size(LogicalSize::new(width, height));
    set_outer_pos(
        window,
        (x * scale).round() as i32,
        (y * scale).round() as i32,
    );
}

/// Ставит окно над полем ввода (физический RECT с экрана). Не влезло сверху — снизу.
fn place_near_anchor(window: &WebviewWindow, anchor: &RECT) -> bool {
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

fn defer_boot_place(window: WebviewWindow, boot: &AtomicBool, anchor: Option<RECT>) {
    if !boot.swap(false, Ordering::SeqCst) {
        return;
    }
    let app = window.app_handle().clone();
    std::thread::spawn(move || {
        for delay_ms in [16u64, 64, 160] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            let win = window.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(rect) = anchor.as_ref() {
                    place_clipboard(&win, Some(rect));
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

fn apply_shape(window: &WebviewWindow, round: bool) {
    let Ok(foreign) = window.hwnd() else {
        return;
    };
    let hwnd = windows::Win32::Foundation::HWND(foreign.0);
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
    let _ = window.set_background_color(Some(if round {
        Color(16, 16, 18, 255)
    } else {
        Color(0, 0, 0, 0)
    }));
    if !round {
        unsafe {
            SetWindowRgn(hwnd, None, false);
        }
        SHAPE.with(|slot| slot.set(key));
        return;
    }
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    let radius = (CARD_RADIUS * scale).round() as i32;
    let region = unsafe { CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2) };
    if region.0.is_null() {
        return;
    }
    let applied = unsafe { SetWindowRgn(hwnd, Some(region), false) };
    if applied == 0 {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(region.0));
        }
        return;
    }
    SHAPE.with(|slot| slot.set(key));
}

pub fn note_focus(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    {
        let mut gen = guard(&state.focus_gen);
        *gen = gen.saturating_add(1);
    }
    arm_dismiss(&state);
}

/// Клик по кнопке в WebView часто даёт ложный blur и сразу возврат фокуса.
/// Прячем только если фокус не вернулся, и заново вооружаем закрытие, когда окно снова в фокусе.
pub fn schedule_hide_on_blur(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let ticket = *guard(&state.focus_gen);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(160));
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        if *guard(&state.focus_gen) != ticket {
            return;
        }
        hide_on_blur(&app);
    });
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
    if capture_open(app) {
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_focused().unwrap_or(false) {
        arm_dismiss(&state);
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
    if capture_open(app) || covers_monitor(&window) {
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
        let capturing = capture_open(app);
        if !capturing {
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
            .is_some_and(|state| !guard(&state.prefs).features.on("clipboard"))
}

fn apply_feature(features: &mut Features, id: &str, value: bool) -> Result<(), String> {
    features.set_flag(id, value)
}

pub fn hide_clipboard(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("clipboard") {
        if let Ok(foreign) = window.hwnd() {
            unsafe {
                let _ = ShowWindow(HWND(foreign.0), SW_HIDE);
            }
        }
        let _ = window.hide();
    }
}

pub fn show_copied(app: &AppHandle, text: &str) {
    present_copied(app, text, true);
}

pub fn show_copied_error(app: &AppHandle, text: &str) {
    present_copied(app, text, false);
}

fn present_copied(app: &AppHandle, text: &str, ok: bool) {
    let Some(window) = app.get_webview_window("copied") else {
        return;
    };
    let gen = COPIED_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = window.set_size(LogicalSize::new(COPIED_W, COPIED_H));
    place_copied(&window);
    fit_shape(&window, true);
    let _ = app.emit(
        "copied-show",
        serde_json::json!({
            "text": preview_copied(text),
            "ok": ok,
        }),
    );
    let _ = window.unminimize();
    let _ = window.set_always_on_top(true);
    let _ = window.show();
    place_copied(&window);
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        if COPIED_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        hide_copied(&handle);
    });
}

fn preview_copied(text: &str) -> String {
    let trimmed = text.trim();
    let mut out: String = trimmed.chars().take(280).collect();
    if trimmed.chars().count() > 280 {
        out.push('…');
    }
    out
}

fn place_copied(window: &WebviewWindow) {
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    let width = (COPIED_W * scale).round() as i32;
    let height = (COPIED_H * scale).round() as i32;
    let margin = (16.0 * scale).round() as i32;
    let cursor = window
        .cursor_position()
        .ok()
        .map(|point| POINT {
            x: point.x.round() as i32,
            y: point.y.round() as i32,
        })
        .unwrap_or(POINT { x: 0, y: 0 });
    let Some((x, y)) = work_corner(cursor, width, height, margin) else {
        return;
    };
    set_outer_pos(window, x, y);
}

fn work_corner(cursor: POINT, width: i32, height: i32, margin: i32) -> Option<(i32, i32)> {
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
        let work = info.rcWork;
        Some((work.right - width - margin, work.bottom - height - margin))
    }
}

pub fn hide_copied(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("copied") {
        let _ = window.hide();
    }
}

fn show_clip_window(window: &WebviewWindow) {
    let _ = window.set_ignore_cursor_events(false);
    // Окно не становится активным: выделение в поле не сбрасывается.
    let _ = window.set_focusable(false);
    fit_shape(window, true);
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

fn watch_clip_dismiss(app: AppHandle) {
    let gen = CLIP_WATCH.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let mut was_down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        while CLIP_WATCH.load(Ordering::SeqCst) == gen {
            std::thread::sleep(Duration::from_millis(30));
            let Some(window) = app.get_webview_window("clipboard") else {
                return;
            };
            if !window.is_visible().unwrap_or(false) {
                return;
            }
            let down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
            if down && !was_down && !cursor_in_clip(&window) {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || hide_clipboard(&handle));
                return;
            }
            was_down = down;
        }
    });
}

fn cursor_in_clip(window: &WebviewWindow) -> bool {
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

fn place_clipboard(window: &WebviewWindow, anchor: Option<&RECT>) {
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

fn place_audio_at_cursor(window: &WebviewWindow) {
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
    let (x, y) = center_on_cursor(
        area_left,
        area_top,
        area_right,
        area_bottom,
        cursor_x,
        cursor_y,
        width_px,
        height_px,
    );
    let _ = window.set_size(LogicalSize::new(width, height));
    set_outer_pos(window, x.round() as i32, y.round() as i32);
}

fn work_bounds(cursor: POINT) -> Option<(f64, f64, f64, f64)> {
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
        let work = info.rcWork;
        Some((
            work.left as f64,
            work.top as f64,
            work.right as f64,
            work.bottom as f64,
        ))
    }
}

/// Alt+V: компактное окно буфера (как Win+V). В main буфер — через open(..., "clipboard").
pub fn open_clipboard(app: &AppHandle) {
    if clipboard_blocked(app, "clipboard") {
        open(app, "home");
        return;
    }
    remember_paste_target(app);
    let anchor = input_anchor();
    if let Some(state) = app.try_state::<AppState>() {
        // Не трогаем open_mode main — попап живёт отдельно.
        *guard(&state.blur_after) = Instant::now() + Duration::from_millis(280);
    }
    let Some(window) = app.get_webview_window("clipboard") else {
        return;
    };
    place_clipboard(&window, anchor.as_ref());
    show_clip_window(&window);
    place_clipboard(&window, anchor.as_ref());
    watch_clip_dismiss(app.clone());
    defer_boot_place(window.clone(), &CLIP_PLACE_BOOT, anchor);
    let _ = app.emit("clipboard-open", ());
}

pub fn toggle_clipboard(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("clipboard") {
        if window.is_visible().unwrap_or(false) {
            hide_clipboard(app);
            return;
        }
    }
    open_clipboard(app);
}

pub fn hide_audio(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("audio") {
        if let Ok(foreign) = window.hwnd() {
            unsafe {
                let _ = ShowWindow(HWND(foreign.0), SW_HIDE);
            }
        }
        let _ = window.hide();
    }
}

/// Alt+A: компактное окно выхода и микшера, центр на курсоре.
pub fn open_audio(app: &AppHandle) {
    if app
        .try_state::<AppState>()
        .is_some_and(|state| !guard(&state.prefs).features.on("audio"))
    {
        return;
    }
    let Some(window) = app.get_webview_window("audio") else {
        return;
    };
    place_audio_at_cursor(&window);
    show_clip_window(&window);
    place_audio_at_cursor(&window);
    watch_audio_dismiss(app.clone());
    nudge_audio(window.clone());
    let _ = app.emit("audio-open", ());
}

pub fn toggle_audio(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("audio") {
        if window.is_visible().unwrap_or(false) {
            hide_audio(app);
            return;
        }
    }
    open_audio(app);
}

fn watch_audio_dismiss(app: AppHandle) {
    let gen = AUDIO_WATCH.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let mut was_down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        while AUDIO_WATCH.load(Ordering::SeqCst) == gen {
            std::thread::sleep(Duration::from_millis(30));
            let Some(window) = app.get_webview_window("audio") else {
                return;
            };
            if !window.is_visible().unwrap_or(false) {
                return;
            }
            let down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
            if down && !was_down && !cursor_in_clip(&window) {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || hide_audio(&handle));
                return;
            }
            was_down = down;
        }
    });
}

fn nudge_audio(window: WebviewWindow) {
    let boot = AUDIO_PLACE_BOOT.swap(false, Ordering::SeqCst);
    let app = window.app_handle().clone();
    std::thread::spawn(move || {
        let delays: &[u64] = if boot { &[16, 64, 160] } else { &[32] };
        for delay in delays {
            std::thread::sleep(Duration::from_millis(*delay));
            let win = window.clone();
            let _ = app.run_on_main_thread(move || {
                if win.is_visible().unwrap_or(false) {
                    place_audio_at_cursor(&win);
                }
            });
        }
    });
}

pub fn open(app: &AppHandle, mode: &str) {
    let mode = if clipboard_blocked(app, mode) {
        "home"
    } else {
        mode
    };
    // Пока фокус ещё в чужом окне — запомнить цель вставки.
    remember_paste_target(app);
    crate::debug::note("info", format!("open {mode}"));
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
    let covers = covers_monitor(&window);
    // Первый open после старта: is_visible иногда врёт → SizeOnly и дефолт Windows слева.
    let place_kind = if !pinned && MAIN_PLACE_BOOT.load(Ordering::SeqCst) {
        OpenPlace::Place
    } else {
        decide_open_place(pinned, visible, covers, saved.is_some())
    };
    let apply_place = |window: &WebviewWindow| match place_kind {
        OpenPlace::Restore => {
            if let Some(prefs) = saved.as_ref() {
                restore(window, prefs);
            } else {
                place(window);
            }
        }
        OpenPlace::Place => place(window),
        OpenPlace::SizeOnly => apply_fixed_size(window),
        OpenPlace::Leave => {}
    };
    crate::debug::note("info", format!("open {mode} → place"));
    apply_place(&window);
    let _ = window.unminimize();
    let _ = window.set_always_on_top(true);
    let _ = window.set_ignore_cursor_events(false);
    crate::debug::note("info", format!("open {mode} → fit"));
    fit_shape(&window, true);
    let _ = window.show();
    let _ = window.set_focus();
    crate::debug::note("info", format!("open {mode} shown"));
    if matches!(place_kind, OpenPlace::Place | OpenPlace::Restore) {
        apply_place(&window);
        if matches!(place_kind, OpenPlace::Place) {
            defer_boot_place(window.clone(), &MAIN_PLACE_BOOT, None);
        }
    }
    let _ = app.emit("visor-open", mode);
}

fn mode_allowed(mode: &str, features: &Features) -> bool {
    crate::catalog::mode_allowed(mode, features)
}

fn is_known_mode(mode: &str) -> bool {
    matches!(
        mode,
        "home"
            | "clipboard"
            | "audio"
            | "load"
            | "devices"
            | "dispatcher"
            | "translate"
            | "capture"
            | "notes"
            | "obsidian"
            | "tools"
            | "cursor"
            | "chat"
            | "debug"
            | "taskbar"
            | "panel"
            | "settings"
    )
}

/// Открытие панели без явного раздела: home или последний, если настройка включена.
pub fn open_menu(app: &AppHandle) {
    let mode = app
        .try_state::<AppState>()
        .map(|state| {
            let prefs = guard(&state.prefs);
            if prefs.remember_last_mode
                && is_known_mode(&prefs.last_mode)
                && mode_allowed(&prefs.last_mode, &prefs.features)
            {
                prefs.last_mode.clone()
            } else {
                "home".into()
            }
        })
        .unwrap_or_else(|| "home".into());
    open(app, &mode);
}

pub fn toggle(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        hide_main(app);
    } else {
        open_menu(app);
    }
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Показать", true, None::<&str>)?;
    let buffer = MenuItem::with_id(app, "clipboard", "Буфер", true, None::<&str>)?;
    let audio = MenuItem::with_id(app, "audio", "Аудио", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &buffer, &audio, &quit])?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
    TrayIconBuilder::new()
        .icon(icon)
        .tooltip("Lumen  ·  Alt+X")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => open_menu(app),
            "clipboard" => open(app, "clipboard"),
            "audio" => open_audio(app),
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
        return;
    }
    *guard(&state.blur_after) = Instant::now() + Duration::from_millis(200);
    arm_dismiss(&state);
}

/// Нативная перезагрузка webview: контекст JS сбрасывается, даже если поток страницы завис.
pub fn reload_focused(app: &AppHandle) {
    let windows = app.webview_windows();
    let picked = windows
        .iter()
        .find(|(_, window)| window.is_focused().unwrap_or(false))
        .or_else(|| windows.iter().find(|(label, _)| label.as_str() == "main"));
    let Some((label, window)) = picked else {
        return;
    };
    if let Err(err) = reload_labeled(label, window) {
        crate::debug::note("error", format!("reload {label}: {err}"));
    }
}

#[tauri::command]
pub fn reload_window(window: WebviewWindow) -> Result<(), String> {
    let label = window.label().to_string();
    reload_labeled(&label, &window)
}

fn reload_labeled(label: &str, window: &WebviewWindow) -> Result<(), String> {
    crate::debug::note("info", format!("reload {label}"));
    window.reload().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn hide_window(app: AppHandle, label: Option<String>) {
    match label.as_deref() {
        Some("clipboard") => hide_clipboard(&app),
        Some("audio") => hide_audio(&app),
        Some("copied") => hide_copied(&app),
        _ => hide_main(&app),
    }
}

#[tauri::command]
pub fn show_window(app: AppHandle, mode: String) {
    open(&app, &mode);
}

/// Компактный попап буфера (Alt+V). Не путать с show_window("clipboard") — тот открывает main.
#[tauri::command]
pub fn open_clipboard_popup(app: AppHandle) {
    open_clipboard(&app);
}

#[tauri::command]
pub fn open_audio_popup(app: AppHandle) {
    open_audio(&app);
}

#[tauri::command]
pub fn set_audio_follow_plug(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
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
    let _ = window.set_always_on_top(false);
    let _ = window.maximize();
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
pub fn set_autostart(
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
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
pub fn set_remember_last_mode(
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.remember_last_mode = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_last_mode(
    state: tauri::State<'_, AppState>,
    mode: String,
) -> Result<WindowPrefs, String> {
    if !is_known_mode(&mode) {
        return Err(format!("Неизвестный раздел: {mode}"));
    }
    crate::debug::note("info", format!("last-mode {mode} →"));
    let mut prefs = guard(&state.prefs);
    if prefs.last_mode == mode {
        crate::debug::note("info", format!("last-mode {mode} same"));
        return Ok(prefs.clone());
    }
    prefs.last_mode = mode.clone();
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    crate::debug::note("info", format!("last-mode {mode} saved"));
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
pub fn set_hotkey(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    action: String,
    value: String,
) -> Result<WindowPrefs, String> {
    if !crate::hotkeys::known_action(&action) {
        return Err("Неизвестное действие хоткея".into());
    }
    let normalized = crate::hotkeys::normalize(&value);
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        let previous = prefs.hotkeys.insert(action.clone(), normalized);
        if let Err(err) = crate::hotkeys::validate_unique(&prefs) {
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
        let snapshot = prefs.clone();
        write_prefs(&state.root, &snapshot)?;
        snapshot
    };
    crate::hotkeys::apply(&app);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_theme(state: tauri::State<'_, AppState>, value: String) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.theme = crate::models::normalize_theme(&value);
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_clipboard_layout(
    state: tauri::State<'_, AppState>,
    value: String,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.clipboard_layout = crate::models::normalize_clipboard_layout(&value);
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_clipboard_close_on_paste(
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.clipboard_close_on_paste = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_window_size(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    width: f64,
    height: f64,
) -> Result<WindowPrefs, String> {
    let (width, height) = clamp_size(width, height);
    crate::debug::note("info", format!("size {width:.0}×{height:.0} →"));
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        prefs.w = Some(width);
        prefs.h = Some(height);
        prefs.clone()
    };
    if let Some(window) = app.get_webview_window("main") {
        crate::debug::note("info", format!("size {width:.0}×{height:.0} → set_size"));
        let _ = window.set_size(LogicalSize::new(width, height));
        crate::debug::note("info", format!("size {width:.0}×{height:.0} set_size"));
        if snapshot.pinned {
            if let (Some(x), Some(y)) = (snapshot.x, snapshot.y) {
                let (x, y) = clamp_on_screen(&window, x, y, width, height);
                let _ = window.set_position(LogicalPosition::new(x, y));
            }
        }
        crate::debug::note("info", format!("size {width:.0}×{height:.0} → fit"));
        fit_shape(&window, true);
        crate::debug::note("info", format!("size {width:.0}×{height:.0} fit"));
    }
    write_prefs(&state.root, &snapshot)?;
    crate::debug::note("info", format!("size {width:.0}×{height:.0} saved"));
    Ok(snapshot)
}

#[tauri::command]
pub fn set_pinned(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let capturing = capture_open(&app);
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        prefs.pinned = value;
        if !capturing {
            if let Some(window) = app.get_webview_window("main") {
                // Без закрепа не двигаем — FancyZones. Только запоминаем текущую точку.
                store_geometry(&window, &mut prefs);
                if value {
                    // Не вызывать apply_fixed_size здесь: он снова берёт prefs → дедлок.
                    let (width, height) = prefs_size(&prefs);
                    let _ = window.set_size(LogicalSize::new(width, height));
                    if let (Some(x), Some(y)) = (prefs.x, prefs.y) {
                        let (x, y) = clamp_on_screen(&window, x, y, width, height);
                        let _ = window.set_position(LogicalPosition::new(x, y));
                    }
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

#[derive(Debug, Deserialize)]
pub struct WelcomeFlag {
    pub id: String,
    pub on: bool,
}

#[tauri::command]
pub fn finish_welcome(
    state: tauri::State<'_, AppState>,
    features: Vec<WelcomeFlag>,
) -> Result<WindowPrefs, String> {
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        for feature in &features {
            apply_feature(&mut prefs.features, &feature.id, feature.on)?;
        }
        prefs.welcomed = true;
        prefs.clone()
    };
    write_prefs(&state.root, &snapshot)?;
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
        prefs.clone()
    };
    write_prefs(&state.root, &snapshot)?;
    arm_dismiss(&state);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_taskbar_shown(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let before = guard(&state.prefs).taskbar_shown;
    crate::taskbar::set_visible(&state.root, value)?;
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        prefs.taskbar_shown = value;
        prefs.clone()
    };
    if let Err(err) = write_prefs(&state.root, &snapshot) {
        let _ = crate::taskbar::set_visible(&state.root, before);
        guard(&state.prefs).taskbar_shown = before;
        return Err(err);
    }
    crate::dock::sync(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_win_menu(state: tauri::State<'_, AppState>, value: bool) -> Result<WindowPrefs, String> {
    let before = guard(&state.prefs).win_menu;
    if before != value {
        crate::winkey::set_blocked(!value)?;
    }
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        prefs.win_menu = value;
        prefs.clone()
    };
    if let Err(err) = write_prefs(&state.root, &snapshot) {
        if before != value {
            let _ = crate::winkey::set_blocked(!before);
        }
        guard(&state.prefs).win_menu = before;
        return Err(err);
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn set_obsidian_path(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<WindowPrefs, String> {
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
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.obsidian_append_last = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn set_load_color_apps(
    state: tauri::State<'_, AppState>,
    value: bool,
) -> Result<WindowPrefs, String> {
    let mut prefs = guard(&state.prefs);
    prefs.load_color_apps = value;
    let snapshot = prefs.clone();
    write_prefs(&state.root, &snapshot)?;
    Ok(snapshot)
}

#[tauri::command]
pub fn app_status(state: tauri::State<'_, AppState>) -> crate::models::AppStatus {
    crate::models::AppStatus {
        shortcut_error: guard(&state.shortcut_error).clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        adopt_taskbar_screen, center_on_cursor, center_top, clamp_in_monitor, clamp_size,
        decide_clipboard_place,
        decide_open_place, dismiss_armed, load_prefs, near_cursor, near_field, prefs_size, ClipPlace,
        OpenPlace, CLIP_H, CLIP_W, DEFAULT_H, DEFAULT_W, INPUT_GAP, MAX_H, MAX_W, MIN_H, MIN_W,
    };
    use crate::models::WindowPrefs;

    #[test]
    fn legacy_taskbar_flag_becomes_screen_and_keeps_visibility() {
        let mut prefs = WindowPrefs::default();
        prefs.features.set_flag("taskbar", false).unwrap();
        prefs.taskbar_shown = true;
        assert!(adopt_taskbar_screen(&mut prefs, true));
        assert!(prefs.features.on("taskbar"));
        assert!(!prefs.taskbar_shown);
        assert!(!adopt_taskbar_screen(&mut prefs, false));
        assert!(!prefs.taskbar_shown);
    }

    #[test]
    fn size_clamps_to_bounds() {
        assert_eq!(clamp_size(100.0, 100.0), (MIN_W, MIN_H));
        assert_eq!(clamp_size(9000.0, 9000.0), (MAX_W, MAX_H));
        assert_eq!(clamp_size(500.0, 700.0), (500.0, 700.0));
    }

    #[test]
    fn prefs_size_uses_defaults() {
        assert_eq!(prefs_size(&WindowPrefs::default()), (DEFAULT_W, DEFAULT_H));
        let mut prefs = WindowPrefs::default();
        prefs.w = Some(800.0);
        prefs.h = Some(900.0);
        assert_eq!(prefs_size(&prefs), (800.0, 900.0));
    }

    #[test]
    fn load_prefs_keeps_saved_size() {
        let dir = std::env::temp_dir().join(format!("lumen-prefs-{}-keep", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut prefs = WindowPrefs::default();
        prefs.w = Some(520.0);
        prefs.h = Some(890.0);
        super::write_prefs(&dir, &prefs).unwrap();
        let loaded = load_prefs(&dir);
        assert_eq!(loaded.w, Some(520.0));
        assert_eq!(loaded.h, Some(890.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_window_json_is_left_on_disk() {
        let dir = std::env::temp_dir().join(format!("lumen-prefs-{}-broken", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("window.json");
        let raw = b"{\"w\":";
        std::fs::write(&path, raw).unwrap();
        let loaded = load_prefs(&dir);
        assert_eq!(loaded.w, Some(DEFAULT_W));
        assert_eq!(std::fs::read(&path).unwrap(), raw);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clipboard_window_is_compact() {
        assert!(CLIP_W < DEFAULT_W);
        assert!(CLIP_H < DEFAULT_H);
        assert!(CLIP_W <= 420.0);
    }

    #[test]
    fn unpinned_hidden_home_always_places() {
        assert_eq!(
            decide_open_place(false, false, false, true),
            OpenPlace::Place
        );
        assert_eq!(
            decide_open_place(false, false, false, false),
            OpenPlace::Place
        );
    }

    #[test]
    fn unpinned_visible_keeps_size_only() {
        assert_eq!(
            decide_open_place(false, true, false, true),
            OpenPlace::SizeOnly
        );
    }

    #[test]
    fn unpinned_covers_monitor_places() {
        assert_eq!(
            decide_open_place(false, true, true, false),
            OpenPlace::Place
        );
    }

    #[test]
    fn pinned_hidden_restores_or_places() {
        assert_eq!(
            decide_open_place(true, false, false, true),
            OpenPlace::Restore
        );
        assert_eq!(
            decide_open_place(true, false, false, false),
            OpenPlace::Place
        );
    }

    #[test]
    fn pinned_visible_leaves() {
        assert_eq!(decide_open_place(true, true, false, true), OpenPlace::Leave);
    }

    #[test]
    fn clipboard_popup_prefers_anchor_else_cursor() {
        assert_eq!(decide_clipboard_place(true), ClipPlace::NearAnchor);
        assert_eq!(decide_clipboard_place(false), ClipPlace::NearCursor);
    }

    #[test]
    fn audio_popup_centers_on_cursor() {
        let (x, y) = center_on_cursor(0.0, 0.0, 1920.0, 1080.0, 960.0, 540.0, 380.0, 480.0);
        assert!((x - 770.0).abs() < 0.01);
        assert!((y - 300.0).abs() < 0.01);
    }

    #[test]
    fn audio_popup_slides_to_the_nearest_edge() {
        let (x, y) = center_on_cursor(0.0, 0.0, 1920.0, 1080.0, 10.0, 8.0, 380.0, 480.0);
        assert!((x - 0.0).abs() < 0.01);
        assert!((y - 0.0).abs() < 0.01);
        let (x, y) = center_on_cursor(0.0, 0.0, 1920.0, 1080.0, 1900.0, 1050.0, 380.0, 480.0);
        assert!((x - 1540.0).abs() < 0.01);
        assert!((y - 600.0).abs() < 0.01);
    }

    #[test]
    fn audio_popup_stays_on_its_monitor() {
        let (x, y) = center_on_cursor(1920.0, -200.0, 3840.0, 880.0, 1930.0, -180.0, 380.0, 480.0);
        assert!((x - 1920.0).abs() < 0.01);
        assert!((y + 200.0).abs() < 0.01);
    }

    #[test]
    fn near_cursor_sits_below_right() {
        let (x, y) = near_cursor(0.0, 0.0, 1920.0, 1080.0, 100.0, 80.0, 360.0, 480.0);
        assert!((x - (100.0 + INPUT_GAP)).abs() < 0.01);
        assert!((y - (80.0 + INPUT_GAP)).abs() < 0.01);
    }

    #[test]
    fn near_cursor_flips_at_the_edges() {
        let (x, y) = near_cursor(0.0, 0.0, 1920.0, 1080.0, 1800.0, 1000.0, 360.0, 480.0);
        assert!((x - (1800.0 - INPUT_GAP - 360.0)).abs() < 0.01);
        assert!((y - (1000.0 - INPUT_GAP - 480.0)).abs() < 0.01);
    }

    #[test]
    fn dismiss_rules() {
        assert!(!dismiss_armed(true, true, "home"));
        assert!(!dismiss_armed(false, false, "home"));
        assert!(dismiss_armed(false, true, "home"));
        // Буфер в main — как остальные режимы: только close_outside.
        assert!(!dismiss_armed(false, false, "clipboard"));
        assert!(dismiss_armed(false, true, "clipboard"));
        assert!(!dismiss_armed(true, false, "clipboard"));
    }

    #[test]
    fn center_top_is_monitor_middle() {
        let (x, y) = center_top(0.0, 0.0, 1920.0, 1080.0, 460.0, 640.0);
        assert!((x - (1920.0 - 460.0) / 2.0).abs() < 0.01);
        assert!((y - 16.0).abs() < 0.01);
    }

    #[test]
    fn center_top_clamps_on_small_monitor() {
        let (x, y) = center_top(100.0, 50.0, 400.0, 500.0, 460.0, 640.0);
        assert!((x - 100.0).abs() < 0.01);
        assert!((y - 50.0).abs() < 0.01);
    }

    #[test]
    fn clamp_keeps_point_on_screen() {
        let (x, y) = clamp_in_monitor(0.0, 0.0, 1000.0, 800.0, -50.0, -20.0, 460.0, 640.0);
        assert_eq!((x, y), (0.0, 0.0));
        let (x, y) = clamp_in_monitor(0.0, 0.0, 1000.0, 800.0, 900.0, 700.0, 460.0, 640.0);
        assert!((x - 540.0).abs() < 0.01);
        assert!((y - 160.0).abs() < 0.01);
    }

    #[test]
    fn near_field_starts_at_input_and_prefers_below() {
        let (x, y) = near_field(
            0.0, 0.0, 1920.0, 1080.0, 800.0, 40.0, 1400.0, 80.0, 360.0, 480.0,
        );
        assert!((x - 800.0).abs() < 0.01);
        assert!((y - (80.0 + INPUT_GAP)).abs() < 0.01);
    }

    #[test]
    fn near_field_goes_above_when_no_room_below() {
        let (x, y) = near_field(
            0.0, 0.0, 1920.0, 1080.0, 800.0, 700.0, 1000.0, 740.0, 460.0, 640.0,
        );
        assert!((x - 800.0).abs() < 0.01);
        assert!((y - (700.0 - 640.0 - INPUT_GAP)).abs() < 0.01);
    }
}
