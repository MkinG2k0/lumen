use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{window::Color, AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetAncestor, GetCursorPos, GetForegroundWindow, GetShellWindow,
    GetWindowLongPtrW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GA_ROOTOWNER, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use super::layout::{dock_visible, edge_from, DockEdge};
use super::start_menu_catalog::{
    self, StartMenuCatalogSnapshot, StartMenuPin,
};
use super::win32::{dock_monitor, strip_popup_chrome, window_rect};
use super::{placed_get, APPS_LABEL, START_LABEL};
use crate::core::models::{DockPrefs, StartMenuPrefs, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::shell::window;

pub(crate) const START_PAD: f64 = 16.0;
pub(crate) const PHONE_SIDEBAR_W: f64 = 310.0;
pub(crate) const PHONE_SIDEBAR_GAP: f64 = 12.0;
pub(crate) const MEDIA_SIDEBAR_W: f64 = 310.0;
pub(crate) const MEDIA_SIDEBAR_GAP: f64 = 12.0;
pub(crate) const CALENDAR_SIDEBAR_W: f64 = 300.0;
pub(crate) const CALENDAR_SIDEBAR_GAP: f64 = 12.0;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartMenuEvent {
    pub open: bool,
    pub seq: u64,
    pub focus_search: bool,
    pub close_ms: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartMenuBoot {
    pub start_menu: StartMenuPrefs,
    pub dock: DockPrefs,
    pub shell_layout: Option<serde_json::Value>,
    pub user_name: String,
    pub user_avatar: String,
    pub user_avatar_color: String,
    pub open: bool,
    pub phone_enabled: bool,
    pub media_enabled: bool,
    pub sensors_enabled: bool,
    pub prayer_enabled: bool,
    pub weather_enabled: bool,
    pub ups_enabled: bool,
}

static OPEN: AtomicBool = AtomicBool::new(false);
static WATCH_GEN: AtomicU64 = AtomicU64::new(0);
static EVENT_GEN: AtomicU64 = AtomicU64::new(0);
static LAST_WIN_TOGGLE_MS: AtomicU64 = AtomicU64::new(0);
static PREV_FG: AtomicIsize = AtomicIsize::new(0);
static WARMUP_STARTED: AtomicBool = AtomicBool::new(false);
static META: Mutex<(f64, f64, f64, String)> = Mutex::new((680.0, 526.0, 12.0, String::new()));

pub(crate) fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst)
}

pub(crate) fn last_win_toggle_ms() -> u64 {
    LAST_WIN_TOGGLE_MS.load(Ordering::Acquire)
}

fn apply_focus_style(win: &tauri::WebviewWindow, allow: bool) {
    let _ = win.set_background_color(Some(Color(0, 0, 0, 0)));
    let _ = win.set_focusable(allow);
    if let Ok(foreign) = win.hwnd() {
        let hwnd = HWND(foreign.0);
        strip_popup_chrome(hwnd, !allow);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let next = if allow {
                (ex & !WS_EX_NOACTIVATE.0) | WS_EX_TOOLWINDOW.0
            } else {
                ex | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0
            };
            if next != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next as isize);
            }
            let flags = if allow {
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED
            } else {
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED
            };
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags);
            if allow {
                let current_thread = GetCurrentThreadId();
                let fg = GetForegroundWindow();
                let fg_thread = if !fg.0.is_null() {
                    GetWindowThreadProcessId(fg, None)
                } else {
                    0
                };
                let attached = fg_thread != 0 && fg_thread != current_thread
                    && AttachThreadInput(current_thread, fg_thread, true).as_bool();
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = BringWindowToTop(hwnd);
                let _ = SetForegroundWindow(hwnd);
                if attached {
                    let _ = AttachThreadInput(current_thread, fg_thread, false);
                }
            }
        }
    }
    if allow {
        let _ = win.set_focus();
    }
}

fn close_anim_ms(dock_hide_ms: Option<u32>) -> u32 {
    match dock_hide_ms {
        Some(ms) => ms.clamp(120, 400),
        None => 140,
    }
}

fn emit_state(app: &AppHandle, open: bool, focus_search: bool, close_ms: u32) -> u64 {
    let seq = EVENT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let payload = StartMenuEvent {
        open,
        seq,
        focus_search,
        close_ms,
    };
    for label in [START_LABEL, APPS_LABEL, super::TOOLS_LABEL] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.emit("start-menu-open", &payload);
        }
    }
    seq
}

fn hide_window(win: &tauri::WebviewWindow) {
    apply_focus_style(win, false);
    if let Ok(foreign) = win.hwnd() {
        unsafe {
            let _ = ShowWindow(HWND(foreign.0), SW_HIDE);
        }
    }
    let _ = win.hide();
}

pub(crate) fn hide_immediate(app: &AppHandle) {
    WATCH_GEN.fetch_add(1, Ordering::SeqCst);
    EVENT_GEN.fetch_add(1, Ordering::SeqCst);
    OPEN.store(false, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window(START_LABEL) {
        let _ = win.set_ignore_cursor_events(true);
        hide_window(&win);
    }
}

pub(crate) fn close(app: &AppHandle) {
    close_inner(app, false);
}

fn restore_previous_focus(prev: isize, start_hwnd: Option<HWND>) {
    unsafe {
        let mut target = HWND(prev as *mut std::ffi::c_void);
        let valid_prev = prev != 0
            && !target.0.is_null()
            && Some(target) != start_hwnd
            && IsWindow(Some(target)).as_bool()
            && IsWindowVisible(target).as_bool()
            && !crate::shell::start_guard::is_protected_shell_window(target);
        if !valid_prev {
            let fg = GetForegroundWindow();
            let need_shell_fallback = Some(fg) == start_hwnd
                || (!fg.0.is_null()
                    && crate::shell::start_guard::is_protected_shell_window(fg));
            if !need_shell_fallback {
                return;
            }
            target = GetShellWindow();
        }
        if target.0.is_null() || Some(target) == start_hwnd {
            return;
        }
        let current_thread = GetCurrentThreadId();
        let fg = GetForegroundWindow();
        let fg_thread = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let attached = fg_thread != 0
            && fg_thread != current_thread
            && AttachThreadInput(current_thread, fg_thread, true).as_bool();
        let _ = SetForegroundWindow(target);
        if attached {
            let _ = AttachThreadInput(current_thread, fg_thread, false);
        }
    }
}

fn close_inner(app: &AppHandle, from_dismiss: bool) {
    WATCH_GEN.fetch_add(1, Ordering::SeqCst);
    let prev = PREV_FG.swap(0, Ordering::AcqRel);
    if !OPEN.swap(false, Ordering::SeqCst) {
        if let Some(win) = app.get_webview_window(START_LABEL) {
            hide_window(&win);
        }
        return;
    }
    if from_dismiss {
        crate::core::debug::note("debug", "start-menu close (dismiss)");
    } else {
        LAST_WIN_TOGGLE_MS.store(crate::shell::winkey::monotonic_ms(), Ordering::Release);
        crate::core::debug::note("debug", "start-menu close");
    }
    let start_hwnd = app
        .get_webview_window(START_LABEL)
        .and_then(|w| w.hwnd().ok())
        .map(|h| HWND(h.0));
    if let Some(win) = app.get_webview_window(START_LABEL) {
        apply_focus_style(&win, false);
        let _ = win.set_ignore_cursor_events(true);
    }
    let dock_hide_ms = super::win32::sync_dock_for_start_menu(app, false);
    let close_ms = close_anim_ms(dock_hide_ms);
    if !from_dismiss {
        restore_previous_focus(prev, start_hwnd);
    }
    let close_seq = emit_state(app, false, false, close_ms);
    let hide_app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(u64::from(close_ms) + 20));
        if EVENT_GEN.load(Ordering::SeqCst) != close_seq {
            return;
        }
        let target = hide_app.clone();
        let _ = hide_app.run_on_main_thread(move || {
            if EVENT_GEN.load(Ordering::SeqCst) != close_seq || is_open() {
                return;
            }
            if let Some(win) = target.get_webview_window(START_LABEL) {
                hide_window(&win);
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn start_menu_rect(
    anchor: Option<(i32, i32, i32, i32)>,
    mon: (i32, i32, i32, i32),
    scale: f64,
    edge: DockEdge,
    card_w: f64,
    extra_left: f64,
    extra_right: f64,
    card_h: f64,
    margin: f64,
    align: &str,
) -> (i32, i32, i32, i32) {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let (mx, my, mw, mh) = mon;
    let pad = (START_PAD * scale).round() as i32;
    let gap = (margin.clamp(0.0, 48.0) * scale).round() as i32;
    let edge_pad = (8.0 * scale).round() as i32;
    let max_content_w = (mw - edge_pad * 2).max(240);
    let cw_menu = (card_w.clamp(480.0, 1100.0) * scale)
        .round()
        .min(max_content_w as f64) as i32;
    let cw_left = (extra_left.max(0.0) * scale).round() as i32;
    let cw_right = (extra_right.max(0.0) * scale).round() as i32;
    let cw = (cw_menu + cw_left + cw_right).min(max_content_w);
    let ch = (card_h.clamp(360.0, 900.0) * scale)
        .round()
        .min((mh - edge_pad * 2).max(240) as f64) as i32;

    let max_x = mx + mw - edge_pad - cw;
    let min_x = mx + edge_pad;
    let max_y = my + mh - edge_pad - ch;
    let min_y = my + edge_pad;

    let clamp_x = |x: i32| if max_x >= min_x { x.clamp(min_x, max_x) } else { min_x };
    let clamp_y = |y: i32| if max_y >= min_y { y.clamp(min_y, max_y) } else { min_y };

    let (card_x, card_y) = if let Some((ax, ay, aw, ah)) = anchor {
        match edge {
            DockEdge::Bottom => {
                let x = if align == "start" {
                    ax - cw_left
                } else {
                    mx + (mw - cw_menu) / 2 - cw_left
                };
                (clamp_x(x), clamp_y(ay - gap - ch))
            }
            DockEdge::Top => {
                let x = if align == "start" {
                    ax - cw_left
                } else {
                    mx + (mw - cw_menu) / 2 - cw_left
                };
                (clamp_x(x), clamp_y(ay + ah + gap))
            }
            DockEdge::Left => {
                let y = if align == "start" {
                    ay
                } else {
                    my + (mh - ch) / 2
                };
                (clamp_x(ax + aw + gap), clamp_y(y))
            }
            DockEdge::Right => {
                let y = if align == "start" {
                    ay
                } else {
                    my + (mh - ch) / 2
                };
                (clamp_x(ax - gap - cw), clamp_y(y))
            }
        }
    } else {
        let taskbar_offset = ((margin.clamp(0.0, 48.0) + 52.0) * scale).round() as i32;
        (
            clamp_x(mx + (mw - cw_menu) / 2 - cw_left),
            clamp_y(my + mh - taskbar_offset - ch),
        )
    };

    (card_x - pad, card_y - pad, cw + pad * 2, ch + pad * 2)
}

fn position_window(app: &AppHandle, focusable: bool) -> bool {
    let Some(win) = app.get_webview_window(START_LABEL) else {
        return false;
    };
    let full_prefs = app
        .try_state::<AppState>()
        .map(|state| guard(&state.prefs).clone())
        .unwrap_or_default();
    let sm_prefs = full_prefs.start_menu.clone();
    let dock_prefs = full_prefs.dock.clone();
    let taskbar_shown = crate::shell::effective_taskbar_shown(&full_prefs);
    let phone_enabled = full_prefs.features.on("phone");
    let media_enabled = full_prefs.features.on("media");

    let extra_left = if sm_prefs.show_media && media_enabled {
        MEDIA_SIDEBAR_GAP + MEDIA_SIDEBAR_W
    } else {
        0.0
    };
    let extra_right = (if sm_prefs.show_phone && phone_enabled {
        PHONE_SIDEBAR_GAP + PHONE_SIDEBAR_W
    } else {
        0.0
    }) + (if sm_prefs.show_calendar {
        CALENDAR_SIDEBAR_GAP + CALENDAR_SIDEBAR_W
    } else {
        0.0
    });
    let total_w = sm_prefs.width as f64 + extra_left + extra_right;

    {
        let mut meta = META.lock().unwrap_or_else(|err| err.into_inner());
        *meta = (
            total_w,
            sm_prefs.height as f64,
            sm_prefs.margin as f64,
            sm_prefs.align.clone(),
        );
    }

    let show_dock = dock_visible(taskbar_shown, dock_prefs.enabled);
    let anchor_slot = if show_dock {
        placed_get(APPS_LABEL)
    } else {
        None
    };

    let (anchor, mon, scale, edge) = if let Some(slot) = anchor_slot {
        (
            Some((slot.rest_x, slot.rest_y, slot.rest_w, slot.rest_h)),
            (slot.mon_x, slot.mon_y, slot.mon_w, slot.mon_h),
            if slot.scale.is_finite() {
                slot.scale.max(0.5)
            } else {
                1.0
            },
            edge_from(slot.edge),
        )
    } else if let Some(m) = dock_monitor(&win, &dock_prefs.monitor) {
        let pos = m.position();
        let size = m.size();
        let scale = m.scale_factor().max(0.5);
        (
            None,
            (pos.x, pos.y, size.width as i32, size.height as i32),
            scale,
            DockEdge::Bottom,
        )
    } else {
        return false;
    };

    let (x, y, w, h) = if let Some(parsed_layout) = super::modules::parse_layout(&full_prefs.shell_layout) {
        let (card_win_x, card_win_y, card_win_w, card_win_h) = start_menu_rect(
            anchor,
            mon,
            scale,
            edge,
            sm_prefs.width as f64,
            0.0,
            0.0,
            sm_prefs.height as f64,
            sm_prefs.margin as f64,
            &sm_prefs.align,
        );
        let pad = (START_PAD * scale).round() as i32;
        let sm_logical = super::modules::LogicalRect {
            x: ((card_win_x + pad) - mon.0) as f64 / scale,
            y: ((card_win_y + pad) - mon.1) as f64 / scale,
            w: ((card_win_w - pad * 2).max(1)) as f64 / scale,
            h: ((card_win_h - pad * 2).max(1)) as f64 / scale,
        };
        let mut base = std::collections::HashMap::new();
        base.insert("start-menu".to_string(), sm_logical);
        if let Some(a) = anchor_slot {
            base.insert(
                "apps".to_string(),
                super::modules::LogicalRect {
                    x: (a.rest_x - mon.0) as f64 / scale,
                    y: (a.rest_y - mon.1) as f64 / scale,
                    w: a.rest_w as f64 / scale,
                    h: a.rest_h as f64 / scale,
                },
            );
        }
        if let Some(t) = placed_get(super::TOOLS_LABEL) {
            base.insert(
                "tools".to_string(),
                super::modules::LogicalRect {
                    x: (t.rest_x - mon.0) as f64 / scale,
                    y: (t.rest_y - mon.1) as f64 / scale,
                    w: t.rest_w as f64 / scale,
                    h: t.rest_h as f64 / scale,
                },
            );
        }
        let screen_w = mon.2 as f64 / scale;
        let screen_h = mon.3 as f64 / scale;
        let mods = super::modules::resolve_standalone_rects(
            &parsed_layout,
            &full_prefs,
            "start-menu",
            base,
            screen_w,
            screen_h,
        );
        let mut min_x = sm_logical.x;
        let mut min_y = sm_logical.y;
        let mut max_x = sm_logical.x + sm_logical.w;
        let mut max_y = sm_logical.y + sm_logical.h;
        for (_, r) in mods {
            min_x = min_x.min(r.x);
            min_y = min_y.min(r.y);
            max_x = max_x.max(r.x + r.w);
            max_y = max_y.max(r.y + r.h);
        }
        let px_x = mon.0 + ((min_x - START_PAD) * scale).round() as i32;
        let px_y = mon.1 + ((min_y - START_PAD) * scale).round() as i32;
        let px_w = (((max_x - min_x) + START_PAD * 2.0) * scale).round().max(1.0) as i32;
        let px_h = (((max_y - min_y) + START_PAD * 2.0) * scale).round().max(1.0) as i32;
        (px_x, px_y, px_w, px_h)
    } else {
        start_menu_rect(
            anchor,
            mon,
            scale,
            edge,
            sm_prefs.width as f64,
            extra_left,
            extra_right,
            sm_prefs.height as f64,
            sm_prefs.margin as f64,
            &sm_prefs.align,
        )
    };

    let _ = win.set_background_color(Some(Color(0, 0, 0, 0)));
    let _ = win.set_size(PhysicalSize::new(w.max(1) as u32, h.max(1) as u32));
    let _ = win.set_position(PhysicalPosition::new(x, y));
    if let Ok(foreign) = win.hwnd() {
        let hwnd = HWND(foreign.0);
        strip_popup_chrome(hwnd, !focusable);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let next = if focusable {
                (ex & !WS_EX_NOACTIVATE.0) | WS_EX_TOOLWINDOW.0
            } else {
                ex | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0
            };
            if next != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next as isize);
            }
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                w.max(1),
                h.max(1),
                SWP_NOACTIVATE,
            );
        }
    }
    true
}

fn watch_dismiss(app: AppHandle) {
    let ticket = WATCH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let opened_at = Instant::now();
    let start_raw = app
        .get_webview_window(START_LABEL)
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
        .unwrap_or(0);
    if start_raw == 0 {
        return;
    }
    let apps_raw = app
        .get_webview_window(APPS_LABEL)
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
        .unwrap_or(0);
    std::thread::spawn(move || {
        let start_hwnd = HWND(start_raw as *mut std::ffi::c_void);
        let apps_hwnd = (apps_raw != 0).then_some(HWND(apps_raw as *mut std::ffi::c_void));
        let mut was_left = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        let mut was_right = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON.0)) } < 0;
        let mut was_esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
        let mut saw_fg = false;
        while WATCH_GEN.load(Ordering::SeqCst) == ticket && is_open() {
            std::thread::sleep(Duration::from_millis(15));
            if !unsafe { IsWindowVisible(start_hwnd).as_bool() } {
                continue;
            }
            let fg = unsafe { GetForegroundWindow() };
            if fg == start_hwnd {
                saw_fg = true;
            } else if saw_fg && opened_at.elapsed() >= Duration::from_millis(250) && !fg.0.is_null()
            {
                let owner = unsafe { GetAncestor(fg, GA_ROOTOWNER) };
                let still_ours = owner == start_hwnd
                    || apps_hwnd.is_some_and(|hwnd| fg == hwnd || owner == hwnd)
                    || crate::shell::start_guard::is_start_transition_for_dismiss(fg);
                if !still_ours {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || close_inner(&handle, true));
                    return;
                }
            }
            let esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
            if esc
                && !was_esc
                && fg != start_hwnd
                && !crate::shell::start_guard::is_suppressing_escape()
            {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || close_inner(&handle, true));
                return;
            }
            was_esc = esc;

            let left = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
            let right = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON.0)) } < 0;
            let pressed = (left && !was_left) || (right && !was_right);
            was_left = left;
            was_right = right;
            if !pressed || opened_at.elapsed() < Duration::from_millis(120) {
                continue;
            }
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt) }.is_err() {
                continue;
            }
            let in_start = point_in_hwnd(start_hwnd, pt);
            let in_apps = apps_hwnd
                .is_some_and(|hwnd| unsafe { IsWindowVisible(hwnd).as_bool() } && point_in_hwnd(hwnd, pt));
            if !in_start && !in_apps {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || close_inner(&handle, true));
                return;
            }
        }
    });
}

fn point_in_hwnd(hwnd: HWND, pt: POINT) -> bool {
    let mut rect = RECT::default();
    if window_rect(hwnd, &mut rect).is_err() {
        return false;
    }
    pt.x >= rect.left && pt.x < rect.right && pt.y >= rect.top && pt.y < rect.bottom
}

fn spawn_open_refresh(app: AppHandle) {
    std::thread::spawn(move || {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let root = state.root.clone();
        if start_menu_catalog::is_loaded() {
            let recent = start_menu_catalog::refresh_recent_only(&root);
            if let Some(win) = app.get_webview_window(START_LABEL) {
                let _ = win.emit("start-menu-recent", &recent);
            }
        } else {
            let snapshot = start_menu_catalog::get_snapshot(&root, false);
            for label in [START_LABEL, "main"] {
                if let Some(win) = app.get_webview_window(label) {
                    let _ = win.emit("start-menu-catalog", &snapshot);
                }
            }
        }
    });
}

pub(crate) fn warmup(app: AppHandle) {
    if start_menu_catalog::is_loaded() || WARMUP_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let root = state.root.clone();
        let snapshot = start_menu_catalog::get_snapshot(&root, false);
        for label in [START_LABEL, "main"] {
            if let Some(win) = app.get_webview_window(label) {
                let _ = win.emit("start-menu-catalog", &snapshot);
            }
        }
    });
}

pub(crate) fn open_with_options(app: &AppHandle, focus_search: bool) -> bool {
    if super::editor::is_open() || crate::features::screenshot::is_overlay_active() {
        return false;
    }
    super::flyout::close(app);
    super::preview_win::hide_now();

    if is_open() {
        let open_seq = emit_state(app, true, focus_search, 0);
        if let Some(win) = app.get_webview_window(START_LABEL) {
            let _ = win.set_ignore_cursor_events(false);
            let _ = win.show();
            apply_focus_style(&win, true);
            position_window(app, true);
        }
        let _ = open_seq;
        spawn_open_refresh(app.clone());
        return true;
    }

    let start_hwnd = app
        .get_webview_window(START_LABEL)
        .and_then(|w| w.hwnd().ok())
        .map(|h| HWND(h.0));
    let apps_hwnd = app
        .get_webview_window(APPS_LABEL)
        .and_then(|w| w.hwnd().ok())
        .map(|h| HWND(h.0));
    let fg = unsafe { GetForegroundWindow() };
    let prev = if !fg.0.is_null()
        && Some(fg) != start_hwnd
        && Some(fg) != apps_hwnd
        && !crate::shell::start_guard::is_protected_shell_window(fg)
    {
        fg.0 as isize
    } else {
        0
    };
    PREV_FG.store(prev, Ordering::Release);

    OPEN.store(true, Ordering::SeqCst);
    LAST_WIN_TOGGLE_MS.store(crate::shell::winkey::monotonic_ms(), Ordering::Release);
    crate::core::debug::note("debug", "start-menu open");

    if let Some(state) = app.try_state::<AppState>() {
        let prefs = guard(&state.prefs);
        if let Some(win) = app.get_webview_window(START_LABEL) {
            let _ = win.emit("start-menu-prefs", &prefs.start_menu);
            let _ = win.emit(
                "dock-prefs",
                &super::DockLive {
                    taskbar_shown: crate::shell::effective_taskbar_shown(&prefs),
                    dock: prefs.dock.clone(),
                    shell_layout: prefs.shell_layout.clone(),
                    sensors_enabled: prefs.features.on("sensors"),
                    phone_enabled: prefs.features.on("phone"),
                    media_enabled: prefs.features.on("media"),
                    prayer_enabled: prefs.features.on("prayer"),
                    weather_enabled: prefs.features.on("weather"),
                    ups_enabled: prefs.features.on("ups"),
                    fullscreen: super::win32::foreground_covers(),
                },
            );
        }
    }

    let _ = super::win32::sync_dock_for_start_menu(app, true);
    let open_seq = emit_state(app, true, focus_search, 0);
    if let Some(win) = app.get_webview_window(START_LABEL) {
        let _ = win.set_ignore_cursor_events(false);
        let _ = win.set_always_on_top(true);
        position_window(app, true);
        let _ = win.show();
        apply_focus_style(&win, true);
        position_window(app, true);

        let nudge_app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(32));
            if EVENT_GEN.load(Ordering::SeqCst) != open_seq {
                return;
            }
            let target = nudge_app.clone();
            let _ = nudge_app.run_on_main_thread(move || {
                if EVENT_GEN.load(Ordering::SeqCst) != open_seq || !is_open() {
                    return;
                }
                position_window(&target, true);
                if let Some(win) = target.get_webview_window(START_LABEL) {
                    if let Ok(foreign) = win.hwnd() {
                        let hwnd = HWND(foreign.0);
                        if unsafe { GetForegroundWindow() } != hwnd {
                            apply_focus_style(&win, true);
                        }
                    }
                }
            });
        });
    }
    watch_dismiss(app.clone());
    spawn_open_refresh(app.clone());
    true
}

pub(crate) fn toggle(app: &AppHandle) -> bool {
    if super::editor::is_open() {
        return false;
    }
    if is_open() {
        close(app);
        return false;
    }
    open_with_options(app, false)
}

pub(crate) fn refocus_if_open(app: &AppHandle) {
    if !is_open() {
        return;
    }
    if let Some(win) = app.get_webview_window(START_LABEL) {
        let _ = win.set_ignore_cursor_events(false);
        let _ = win.set_always_on_top(true);
        let _ = win.show();
        apply_focus_style(&win, true);
        position_window(app, true);
    }
}

pub(crate) fn open_search(app: &AppHandle) -> bool {
    open_with_options(app, true)
}

pub(crate) fn sync_prefs(app: &AppHandle, prefs: &WindowPrefs) {
    let _ = app.emit("start-menu-prefs", &prefs.start_menu);
    if let Some(win) = app.get_webview_window(START_LABEL) {
        let _ = win.emit(
            "dock-prefs",
            &super::DockLive {
                taskbar_shown: crate::shell::effective_taskbar_shown(prefs),
                dock: prefs.dock.clone(),
                shell_layout: prefs.shell_layout.clone(),
                sensors_enabled: prefs.features.on("sensors"),
                phone_enabled: prefs.features.on("phone"),
                media_enabled: prefs.features.on("media"),
                prayer_enabled: prefs.features.on("prayer"),
                weather_enabled: prefs.features.on("weather"),
                ups_enabled: prefs.features.on("ups"),
                fullscreen: super::win32::foreground_covers(),
            },
        );
    }
    if is_open() {
        position_window(app, true);
    }
}

#[tauri::command]
pub fn start_menu_boot(state: State<'_, AppState>) -> StartMenuBoot {
    let prefs = guard(&state.prefs);
    StartMenuBoot {
        start_menu: prefs.start_menu.clone(),
        dock: prefs.dock.clone(),
        shell_layout: prefs.shell_layout.clone(),
        user_name: start_menu_catalog::current_user_name(),
        user_avatar: start_menu_catalog::current_user_avatar(),
        user_avatar_color: start_menu_catalog::current_user_avatar_color(),
        open: is_open(),
        phone_enabled: prefs.features.on("phone"),
        media_enabled: prefs.features.on("media"),
        sensors_enabled: prefs.features.on("sensors"),
        prayer_enabled: prefs.features.on("prayer"),
        weather_enabled: prefs.features.on("weather"),
        ups_enabled: prefs.features.on("ups"),
    }
}

#[tauri::command]
pub async fn set_start_menu(
    app: AppHandle,
    value: StartMenuPrefs,
) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    let snapshot = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let snapshot = {
            let mut prefs = guard(&state.prefs);
            let prev_show_calendar = prefs.start_menu.show_calendar;
            let next_sm = value.clamped();
            if next_sm.show_calendar != prev_show_calendar {
                if let Some(layout_val) = prefs.shell_layout.as_mut() {
                    if let Some(blocks) = layout_val
                        .get_mut("blocks")
                        .and_then(|v| v.as_array_mut())
                    {
                        let mut found = false;
                        for block in blocks.iter_mut() {
                            if block.get("kind").and_then(|k| k.as_str()) == Some("calendar") {
                                if let Some(obj) = block.as_object_mut() {
                                    obj.insert(
                                        "enabled".into(),
                                        serde_json::Value::Bool(next_sm.show_calendar),
                                    );
                                    found = true;
                                }
                            }
                        }
                        if !found && next_sm.show_calendar {
                            blocks.push(serde_json::json!({
                                "id": "calendar",
                                "kind": "calendar",
                                "enabled": true,
                                "whenVisible": "start-menu",
                                "placement": {
                                    "mode": "standalone",
                                    "anchor": {
                                        "target": "start-menu",
                                        "side": "right",
                                        "align": "start",
                                        "gap": 12,
                                        "offset": 0
                                    },
                                    "width": 300,
                                    "height": 320,
                                    "autoSize": false
                                },
                                "settings": {
                                    "showClock": true,
                                    "hour24": true,
                                    "seconds": false,
                                    "showTodayButton": true,
                                    "compact": false
                                }
                            }));
                        }
                    }
                }
            }
            prefs.start_menu = next_sm;
            prefs.clone()
        };
        window::write_prefs(&state.root, &snapshot)?;
        Ok::<_, String>(snapshot)
    })
    .await??;
    let handle = app.clone();
    let snap_for_sync = snapshot.clone();
    crate::shell::run_on_main(&app, move || sync_prefs(&handle, &snap_for_sync)).await?;
    Ok(snapshot)
}

#[tauri::command]
pub async fn start_menu_toggle(app: AppHandle) -> Result<bool, String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || toggle(&handle)).await
}

#[tauri::command]
pub async fn start_menu_close(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || close(&handle)).await
}

#[tauri::command]
pub async fn start_menu_catalog(
    app: AppHandle,
    state: State<'_, AppState>,
    refresh: bool,
) -> Result<StartMenuCatalogSnapshot, String> {
    let root = state.root.clone();
    let snapshot = crate::shell::off_ui(move || start_menu_catalog::get_snapshot(&root, refresh)).await?;
    for label in [START_LABEL, "main"] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.emit("start-menu-catalog", &snapshot);
        }
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn start_menu_set_pins(
    app: AppHandle,
    state: State<'_, AppState>,
    pins: Vec<StartMenuPin>,
) -> Result<Vec<StartMenuPin>, String> {
    let root = state.root.clone();
    let saved = crate::shell::off_ui(move || start_menu_catalog::set_pins(&root, pins)).await??;
    for label in [START_LABEL, "main"] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.emit("start-menu-pins", &saved);
        }
    }
    Ok(saved)
}

#[tauri::command]
pub async fn start_menu_reset_pins(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<StartMenuPin>, String> {
    let root = state.root.clone();
    let saved = crate::shell::off_ui(move || start_menu_catalog::reset_pins(&root)).await??;
    for label in [START_LABEL, "main"] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.emit("start-menu-pins", &saved);
        }
    }
    Ok(saved)
}

#[tauri::command]
pub async fn start_menu_launch(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    as_admin: bool,
) -> Result<(), String> {
    let close_handle = app.clone();
    crate::shell::run_on_main(&app, move || close(&close_handle)).await?;
    let root = state.root.clone();
    let root_for_recent = root.clone();
    crate::shell::off_ui(move || start_menu_catalog::launch_entry(&root, &id, as_admin)).await??;
    let recent =
        crate::shell::off_ui(move || start_menu_catalog::refresh_recent_only(&root_for_recent))
            .await?;
    for label in [START_LABEL, "main"] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.emit("start-menu-recent", &recent);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn start_menu_open_location(app: AppHandle, id: String) -> Result<(), String> {
    let close_handle = app.clone();
    crate::shell::run_on_main(&app, move || close(&close_handle)).await?;
    crate::shell::off_ui(move || start_menu_catalog::open_location(&id)).await?
}

#[tauri::command]
pub async fn start_menu_quick_action(app: AppHandle, action: String) -> Result<(), String> {
    if !start_menu_catalog::is_allowed_quick_action(&action) {
        return Err("Неизвестное действие".into());
    }
    let close_handle = app.clone();
    crate::shell::run_on_main(&app, move || close(&close_handle)).await?;
    crate::shell::off_ui(move || start_menu_catalog::run_quick_action(&action)).await?
}

#[cfg(test)]
mod tests {
    use super::{close_anim_ms, start_menu_rect, START_PAD};
    use crate::shell::dock::layout::DockEdge;

    #[test]
    fn close_anim_ms_clamps_dock_hide_or_uses_default() {
        assert_eq!(close_anim_ms(None), 140);
        assert_eq!(close_anim_ms(Some(50)), 120);
        assert_eq!(close_anim_ms(Some(200)), 200);
        assert_eq!(close_anim_ms(Some(800)), 400);
    }

    #[test]
    fn start_menu_centers_above_bottom_dock() {
        let (x, y, w, h) = start_menu_rect(
            Some((600, 1020, 720, 52)),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Bottom,
            680.0,
            0.0,
            0.0,
            526.0,
            12.0,
            "center",
        );
        let pad = START_PAD as i32;
        assert_eq!(w, 680 + pad * 2);
        assert_eq!(h, 526 + pad * 2);
        // card_x = (1920 - 680)/2 = 620, x = 620 - 16 = 604
        assert_eq!(x, 620 - pad);
        // card_y = 1020 - 12 - 526 = 482, y = 482 - 16 = 466
        assert_eq!(y, 482 - pad);
    }

    #[test]
    fn start_menu_aligns_with_start_of_dock_when_requested() {
        let (x, y, _, _) = start_menu_rect(
            Some((600, 1020, 720, 52)),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Bottom,
            680.0,
            0.0,
            0.0,
            526.0,
            12.0,
            "start",
        );
        let pad = START_PAD as i32;
        assert_eq!(x, 600 - pad);
        assert_eq!(y, 482 - pad);
    }

    #[test]
    fn start_menu_places_beside_side_dock_and_below_top_dock() {
        let pad = START_PAD as i32;
        let (lx, ly, _, _) = start_menu_rect(
            Some((8, 340, 52, 400)),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Left,
            680.0,
            0.0,
            0.0,
            526.0,
            12.0,
            "center",
        );
        assert_eq!(lx, 8 + 52 + 12 - pad);
        assert_eq!(ly, (1080 - 526) / 2 - pad);

        let (tx, ty, _, _) = start_menu_rect(
            Some((600, 8, 720, 52)),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Top,
            680.0,
            0.0,
            0.0,
            526.0,
            12.0,
            "center",
        );
        assert_eq!(tx, (1920 - 680) / 2 - pad);
        assert_eq!(ty, 8 + 52 + 12 - pad);
    }

    #[test]
    fn start_menu_falls_back_above_native_taskbar_when_dock_hidden() {
        let pad = START_PAD as i32;
        let (x, y, w, h) = start_menu_rect(
            None,
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Bottom,
            680.0,
            0.0,
            0.0,
            526.0,
            12.0,
            "center",
        );
        assert_eq!(w, 680 + pad * 2);
        assert_eq!(h, 526 + pad * 2);
        assert_eq!(x, (1920 - 680) / 2 - pad);
        // 1080 - (12 + 52) - 526 = 490
        assert_eq!(y, 490 - pad);
    }

    #[test]
    fn start_menu_rect_keeps_menu_centered_and_expands_right_for_phone_sidebar() {
        let extra = super::PHONE_SIDEBAR_GAP + super::PHONE_SIDEBAR_W;
        let (x, y, w, h) = start_menu_rect(
            Some((600, 1020, 720, 52)),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Bottom,
            680.0,
            0.0,
            extra,
            526.0,
            12.0,
            "center",
        );
        let pad = START_PAD as i32;
        assert_eq!(w, 1002 + pad * 2);
        assert_eq!(h, 526 + pad * 2);
        // Меню Пуск остаётся строго по центру экрана: card_x = (1920 - 680)/2 = 620
        assert_eq!(x, (1920 - 680) / 2 - pad);
        assert_eq!(y, 482 - pad);
    }

    #[test]
    fn start_menu_rect_keeps_menu_centered_and_expands_left_for_media_sidebar() {
        let extra_left = super::MEDIA_SIDEBAR_GAP + super::MEDIA_SIDEBAR_W;
        let (x, y, w, h) = start_menu_rect(
            Some((600, 1020, 720, 52)),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Bottom,
            680.0,
            extra_left,
            0.0,
            526.0,
            12.0,
            "center",
        );
        let pad = START_PAD as i32;
        assert_eq!(w, 1002 + pad * 2);
        assert_eq!(h, 526 + pad * 2);
        // Меню Пуск остаётся по центру: его левый край 620, окно сдвигается влево на 322
        assert_eq!(x, (1920 - 680) / 2 - (extra_left as i32) - pad);
        assert_eq!(y, 482 - pad);
    }

    #[test]
    fn start_menu_rect_clamps_right_edge_on_narrow_monitor() {
        let extra = super::PHONE_SIDEBAR_GAP + super::PHONE_SIDEBAR_W;
        let (x, _, w, _) = start_menu_rect(
            Some((200, 1020, 700, 52)),
            (0, 0, 1100, 1080),
            1.0,
            DockEdge::Bottom,
            680.0,
            0.0,
            extra,
            526.0,
            12.0,
            "center",
        );
        let pad = START_PAD as i32;
        let card_x = x + pad;
        let content_w = w - pad * 2;
        assert_eq!(content_w, 1002);
        assert!(card_x + content_w <= 1100 - 8);
        assert_eq!(card_x, 1100 - 8 - 1002);
    }
}
