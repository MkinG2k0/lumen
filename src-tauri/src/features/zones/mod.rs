pub mod drag;
pub mod ghost;
pub mod layout;
pub mod seamless;
pub mod win_snap;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Manager};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetAncestor, GetClassNameW, GetCursorPos, GetDesktopWindow,
    GetForegroundWindow, GetShellWindow, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, IsZoomed, SetForegroundWindow, SetWindowPos, GA_ROOT,
    GWL_EXSTYLE, GWL_STYLE, GW_OWNER, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_CHILD,
    WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_THICKFRAME,
};

use self::ghost::{active_zone_for, animate, measure_window_bounds, place_target_once, MoveRequest};
use self::layout::{
    compute_zone_rects, cycle_plan, find_window_zone, matches_zone, pick_new_window_zone,
    pick_next_zone, zone_overlap_match, RectI,
};
use crate::core::models::{WindowPrefs, ZonesPrefs};
use crate::core::state::{guard, AppState};
use crate::shell::dock::win32::process_path;
use crate::shell::window::prefs::write_prefs;

static LAST_APP_ZONE: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();

fn app_zone_map() -> &'static Mutex<HashMap<String, usize>> {
    LAST_APP_ZONE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn process_key(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return None;
    }
    let path = process_path(pid)?;
    let name = Path::new(&path).file_name()?.to_string_lossy().to_ascii_lowercase();
    (!name.is_empty()).then_some(name)
}

pub(crate) fn remember_window_zone(hwnd: HWND, zone_idx: usize) {
    if let Some(key) = process_key(hwnd) {
        app_zone_map()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, zone_idx);
    }
}

pub(crate) fn remembered_zone_for(hwnd: HWND) -> Option<usize> {
    let key = process_key(hwnd)?;
    app_zone_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .copied()
}

fn is_ignored_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Windows.UI.Core.CoreWindow"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
            | "TaskListThumbnailWnd"
            | "Dwm"
            | "LumenZonesGhost"
            | "LumenZonesOverlay"
    )
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub(crate) fn is_eligible_window(hwnd: HWND) -> bool {
    unsafe {
        if hwnd.0.is_null() || hwnd == GetDesktopWindow() || hwnd == GetShellWindow() {
            return false;
        }
        if !IsWindow(Some(hwnd)).as_bool()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
        {
            return false;
        }
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        if is_ignored_class(&class_name(hwnd)) {
            return false;
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if (ex & WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if (style & (WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0)) == 0 {
            return false;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return false;
        }
        true
    }
}

pub(crate) fn is_eligible_new_window(hwnd: HWND) -> bool {
    if !is_eligible_window(hwnd) {
        return false;
    }
    unsafe {
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.0.is_null()) {
            return false;
        }
        if GetAncestor(hwnd, GA_ROOT) != hwnd {
            return false;
        }
        let class = class_name(hwnd);
        if class == "#32770" {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CHILD.0) != 0 {
            return false;
        }
        if (style & WS_THICKFRAME.0) == 0 || (style & WS_MAXIMIZEBOX.0) == 0 {
            return false;
        }
        let Some((_, vis, _)) = measure_window_bounds(hwnd) else {
            return false;
        };
        if vis.w < 260 || vis.h < 180 {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let mon = info.rcMonitor;
            let mon_w = mon.right - mon.left;
            let mon_h = mon.bottom - mon.top;
            if vis.w >= mon_w && vis.h >= mon_h {
                return false;
            }
        }
        true
    }
}

fn target_window() -> Option<HWND> {
    let hwnd = unsafe { GetForegroundWindow() };
    is_eligible_window(hwnd).then_some(hwnd)
}

pub(crate) fn monitor_work_area(hwnd: HWND) -> Option<RectI> {
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        work_area_for_monitor(monitor)
    }
}

pub(crate) fn monitor_work_area_at(x: i32, y: i32) -> Option<RectI> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        work_area_for_monitor(monitor)
    }
}

unsafe fn work_area_for_monitor(monitor: HMONITOR) -> Option<RectI> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(monitor, &mut info).as_bool() {
        return None;
    }
    let work = info.rcWork;
    let w = work.right - work.left;
    let h = work.bottom - work.top;
    if w <= 0 || h <= 0 {
        return None;
    }
    Some(RectI {
        x: work.left,
        y: work.top,
        w,
        h,
    })
}

struct EnumCtx {
    monitor: HMONITOR,
    zone_rect: RectI,
    stack: Vec<isize>,
}

unsafe extern "system" fn collect_zone_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut EnumCtx) };
    if !is_eligible_window(hwnd) {
        return BOOL(1);
    }
    if unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) } != ctx.monitor {
        return BOOL(1);
    }
    let Some((_, vis, _)) = measure_window_bounds(hwnd) else {
        return BOOL(1);
    };
    if zone_overlap_match(vis, ctx.zone_rect) {
        ctx.stack.push(hwnd.0 as isize);
    }
    BOOL(1)
}

pub(crate) fn focus_zone_window(target: HWND) {
    unsafe {
        let current = GetCurrentThreadId();
        let foreground = GetForegroundWindow();
        let fg_thread = if foreground.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, None)
        };
        let target_thread = GetWindowThreadProcessId(target, None);
        if target_thread != 0 && target_thread != current {
            let _ = AttachThreadInput(current, target_thread, true);
        }
        if fg_thread != 0 && target_thread != 0 && fg_thread != target_thread && fg_thread != current
        {
            let _ = AttachThreadInput(fg_thread, target_thread, true);
        }
        let _ = SetWindowPos(
            target,
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE,
        );
        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);
        if fg_thread != 0 && target_thread != 0 && fg_thread != target_thread && fg_thread != current
        {
            let _ = AttachThreadInput(fg_thread, target_thread, false);
        }
        if target_thread != 0 && target_thread != current {
            let _ = AttachThreadInput(current, target_thread, false);
        }
    }
}

pub fn is_active(prefs: &WindowPrefs) -> bool {
    prefs.features.on("zones") && prefs.zones.enabled
}

pub(crate) fn is_window_in_any_zone(app: &AppHandle, hwnd: HWND) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    let (enabled, prefs) = {
        let guard = guard(&state.prefs);
        (is_active(&guard), guard.zones.clone().clamped())
    };
    if !enabled {
        return false;
    }
    let Some(work) = monitor_work_area(hwnd) else {
        return false;
    };
    let Some((_, vis, _)) = measure_window_bounds(hwnd) else {
        return false;
    };
    let zones = compute_zone_rects(
        work,
        &prefs.layout,
        &prefs.custom_zones,
        prefs.gap,
        prefs.outer_gap,
    );
    find_window_zone(vis, &zones).is_some()
}

pub fn move_active(app: &AppHandle, dir: i32) -> Result<(), String> {
    let Some(state) = app.try_state::<AppState>() else {
        return Err("Состояние ещё не готово".into());
    };
    let (enabled, prefs) = {
        let guard = guard(&state.prefs);
        (is_active(&guard), guard.zones.clone().clamped())
    };
    if !enabled {
        return Ok(());
    }
    let Some(hwnd) = target_window() else {
        return Ok(());
    };
    let Some(work) = monitor_work_area(hwnd) else {
        return Ok(());
    };
    let Some((_, visible_rect, insets)) = measure_window_bounds(hwnd) else {
        return Ok(());
    };
    let was_zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    let zones = compute_zone_rects(
        work,
        &prefs.layout,
        &prefs.custom_zones,
        prefs.gap,
        prefs.outer_gap,
    );
    let active_zone = active_zone_for(hwnd.0 as isize);
    let Some(target_zone) = pick_next_zone(visible_rect, &zones, dir, prefs.wrap, active_zone)
    else {
        return Ok(());
    };
    let current_zone = active_zone.or_else(|| find_window_zone(visible_rect, &zones));
    if !prefs.wrap
        && current_zone == Some(target_zone)
        && matches_zone(visible_rect, zones[target_zone])
    {
        crate::features::devices::mouse_runtime::trigger_screen_zone_bound_haptic();
        return Ok(());
    }
    let to_visible = zones[target_zone];
    remember_window_zone(hwnd, target_zone);
    seamless::sync_window(&state.root, hwnd, enabled && prefs.seamless);

    animate(MoveRequest {
        hwnd: hwnd.0 as isize,
        from_visible: visible_rect,
        to_visible,
        insets,
        was_zoomed,
        target_zone,
        prefs,
    })
}

pub fn cycle_active_zone(app: &AppHandle, dir: i32) -> Result<(), String> {
    let Some(state) = app.try_state::<AppState>() else {
        return Err("Состояние ещё не готово".into());
    };
    let (enabled, prefs) = {
        let guard = guard(&state.prefs);
        (is_active(&guard), guard.zones.clone().clamped())
    };
    if !enabled {
        return Ok(());
    }
    let Some(fg) = target_window() else {
        return Ok(());
    };
    let Some(work) = monitor_work_area(fg) else {
        return Ok(());
    };
    let Some((_, fg_vis, _)) = measure_window_bounds(fg) else {
        return Ok(());
    };
    let zones = compute_zone_rects(
        work,
        &prefs.layout,
        &prefs.custom_zones,
        prefs.gap,
        prefs.outer_gap,
    );
    let zone_rect = find_window_zone(fg_vis, &zones)
        .map(|idx| zones[idx])
        .unwrap_or(fg_vis);
    let fg_monitor = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
    let mut ctx = EnumCtx {
        monitor: fg_monitor,
        zone_rect,
        stack: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(collect_zone_window),
            LPARAM(&mut ctx as *mut EnumCtx as isize),
        );
    }
    let Some((demote, next_raw)) = cycle_plan(&ctx.stack, fg.0 as isize, dir) else {
        crate::features::devices::mouse_runtime::trigger_screen_zone_bound_haptic();
        return Ok(());
    };
    if prefs.mode == "instant" {
        if let Some((hwnd_raw, after_raw)) = demote {
            unsafe {
                let _ = SetWindowPos(
                    HWND(hwnd_raw as *mut _),
                    Some(HWND(after_raw as *mut _)),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        focus_zone_window(HWND(next_raw as *mut _));
        return Ok(());
    }

    let next_hwnd = HWND(next_raw as *mut _);
    let target_visible = measure_window_bounds(next_hwnd)
        .map(|(_, vis, _)| vis)
        .unwrap_or(zone_rect);
    let res = ghost::animate_toast(ghost::ToastRequest {
        hwnd: next_raw,
        target_visible,
        demote,
        dir,
        prefs,
    });
    if res.is_err() {
        if let Some((hwnd_raw, after_raw)) = demote {
            unsafe {
                let _ = SetWindowPos(
                    HWND(hwnd_raw as *mut _),
                    Some(HWND(after_raw as *mut _)),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        focus_zone_window(next_hwnd);
    }
    Ok(())
}

pub(crate) fn snap_window_to_zone(
    app: &AppHandle,
    hwnd: HWND,
    target_zone: usize,
    to_visible: RectI,
) -> Result<(), String> {
    let Some(state) = app.try_state::<AppState>() else {
        return Err("Состояние ещё не готово".into());
    };
    let (enabled, prefs) = {
        let guard = guard(&state.prefs);
        (is_active(&guard), guard.zones.clone().clamped())
    };
    if !enabled || !is_eligible_window(hwnd) {
        return Ok(());
    }
    let Some((_, visible_rect, insets)) = measure_window_bounds(hwnd) else {
        return Ok(());
    };
    let was_zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    remember_window_zone(hwnd, target_zone);
    seamless::sync_window(&state.root, hwnd, enabled && prefs.seamless);

    animate(MoveRequest {
        hwnd: hwnd.0 as isize,
        from_visible: visible_rect,
        to_visible,
        insets,
        was_zoomed,
        target_zone,
        prefs,
    })
}

pub(crate) fn place_new_window_in_zone(app: &AppHandle, hwnd: HWND) -> Result<(), String> {
    let Some(state) = app.try_state::<AppState>() else {
        return Err("Состояние ещё не готово".into());
    };
    let (enabled, prefs) = {
        let guard = guard(&state.prefs);
        (
            is_active(&guard) && guard.zones.snap_new_windows,
            guard.zones.clone().clamped(),
        )
    };
    if !enabled || !is_eligible_new_window(hwnd) {
        return Ok(());
    }
    let Some(work) = monitor_work_area(hwnd) else {
        return Ok(());
    };
    let zones = compute_zone_rects(
        work,
        &prefs.layout,
        &prefs.custom_zones,
        prefs.gap,
        prefs.outer_gap,
    );
    if zones.is_empty() {
        return Ok(());
    }
    let Some((_, vis, insets)) = measure_window_bounds(hwnd) else {
        return Ok(());
    };
    if let Some(existing_idx) = find_window_zone(vis, &zones) {
        remember_window_zone(hwnd, existing_idx);
        seamless::sync_window(&state.root, hwnd, prefs.seamless);
        return Ok(());
    }

    let mut pt = POINT::default();
    let cursor = unsafe { GetCursorPos(&mut pt).is_ok() }.then_some((pt.x, pt.y));
    let remembered = remembered_zone_for(hwnd);
    let Some(target_idx) = pick_new_window_zone(&zones, remembered, cursor) else {
        return Ok(());
    };

    let was_zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    if place_target_once(hwnd, zones[target_idx], insets, was_zoomed) {
        remember_window_zone(hwnd, target_idx);
        seamless::sync_window(&state.root, hwnd, prefs.seamless);
    }
    Ok(())
}

#[tauri::command]
pub async fn set_zones(app: AppHandle, value: ZonesPrefs) -> Result<WindowPrefs, String> {
    let clamped = value.clamped();
    let handle = app.clone();
    let (was_active, now_active, snapshot) = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let (was_active, now_active, was_seamless, now_seamless, snapshot) = {
            let mut prefs = guard(&state.prefs);
            let was = is_active(&prefs);
            let was_s = was && prefs.zones.seamless;
            prefs.zones = clamped;
            let now = is_active(&prefs);
            let now_s = now && prefs.zones.seamless;
            let snapshot = prefs.clone();
            write_prefs(&state.root, &snapshot)?;
            (was, now, was_s, now_s, snapshot)
        };
        if was_active != now_active {
            sync(&handle, &state.root, now_active);
        } else if was_seamless != now_seamless {
            seamless::sync_all(&state.root, now_seamless, &snapshot.zones.clone().clamped());
        }
        Ok::<_, String>((was_active, now_active, snapshot))
    })
    .await??;
    if was_active != now_active {
        let handle = app.clone();
        crate::shell::post_to_main(&app, move || crate::shell::hotkeys::apply(&handle));
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn zones_move(app: AppHandle, dir: i32) -> Result<(), String> {
    move_active(&app, if dir < 0 { -1 } else { 1 })
}

#[tauri::command]
pub fn zones_cycle(app: AppHandle, dir: i32) -> Result<(), String> {
    cycle_active_zone(&app, if dir < 0 { -1 } else { 1 })
}

#[tauri::command]
pub fn zones_fancyzones_layouts() -> Result<Vec<layout::FancyZonesLayout>, String> {
    layout::load_fancyzones_layouts()
}

fn current_zones_prefs(app: &AppHandle) -> ZonesPrefs {
    app.try_state::<AppState>()
        .map(|state| guard(&state.prefs).zones.clone().clamped())
        .unwrap_or_default()
}

pub fn boot(app: &AppHandle, root: &Path, active: bool) {
    win_snap::boot(root, active);
    let prefs = current_zones_prefs(app);
    seamless::boot(root, active && prefs.seamless, &prefs);
    drag::sync(app.clone(), active);
}

pub fn sync(app: &AppHandle, root: &Path, active: bool) {
    win_snap::sync(root, active);
    let prefs = current_zones_prefs(app);
    seamless::sync_all(root, active && prefs.seamless, &prefs);
    drag::sync(app.clone(), active);
    if !active {
        ghost::shutdown();
    }
}

pub fn shutdown() {
    drag::shutdown();
    ghost::shutdown();
    seamless::restore_on_exit();
    win_snap::restore_on_exit();
}
