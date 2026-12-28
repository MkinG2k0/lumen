//! Нативное GPU-окно быстрого буфера обмена (Alt+V / Win+V) без WebView2.
//!
//! Работает на выделенном потоке `shell::native_ui::runtime` (Direct2D + DirectWrite +
//! DirectComposition), сохраняя фокус активного поля ввода (`WS_EX_NOACTIVATE`),
//! с навигацией стрелками + Enter/Esc через `clipboard_nav`, живым поиском,
//! сеткой/списком, превью изображений, закреплением, сохранением на диск и ресайзом.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_BACK, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowRect, IsWindowVisible,
    LoadCursorW, RegisterClassW, SetCursor, SetForegroundWindow, SetWindowPos, HTCLIENT,
    HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZENWSE, MA_NOACTIVATE,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, WM_CAPTURECHANGED, WM_CHAR,
    WM_CLOSE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCHITTEST, WM_SETCURSOR, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::paste::{input_anchor, remember_paste_target};
use crate::core::debug;
use crate::core::models::ClipDisk;
use crate::core::state::{guard, AppState};
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::runtime::{self, monitor_at_cursor};
use crate::shell::native_ui::{Rect, Theme};
use crate::shell::window::clipboard_nav;
use crate::shell::window::geometry::{
    clamp_clipboard_size, clipboard_prefs_size, decide_clipboard_place, near_cursor, near_field,
    ClipPlace,
};
use crate::shell::window::prefs::write_prefs;

mod paint;

use paint::{compute_layout, HitTarget, Layout, RenderContext, SHADOW_PAD};

const CLASS: windows::core::PCWSTR = w!("Lumen.NativeClipboardPopup");
const WM_MOUSELEAVE: u32 = 0x02A3;
const OPEN_SECS: f32 = 0.14;
const DISMISS_GRACE: Duration = Duration::from_millis(120);
const CLIP_REOPEN_GUARD_MS: u64 = 240;

static OPEN: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static LAST_OPEN_MS: AtomicU64 = AtomicU64::new(0);
static DIALOG_ACTIVE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug, PartialEq)]
enum DragMode {
    None,
    Window {
        start_cx: i32,
        start_cy: i32,
        start_wx: i32,
        start_wy: i32,
    },
    Resize {
        start_cx: i32,
        start_cy: i32,
        start_w: f32,
        start_h: f32,
    },
}

#[derive(Default)]
struct PointerOutcome {
    capture: Option<bool>,
    move_window: Option<(i32, i32)>,
    resize_window: Option<(i32, i32, f32, f32)>,
    save_size: Option<(f64, f64)>,
    focus_search: bool,
    paste_id: Option<String>,
    save_id: Option<String>,
    pin_id: Option<String>,
    remove_id: Option<String>,
    clear_all: bool,
    reload: bool,
    close: bool,
}

struct Popup {
    hwnd: HWND,
    surface: Surface,
    app: AppHandle,
    root: PathBuf,
    scale: f32,
    theme: Theme,
    card_w: f32,
    card_h: f32,
    is_grid: bool,
    show_save: bool,
    items: Vec<ClipDisk>,
    query: String,
    search_focused: bool,
    open_id: Option<String>,
    active_id: Option<String>,
    scroll: f32,
    scroll_target: f32,
    open_start: Instant,
    open_progress: f32,
    last_tick: Instant,
    hover: Option<HitTarget>,
    pressed: Option<HitTarget>,
    drag: DragMode,
    tracking_leave: bool,
    layout: Layout,
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst)
}

pub fn open(app: &AppHandle) {
    if app
        .try_state::<AppState>()
        .is_some_and(|state| !guard(&state.prefs).features.on("clipboard"))
    {
        return;
    }
    remember_paste_target(app);
    let anchor = input_anchor();
    if let Some(state) = app.try_state::<AppState>() {
        *guard(&state.blur_after) = Instant::now() + Duration::from_millis(500);
    }

    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    OPEN.store(true, Ordering::SeqCst);
    LAST_OPEN_MS.store(crate::shell::winkey::monotonic_ms(), Ordering::SeqCst);

    let (theme_name, card_w, card_h, is_grid, show_save) = app
        .try_state::<AppState>()
        .map(|state| {
            let prefs = guard(&state.prefs);
            let (w, h) = clipboard_prefs_size(&prefs);
            (
                prefs.theme.clone(),
                w as f32,
                h as f32,
                prefs.clipboard_layout == "grid",
                prefs.clipboard_show_save_button,
            )
        })
        .unwrap_or_else(|| ("graphite".into(), 360.0, 480.0, true, true));

    let (root, items) = super::list_for_popup(app);
    let handle = app.clone();

    runtime::post(move || {
        runtime::register_ticker(tick_animation);
        if GENERATION.load(Ordering::SeqCst) != generation {
            return;
        }
        if let Err(err) = show_on_ui(
            handle,
            generation,
            root,
            Theme::by_name(&theme_name),
            card_w,
            card_h,
            is_grid,
            show_save,
            items,
            anchor,
        ) {
            close_on_ui();
            OPEN.store(false, Ordering::SeqCst);
            debug::note("warn", format!("Native clipboard popup: {err}"));
        }
    });
}

pub fn hide(_app: &AppHandle) {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    OPEN.store(false, Ordering::SeqCst);
    LAST_OPEN_MS.store(0, Ordering::SeqCst);
    clipboard_nav::stop();
    runtime::post(close_on_ui);
}

pub fn toggle(app: &AppHandle) {
    if is_open() {
        let now = crate::shell::winkey::monotonic_ms();
        let opened = LAST_OPEN_MS.load(Ordering::SeqCst);
        if opened != 0 && now.saturating_sub(opened) < CLIP_REOPEN_GUARD_MS {
            return;
        }
        hide(app);
        return;
    }
    open(app);
}

pub fn refresh_if_open(app: &AppHandle) {
    if !is_open() {
        return;
    }
    let (_, items) = super::list_for_popup(app);
    runtime::post(move || {
        POPUP.with(|slot| {
            if let Ok(mut borrow) = slot.try_borrow_mut() {
                if let Some(popup) = borrow.as_mut() {
                    popup.items = items;
                    popup.ensure_active_id();
                    popup.rebuild_layout();
                    let _ = popup.draw();
                }
            }
        });
    });
}

pub fn handle_nav(dir: &str) {
    let dir_owned = dir.to_string();
    runtime::post(move || {
        let paste_req = POPUP.with(|slot| -> Option<(AppHandle, String)> {
            let Ok(mut borrow) = slot.try_borrow_mut() else {
                return None;
            };
            let popup = borrow.as_mut()?;
            popup.apply_nav(&dir_owned)
        });
        if let Some((app, id)) = paste_req {
            super::paste_by_id(&app, id);
        }
    });
}

pub fn shutdown() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    OPEN.store(false, Ordering::SeqCst);
    clipboard_nav::stop();
    runtime::post(close_on_ui);
}

fn monitor_for_point(pt: POINT) -> (RECT, f32) {
    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let rect = if !hmon.is_invalid() && GetMonitorInfoW(hmon, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            }
        };
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = if !hmon.is_invalid()
            && GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x >= 48
        {
            dpi_x as f32 / 96.0
        } else {
            1.0
        };
        (rect, scale.max(0.5))
    }
}

#[allow(clippy::too_many_arguments)]
fn show_on_ui(
    app: AppHandle,
    generation: u64,
    root: PathBuf,
    theme: Theme,
    card_w: f32,
    card_h: f32,
    is_grid: bool,
    show_save: bool,
    items: Vec<ClipDisk>,
    anchor: Option<RECT>,
) -> Result<(), String> {
    close_on_ui();

    let (card_x_px, card_y_px, scale) = match (decide_clipboard_place(anchor.is_some()), anchor) {
        (ClipPlace::NearAnchor, Some(rect)) => {
            let mid = POINT {
                x: (rect.left + rect.right) / 2,
                y: (rect.top + rect.bottom) / 2,
            };
            let (work, scale) = monitor_for_point(mid);
            let s = f64::from(scale);
            let (x, y) = near_field(
                f64::from(work.left) / s,
                f64::from(work.top) / s,
                f64::from(work.right - work.left) / s,
                f64::from(work.bottom - work.top) / s,
                f64::from(rect.left) / s,
                f64::from(rect.top) / s,
                f64::from(rect.right) / s,
                f64::from(rect.bottom) / s,
                f64::from(card_w),
                f64::from(card_h),
            );
            ((x * s).round() as i32, (y * s).round() as i32, scale)
        }
        _ => {
            let (cursor, mon) = monitor_at_cursor();
            let scale = mon.scale.max(0.5);
            let s = f64::from(scale);
            let (x, y) = near_cursor(
                f64::from(mon.work.left) / s,
                f64::from(mon.work.top) / s,
                f64::from(mon.work.right - mon.work.left) / s,
                f64::from(mon.work.bottom - mon.work.top) / s,
                f64::from(cursor.x) / s,
                f64::from(cursor.y) / s,
                f64::from(card_w),
                f64::from(card_h),
            );
            ((x * s).round() as i32, (y * s).round() as i32, scale)
        }
    };

    let pad_px = (SHADOW_PAD * scale).round() as i32;
    let win_x = card_x_px - pad_px;
    let win_y = card_y_px - pad_px;
    let win_w_px = ((card_w + SHADOW_PAD * 2.0) * scale).round() as i32;
    let win_h_px = ((card_h + SHADOW_PAD * 2.0) * scale).round() as i32;

    let hwnd = create_window(win_x, win_y, win_w_px, win_h_px).map_err(|e| e.to_string())?;
    let surface = with_gpu(|gpu| Surface::new(gpu, hwnd, win_w_px as u32, win_h_px as u32, scale))
        .map_err(|e| e.to_string())?;

    let now = Instant::now();
    let mut popup = Popup {
        hwnd,
        surface,
        app: app.clone(),
        root,
        scale,
        theme,
        card_w,
        card_h,
        is_grid,
        show_save,
        items,
        query: String::new(),
        search_focused: false,
        open_id: None,
        active_id: None,
        scroll: 0.0,
        scroll_target: 0.0,
        open_start: now,
        open_progress: 0.0,
        last_tick: now,
        hover: None,
        pressed: None,
        drag: DragMode::None,
        tracking_leave: false,
        layout: Layout::default(),
    };
    popup.ensure_active_id();
    popup.rebuild_layout();
    popup.draw().map_err(|e| e.to_string())?;

    let hwnd_raw = hwnd.0 as isize;
    POPUP.with(|slot| *slot.borrow_mut() = Some(popup));
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            win_x,
            win_y,
            win_w_px,
            win_h_px,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    runtime::request_animation();
    clipboard_nav::start_for_hwnd(app.clone(), hwnd_raw);
    spawn_dismiss_watcher(app, hwnd_raw, scale, generation);
    Ok(())
}

fn create_window(x: i32, y: i32, w: i32, h: i32) -> windows::core::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let registered = CLASS_REGISTERED.with(|flag| {
            let mut flag = flag.borrow_mut();
            if !*flag {
                let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
                let ok = RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(window_proc),
                    hInstance: instance,
                    hCursor: cursor,
                    lpszClassName: CLASS,
                    ..Default::default()
                }) != 0;
                *flag = ok;
            }
            *flag
        });
        if !registered {
            return Err(windows::core::Error::from_win32());
        }
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Lumen — Буфер обмена"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

fn close_on_ui() {
    let popup = POPUP.with(|slot| slot.borrow_mut().take());
    if let Some(popup) = popup {
        unsafe {
            let _ = ReleaseCapture();
            let _ = DestroyWindow(popup.hwnd);
        }
        let _ = with_gpu(|gpu| {
            gpu.clear_images();
            gpu.trim_gpu();
            Ok(())
        });
        crate::core::debug::trim_working_set();
    }
}

fn spawn_dismiss_watcher(app: AppHandle, hwnd_raw: isize, scale: f32, generation: u64) {
    let opened_at = Instant::now();
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_raw as *mut _);
        let mut was_l = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        let mut was_r = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON.0)) } < 0;
        while GENERATION.load(Ordering::SeqCst) == generation && OPEN.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(25));
            if !unsafe { IsWindowVisible(hwnd).as_bool() } {
                return;
            }
            let l_down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
            let r_down = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON.0)) } < 0;
            let clicked = (l_down && !was_l) || (r_down && !was_r);
            was_l = l_down;
            was_r = r_down;

            if opened_at.elapsed() >= DISMISS_GRACE
                && clicked
                && !DIALOG_ACTIVE.load(Ordering::SeqCst)
                && !cursor_inside_card(hwnd, scale)
            {
                hide(&app);
                return;
            }
        }
    });
}

fn cursor_inside_card(hwnd: HWND, scale: f32) -> bool {
    let mut rect = RECT::default();
    let mut pt = POINT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut rect).is_err() || GetCursorPos(&mut pt).is_err() {
            return true;
        }
    }
    let pad = (SHADOW_PAD * scale).round() as i32;
    pt.x >= rect.left + pad
        && pt.x < rect.right - pad
        && pt.y >= rect.top + pad
        && pt.y < rect.bottom - pad
}

fn tick_animation(now: Instant) -> bool {
    POPUP.with(|slot| {
        let Ok(mut borrow) = slot.try_borrow_mut() else {
            return false;
        };
        let Some(popup) = borrow.as_mut() else {
            return false;
        };
        popup.step(now)
    })
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => {
            let allow_activate = POPUP.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|b| b.as_ref().map(|p| matches!(p.hover, Some(HitTarget::SearchBox))))
                    .unwrap_or(false)
            });
            if !allow_activate {
                return LRESULT(MA_NOACTIVATE as isize);
            }
        }
        WM_NCHITTEST => {
            let hit = POPUP.with(|slot| {
                let Ok(borrow) = slot.try_borrow() else {
                    return HTTRANSPARENT;
                };
                let Some(popup) = borrow.as_ref() else {
                    return HTTRANSPARENT;
                };
                let sx = lparam.0 as i16 as i32;
                let sy = (lparam.0 >> 16) as i16 as i32;
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_err() {
                    return HTTRANSPARENT;
                }
                let lx = (sx - rect.left) as f32 / popup.scale;
                let ly = (sy - rect.top) as f32 / popup.scale;
                if Rect::new(SHADOW_PAD, SHADOW_PAD, popup.card_w, popup.card_h).contains(lx, ly) {
                    HTCLIENT as i32
                } else {
                    HTTRANSPARENT
                }
            });
            return LRESULT(hit as isize);
        }
        WM_SETCURSOR => {
            let id = POPUP.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref().map(|p| {
                            if matches!(p.drag, DragMode::Resize { .. })
                                || matches!(p.hover, Some(HitTarget::ResizeCorner))
                            {
                                IDC_SIZENWSE
                            } else if matches!(p.hover, Some(HitTarget::SearchBox)) {
                                IDC_IBEAM
                            } else if matches!(
                                p.hover,
                                Some(
                                    HitTarget::ClearAll
                                        | HitTarget::Reload
                                        | HitTarget::Hide
                                        | HitTarget::SearchClear
                                        | HitTarget::CardPaste(_)
                                        | HitTarget::CardExpand(_)
                                        | HitTarget::CardSave(_)
                                        | HitTarget::CardPin(_)
                                        | HitTarget::CardRemove(_)
                                )
                            ) {
                                IDC_HAND
                            } else {
                                IDC_ARROW
                            }
                        })
                    })
                    .unwrap_or(IDC_ARROW)
            });
            if let Ok(cursor) = LoadCursorW(None, id) {
                SetCursor(Some(cursor));
                return LRESULT(1);
            }
        }
        WM_CLOSE => {
            GENERATION.fetch_add(1, Ordering::SeqCst);
            OPEN.store(false, Ordering::SeqCst);
            clipboard_nav::stop();
            close_on_ui();
        }
        WM_CAPTURECHANGED => {
            POPUP.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(popup) = borrow.as_mut() {
                        popup.drag = DragMode::None;
                        popup.pressed = None;
                    }
                }
            });
        }
        WM_MOUSELEAVE => {
            POPUP.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(popup) = borrow.as_mut() {
                        popup.tracking_leave = false;
                        if popup.drag == DragMode::None && popup.hover.is_some() {
                            popup.hover = None;
                            let _ = popup.draw();
                        }
                    }
                }
            });
        }
        WM_CHAR => {
            let code = wparam.0 as u32;
            POPUP.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(popup) = borrow.as_mut() {
                        if !popup.search_focused {
                            return;
                        }
                        if code == 8 {
                            // Backspace
                            if popup.query.pop().is_some() {
                                popup.on_query_changed();
                            }
                        } else if code >= 32 {
                            if let Some(ch) = char::from_u32(code) {
                                if popup.query.chars().count() < 80 {
                                    popup.query.push(ch);
                                    popup.on_query_changed();
                                }
                            }
                        }
                    }
                }
            });
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let mut close_now = false;
            let mut paste_req: Option<(AppHandle, String)> = None;
            POPUP.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(popup) = borrow.as_mut() {
                        if vk == VK_ESCAPE.0 {
                            if !popup.query.is_empty() {
                                popup.query.clear();
                                popup.on_query_changed();
                            } else {
                                close_now = true;
                            }
                        } else if vk == VK_RETURN.0 {
                            paste_req = popup.apply_nav("enter");
                        } else if vk == VK_BACK.0 && GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0 {
                            if !popup.query.is_empty() {
                                popup.query.clear();
                                popup.on_query_changed();
                            }
                        }
                    }
                }
            });
            if let Some((app, id)) = paste_req {
                super::paste_by_id(&app, id);
            } else if close_now {
                GENERATION.fetch_add(1, Ordering::SeqCst);
                OPEN.store(false, Ordering::SeqCst);
                clipboard_nav::stop();
                close_on_ui();
            }
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MOUSEWHEEL => {
            let (outcome, app_opt) = POPUP.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return (PointerOutcome::default(), None);
                };
                let Some(popup) = borrow.as_mut() else {
                    return (PointerOutcome::default(), None);
                };
                let out = popup.pointer(message, wparam, lparam);
                (out, Some(popup.app.clone()))
            });

            if let Some(capture) = outcome.capture {
                if capture {
                    let _ = SetCapture(hwnd);
                } else {
                    let _ = ReleaseCapture();
                }
            }
            if outcome.focus_search {
                let _ = SetForegroundWindow(hwnd);
            }
            if let Some((nx, ny)) = outcome.move_window {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if let Some((w_px, h_px, cw, ch)) = outcome.resize_window {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    w_px,
                    h_px,
                    SWP_NOZORDER | SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE,
                );
                POPUP.with(|slot| {
                    if let Ok(mut borrow) = slot.try_borrow_mut() {
                        if let Some(popup) = borrow.as_mut() {
                            popup.card_w = cw;
                            popup.card_h = ch;
                            let _ = with_gpu(|gpu| {
                                popup
                                    .surface
                                    .resize(gpu, w_px as u32, h_px as u32, popup.scale)
                            });
                            popup.rebuild_layout();
                            let _ = popup.draw();
                        }
                    }
                });
            }
            if let Some(app) = app_opt {
                if let Some((w, h)) = outcome.save_size {
                    save_clipboard_size(app.clone(), w, h);
                }
                if let Some(id) = outcome.paste_id {
                    super::paste_by_id(&app, id);
                }
                if let Some(id) = outcome.pin_id {
                    if super::toggle_pin_by_id(&app, &id).is_ok() {
                        refresh_if_open(&app);
                    }
                }
                if let Some(id) = outcome.remove_id {
                    if super::remove_by_id(&app, &id).is_ok() {
                        refresh_if_open(&app);
                    }
                }
                if let Some(id) = outcome.save_id {
                    DIALOG_ACTIVE.store(true, Ordering::SeqCst);
                    let app_clone = app.clone();
                    std::thread::spawn(move || {
                        super::save_item_by_id(&app_clone, &id);
                        DIALOG_ACTIVE.store(false, Ordering::SeqCst);
                    });
                }
                if outcome.clear_all && super::clear_unpinned(&app).is_ok() {
                    refresh_if_open(&app);
                }
                if outcome.reload {
                    refresh_if_open(&app);
                }
            }
            if outcome.close {
                GENERATION.fetch_add(1, Ordering::SeqCst);
                OPEN.store(false, Ordering::SeqCst);
                clipboard_nav::stop();
                close_on_ui();
            }
        }
        _ => return DefWindowProcW(hwnd, message, wparam, lparam),
    }
    LRESULT(0)
}

fn save_clipboard_size(app: AppHandle, w: f64, h: f64) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let (root, snapshot) = {
        let mut prefs = guard(&state.prefs);
        let (cw, ch) = clamp_clipboard_size(w, h);
        prefs.clipboard_w = Some(cw);
        prefs.clipboard_h = Some(ch);
        (state.root.clone(), prefs.clone())
    };
    std::thread::spawn(move || {
        let _ = write_prefs(&root, &snapshot);
    });
}

impl Popup {
    fn filtered_items(&self) -> Vec<&ClipDisk> {
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            return self.items.iter().collect();
        }
        self.items
            .iter()
            .filter(|clip| {
                if clip.kind == "image" {
                    "изображение снимок".contains(&q) || q.chars().count() < 2
                } else {
                    clip.text
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&q)
                }
            })
            .collect()
    }

    fn ensure_active_id(&mut self) {
        let vis = self.filtered_items();
        if vis.is_empty() {
            self.active_id = None;
            return;
        }
        if let Some(ref cur) = self.active_id {
            if vis.iter().any(|c| &c.id == cur) {
                return;
            }
        }
        self.active_id = Some(vis[0].id.clone());
    }

    fn on_query_changed(&mut self) {
        self.scroll = 0.0;
        self.scroll_target = 0.0;
        self.ensure_active_id();
        self.rebuild_layout();
        let _ = self.draw();
    }

    fn rebuild_layout(&mut self) {
        let next_layout = {
            let vis = self.filtered_items();
            with_gpu(|gpu| {
                Ok(compute_layout(
                    gpu,
                    self.card_w,
                    self.card_h,
                    &vis,
                    self.is_grid,
                    self.show_save,
                    self.open_id.as_deref(),
                    !self.query.is_empty(),
                    self.scroll,
                ))
            })
            .ok()
        };
        if let Some(layout) = next_layout {
            self.layout = layout;
        }
        let max_s = self.layout.max_scroll();
        self.scroll = self.scroll.clamp(0.0, max_s);
        self.scroll_target = self.scroll_target.clamp(0.0, max_s);
    }

    fn draw(&self) -> windows::core::Result<()> {
        let vis = self.filtered_items();
        let clear_disabled = self.items.is_empty() || self.items.iter().all(|c| c.pinned);
        let rctx = RenderContext {
            theme: self.theme,
            root: &self.root,
            items: &vis,
            total_items_count: self.items.len(),
            clear_disabled,
            is_grid: self.is_grid,
            query: &self.query,
            search_focused: self.search_focused,
            active_id: self.active_id.as_deref(),
            hover: self.hover.as_ref(),
            layout: &self.layout,
            open_progress: self.open_progress,
        };
        with_gpu(|gpu| self.surface.draw(gpu, |ctx| paint::render(ctx, &rctx)))
    }

    fn step(&mut self, now: Instant) -> bool {
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .min(0.05);
        self.last_tick = now;

        let mut changed = false;
        let mut active = false;

        if self.open_progress < 1.0 {
            let raw = (now.saturating_duration_since(self.open_start).as_secs_f32() / OPEN_SECS)
                .clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - raw).powi(3);
            if (eased - self.open_progress).abs() > 0.0005 {
                self.open_progress = eased;
                changed = true;
            }
            if raw < 1.0 {
                active = true;
            } else {
                self.open_progress = 1.0;
                changed = true;
            }
        }

        let scroll_diff = self.scroll_target - self.scroll;
        if scroll_diff.abs() > 0.25 {
            let factor = 1.0 - (-22.0 * dt).exp();
            self.scroll += scroll_diff * factor;
            self.rebuild_layout();
            changed = true;
            active = true;
        } else if (self.scroll - self.scroll_target).abs() > 0.001 {
            self.scroll = self.scroll_target;
            self.rebuild_layout();
            changed = true;
        }

        if changed {
            let _ = self.draw();
        }
        active
    }

    fn apply_nav(&mut self, dir: &str) -> Option<(AppHandle, String)> {
        let vis = self.filtered_items();
        if vis.is_empty() {
            return None;
        }
        if dir == "enter" {
            let id = self
                .active_id
                .clone()
                .unwrap_or_else(|| vis[0].id.clone());
            return Some((self.app.clone(), id));
        }
        let cur = self
            .active_id
            .as_deref()
            .and_then(|id| vis.iter().position(|c| c.id == id))
            .map(|i| i as isize)
            .unwrap_or(-1);
        let cols = self.layout.cols.max(1) as isize;
        let len = vis.len() as isize;
        let next = if cur < 0 {
            0
        } else {
            match dir {
                "down" => (cur + cols).min(len - 1),
                "up" => (cur - cols).max(0),
                "right" => (cur + 1).min(len - 1),
                "left" => (cur - 1).max(0),
                _ => cur,
            }
        } as usize;
        let next_id = vis[next].id.clone();
        self.active_id = Some(next_id.clone());
        // Прокручиваем активную карточку в видимую область
        if let Some(cl) = self.layout.cards.iter().find(|c| c.id == next_id) {
            let vp = self.layout.viewport;
            if cl.rect.y < vp.y {
                self.scroll_target = (self.scroll + (cl.rect.y - vp.y) - 6.0).max(0.0);
                runtime::request_animation();
            } else if cl.rect.bottom() > vp.bottom() {
                self.scroll_target = (self.scroll + (cl.rect.bottom() - vp.bottom()) + 6.0)
                    .min(self.layout.max_scroll());
                runtime::request_animation();
            }
        }
        let _ = self.draw();
        None
    }

    fn pointer(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> PointerOutcome {
        let mut out = PointerOutcome::default();
        let (lx, ly) = if message == WM_MOUSEWHEEL {
            let sx = lparam.0 as i16 as i32;
            let sy = (lparam.0 >> 16) as i16 as i32;
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(self.hwnd, &mut rect) }.is_err() {
                return out;
            }
            (
                (sx - rect.left) as f32 / self.scale,
                (sy - rect.top) as f32 / self.scale,
            )
        } else {
            let x = lparam.0 as i16 as i32;
            let y = (lparam.0 >> 16) as i16 as i32;
            (x as f32 / self.scale, y as f32 / self.scale)
        };

        match message {
            WM_MOUSEMOVE => {
                if !self.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                        self.tracking_leave = true;
                    }
                }
                match self.drag.clone() {
                    DragMode::Window {
                        start_cx,
                        start_cy,
                        start_wx,
                        start_wy,
                    } => {
                        let mut pt = POINT::default();
                        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                            out.move_window = Some((
                                start_wx + (pt.x - start_cx),
                                start_wy + (pt.y - start_cy),
                            ));
                        }
                    }
                    DragMode::Resize {
                        start_cx,
                        start_cy,
                        start_w,
                        start_h,
                    } => {
                        let mut pt = POINT::default();
                        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                            let dw = (pt.x - start_cx) as f32 / self.scale;
                            let dh = (pt.y - start_cy) as f32 / self.scale;
                            let (cw, ch) =
                                clamp_clipboard_size(f64::from(start_w + dw), f64::from(start_h + dh));
                            let cw = cw as f32;
                            let ch = ch as f32;
                            if (cw - self.card_w).abs() >= 1.0 || (ch - self.card_h).abs() >= 1.0 {
                                let w_px = ((cw + SHADOW_PAD * 2.0) * self.scale).round() as i32;
                                let h_px = ((ch + SHADOW_PAD * 2.0) * self.scale).round() as i32;
                                out.resize_window = Some((w_px, h_px, cw, ch));
                            }
                        }
                    }
                    DragMode::None => {
                        let next_hover = self.layout.hit_test(lx, ly);
                        if next_hover != self.hover {
                            self.hover = next_hover;
                            let _ = self.draw();
                        }
                    }
                }
            }
            WM_LBUTTONDOWN => {
                let hit = self.layout.hit_test(lx, ly);
                self.pressed = hit.clone();
                let was_search = self.search_focused;
                self.search_focused = matches!(hit, Some(HitTarget::SearchBox));
                if self.search_focused {
                    out.focus_search = true;
                }
                if was_search != self.search_focused {
                    let _ = self.draw();
                }

                match hit {
                    Some(HitTarget::HeaderDrag) => {
                        let mut pt = POINT::default();
                        let mut rect = RECT::default();
                        if unsafe {
                            GetCursorPos(&mut pt).is_ok()
                                && GetWindowRect(self.hwnd, &mut rect).is_ok()
                        } {
                            self.drag = DragMode::Window {
                                start_cx: pt.x,
                                start_cy: pt.y,
                                start_wx: rect.left,
                                start_wy: rect.top,
                            };
                            out.capture = Some(true);
                        }
                    }
                    Some(HitTarget::ResizeCorner) => {
                        let mut pt = POINT::default();
                        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                            self.drag = DragMode::Resize {
                                start_cx: pt.x,
                                start_cy: pt.y,
                                start_w: self.card_w,
                                start_h: self.card_h,
                            };
                            out.capture = Some(true);
                        }
                    }
                    Some(_) => {
                        out.capture = Some(true);
                    }
                    None => {}
                }
            }
            WM_LBUTTONUP => {
                let was_resize = matches!(self.drag, DragMode::Resize { .. });
                let was_drag = !matches!(self.drag, DragMode::None);
                self.drag = DragMode::None;
                out.capture = Some(false);
                if was_resize {
                    out.save_size = Some((f64::from(self.card_w), f64::from(self.card_h)));
                    return out;
                }
                let pressed = self.pressed.take();
                if was_drag {
                    return out;
                }
                let hit = self.layout.hit_test(lx, ly);
                if pressed.is_some() && pressed == hit {
                    match hit {
                        Some(HitTarget::Hide) => out.close = true,
                        Some(HitTarget::Reload) => out.reload = true,
                        Some(HitTarget::ClearAll) => {
                            let disabled =
                                self.items.is_empty() || self.items.iter().all(|c| c.pinned);
                            if !disabled {
                                out.clear_all = true;
                            }
                        }
                        Some(HitTarget::SearchClear) => {
                            self.query.clear();
                            self.on_query_changed();
                        }
                        Some(HitTarget::CardPaste(id)) => out.paste_id = Some(id),
                        Some(HitTarget::CardExpand(id)) => {
                            self.open_id = if self.open_id.as_deref() == Some(id.as_str()) {
                                None
                            } else {
                                Some(id)
                            };
                            self.rebuild_layout();
                            let _ = self.draw();
                        }
                        Some(HitTarget::CardSave(id)) => out.save_id = Some(id),
                        Some(HitTarget::CardPin(id)) => out.pin_id = Some(id),
                        Some(HitTarget::CardRemove(id)) => out.remove_id = Some(id),
                        _ => {}
                    }
                }
            }
            WM_MOUSEWHEEL => {
                let delta = (wparam.0 >> 16) as i16;
                if delta != 0 && self.layout.viewport.contains(lx, ly) {
                    let max_scroll = self.layout.max_scroll();
                    if max_scroll > 0.0 {
                        let step = -(f32::from(delta) / 120.0) * 56.0;
                        self.scroll_target = (self.scroll_target + step).clamp(0.0, max_scroll);
                        runtime::request_animation();
                    }
                }
            }
            _ => {}
        }
        out
    }
}
