pub mod drag;
pub mod ghost;
pub mod layout;
pub mod seamless;
pub mod win_snap;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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
    WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_THICKFRAME,
};

use self::ghost::{active_zone_for, animate, measure_window_bounds, place_target_once, MoveRequest};
use self::layout::{
    compute_zone_rects, cycle_plan, find_aligned_zone, find_window_zone, is_aligned_to_zone,
    matches_zone, pick_next_zone, resolve_new_window_target, zone_overlap_match, RectI,
};
use crate::core::models::{WindowPrefs, ZonesPrefs};
use crate::core::state::{guard, AppState};
use crate::shell::dock::icons::{hosted_exe, is_frame_host};
use crate::shell::dock::win32::process_path;
use crate::shell::window::prefs::write_prefs;

const APP_ZONES_FILE: &str = "zones-app-zones.json";

static ZONES_ROOT: OnceLock<PathBuf> = OnceLock::new();
static APP_ZONES_LOADED: AtomicBool = AtomicBool::new(false);
static LAST_APP_ZONE: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();

fn app_zone_map() -> &'static Mutex<HashMap<String, usize>> {
    LAST_APP_ZONE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn app_zones_path(root: &Path) -> PathBuf {
    root.join(APP_ZONES_FILE)
}

fn decode_app_zones(raw: &str) -> HashMap<String, usize> {
    let Ok(parsed) = serde_json::from_str::<HashMap<String, usize>>(raw) else {
        return HashMap::new();
    };
    parsed
        .into_iter()
        .filter(|(k, v)| !k.trim().is_empty() && *v < 16)
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v))
        .collect()
}

fn persist_app_zones(root: &Path, map: &HashMap<String, usize>) {
    if let Ok(json) = serde_json::to_string_pretty(map) {
        let _ = std::fs::write(app_zones_path(root), json);
    }
}

fn ensure_app_zones_loaded(root: &Path) {
    let _ = ZONES_ROOT.set(root.to_path_buf());
    if APP_ZONES_LOADED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Ok(raw) = std::fs::read_to_string(app_zones_path(root)) else {
        return;
    };
    let loaded = decode_app_zones(&raw);
    if loaded.is_empty() {
        return;
    }
    let mut map = app_zone_map().lock().unwrap_or_else(|e| e.into_inner());
    for (k, v) in loaded {
        map.entry(k).or_insert(v);
    }
}

fn process_key(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return None;
    }
    let mut path = process_path(pid)?;
    if is_frame_host(&path) {
        path = hosted_exe(hwnd, pid)?;
    }
    let name = Path::new(&path).file_name()?.to_string_lossy().to_ascii_lowercase();
    (!name.is_empty()).then_some(name)
}

pub(crate) fn remember_window_zone(hwnd: HWND, zone_idx: usize) {
    let Some(key) = process_key(hwnd) else {
        return;
    };
    let snapshot = {
        let mut map = app_zone_map().lock().unwrap_or_else(|e| e.into_inner());
        let prev = map.insert(key, zone_idx);
        (prev != Some(zone_idx)).then(|| map.clone())
    };
    if let (Some(map), Some(root)) = (snapshot, ZONES_ROOT.get()) {
        persist_app_zones(root, &map);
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

struct SeedZonesCtx<'a> {
    prefs: &'a ZonesPrefs,
    found: Vec<(String, usize)>,
}

unsafe extern "system" fn collect_aligned_app_zone(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut SeedZonesCtx<'_>) };
    if !is_eligible_window(hwnd) || unsafe { IsZoomed(hwnd).as_bool() } {
        return BOOL(1);
    }
    let Some(work) = monitor_work_area(hwnd) else {
        return BOOL(1);
    };
    let Some((_, vis, _)) = measure_window_bounds(hwnd) else {
        return BOOL(1);
    };
    let zones = compute_zone_rects(
        work,
        &ctx.prefs.layout,
        &ctx.prefs.custom_zones,
        ctx.prefs.gap,
        ctx.prefs.outer_gap,
    );
    if let Some(idx) = find_aligned_zone(vis, &zones) {
        if let Some(key) = process_key(hwnd) {
            ctx.found.push((key, idx));
        }
    }
    BOOL(1)
}

fn seed_app_zones_from_open_windows(root: &Path, prefs: &ZonesPrefs) {
    let prefs = prefs.clone().clamped();
    let mut ctx = SeedZonesCtx {
        prefs: &prefs,
        found: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(collect_aligned_app_zone),
            LPARAM(&mut ctx as *mut SeedZonesCtx<'_> as isize),
        );
    }
    if ctx.found.is_empty() {
        return;
    }
    let snapshot = {
        let mut map = app_zone_map().lock().unwrap_or_else(|e| e.into_inner());
        let mut changed = false;
        for (key, idx) in ctx.found {
            if map.insert(key, idx) != Some(idx) {
                changed = true;
            }
        }
        changed.then(|| map.clone())
    };
    if let Some(map) = snapshot {
        persist_app_zones(root, &map);
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NewWindowCheck {
    Eligible,
    WaitRetry,
    Reject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceNewResult {
    Skip,
    AlreadyAligned,
    Placed {
        target_idx: usize,
        target_rect: RectI,
        placed_vis: Option<RectI>,
    },
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VerifyNewResult {
    Aligned,
    Reapplied(Option<RectI>),
    Abort,
}

fn is_owned_dialog(has_owner: bool, appwindow: bool, owner_visible: bool) -> bool {
    has_owner && (!appwindow || owner_visible)
}

fn is_borderless_fullscreen(vis: RectI, mon: RectI, zoomed: bool) -> bool {
    !zoomed
        && vis.x <= mon.x + 2
        && vis.y <= mon.y + 2
        && vis.right() >= mon.right() - 2
        && vis.bottom() >= mon.bottom() - 2
}

pub(crate) fn dwm_cloaked_flags(hwnd: HWND) -> u32 {
    let mut cloaked = 0u32;
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
    };
    if ok {
        cloaked
    } else {
        0
    }
}

/// Быстрый отсев заведомо не-приложенческих HWND при получении WinEvent.
pub(crate) fn is_candidate_new_window(hwnd: HWND) -> bool {
    unsafe {
        if hwnd.0.is_null() || hwnd == GetDesktopWindow() || hwnd == GetShellWindow() {
            return false;
        }
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        if GetAncestor(hwnd, GA_ROOT) != hwnd {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CHILD.0) != 0 {
            return false;
        }
        let class = class_name(hwnd);
        if class == "#32770" || is_ignored_class(&class) {
            return false;
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if (ex & WS_EX_NOACTIVATE.0) != 0 {
            return false;
        }
        let appwindow = (ex & WS_EX_APPWINDOW.0) != 0;
        if (ex & WS_EX_TOOLWINDOW.0) != 0 && !appwindow {
            return false;
        }
        true
    }
}

pub(crate) fn classify_new_window(hwnd: HWND) -> NewWindowCheck {
    unsafe {
        if !is_candidate_new_window(hwnd) {
            return NewWindowCheck::Reject;
        }
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return NewWindowCheck::Reject;
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let appwindow = (ex & WS_EX_APPWINDOW.0) != 0;
        let owner = GetWindow(hwnd, GW_OWNER).ok().filter(|o| !o.0.is_null());
        let owner_visible = owner.is_some_and(|o| IsWindowVisible(o).as_bool());
        if is_owned_dialog(owner.is_some(), appwindow, owner_visible) {
            return NewWindowCheck::Reject;
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return NewWindowCheck::WaitRetry;
        }
        if dwm_cloaked_flags(hwnd) != 0 {
            return NewWindowCheck::WaitRetry;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if (style & WS_THICKFRAME.0) == 0 || (style & WS_MAXIMIZEBOX.0) == 0 {
            return NewWindowCheck::Reject;
        }
        let Some((_, vis, _)) = measure_window_bounds(hwnd) else {
            return NewWindowCheck::WaitRetry;
        };
        if vis.w < 260 || vis.h < 180 {
            return NewWindowCheck::WaitRetry;
        }
        let zoomed = IsZoomed(hwnd).as_bool();
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let mon = RectI {
                x: info.rcMonitor.left,
                y: info.rcMonitor.top,
                w: info.rcMonitor.right - info.rcMonitor.left,
                h: info.rcMonitor.bottom - info.rcMonitor.top,
            };
            if is_borderless_fullscreen(vis, mon, zoomed) {
                return NewWindowCheck::Reject;
            }
        }
        NewWindowCheck::Eligible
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
    drag::cancel_pending_new(hwnd);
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
    drag::cancel_pending_new(hwnd);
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

pub(crate) fn place_new_window_in_zone(app: &AppHandle, hwnd: HWND) -> PlaceNewResult {
    let Some(state) = app.try_state::<AppState>() else {
        return PlaceNewResult::Skip;
    };
    let (enabled, prefs) = {
        let guard = guard(&state.prefs);
        (
            is_active(&guard) && guard.zones.snap_new_windows,
            guard.zones.clone().clamped(),
        )
    };
    if !enabled || classify_new_window(hwnd) != NewWindowCheck::Eligible {
        return PlaceNewResult::Skip;
    }
    let Some(work) = monitor_work_area(hwnd) else {
        return PlaceNewResult::Skip;
    };
    let zones = compute_zone_rects(
        work,
        &prefs.layout,
        &prefs.custom_zones,
        prefs.gap,
        prefs.outer_gap,
    );
    if zones.is_empty() {
        return PlaceNewResult::Skip;
    }
    let Some((_, vis, insets)) = measure_window_bounds(hwnd) else {
        return PlaceNewResult::Skip;
    };
    let was_zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    let mut pt = POINT::default();
    let cursor = unsafe { GetCursorPos(&mut pt).is_ok() }.then_some((pt.x, pt.y));
    let remembered = remembered_zone_for(hwnd);
    let Some((target_idx, needs_move)) = resolve_new_window_target(vis, &zones, remembered, cursor)
    else {
        return PlaceNewResult::Skip;
    };

    if !needs_move && !was_zoomed {
        remember_window_zone(hwnd, target_idx);
        seamless::sync_window(&state.root, hwnd, prefs.seamless);
        return PlaceNewResult::AlreadyAligned;
    }

    let target_rect = zones[target_idx];
    let label = process_key(hwnd).unwrap_or_else(|| class_name(hwnd));
    if place_target_once(hwnd, target_rect, insets, was_zoomed) {
        remember_window_zone(hwnd, target_idx);
        seamless::sync_window(&state.root, hwnd, prefs.seamless);
        let placed_vis = measure_window_bounds(hwnd).map(|(_, v, _)| v);
        crate::core::debug::note(
            "info",
            format!(
                "zones: новое окно {label} -> зона {} ({}x{}{})",
                target_idx + 1,
                target_rect.w,
                target_rect.h,
                if was_zoomed { ", из развёрнутого" } else { "" }
            ),
        );
        PlaceNewResult::Placed {
            target_idx,
            target_rect,
            placed_vis,
        }
    } else {
        crate::core::debug::note(
            "debug",
            format!("zones: не удалось разместить новое окно {label}"),
        );
        PlaceNewResult::Failed
    }
}

pub(crate) fn verify_placed_new_window(
    app: &AppHandle,
    hwnd: HWND,
    target_idx: usize,
    target_rect: RectI,
    prev_placed_vis: Option<RectI>,
) -> VerifyNewResult {
    let Some(state) = app.try_state::<AppState>() else {
        return VerifyNewResult::Abort;
    };
    let (enabled, seamless_on) = {
        let guard = guard(&state.prefs);
        (
            is_active(&guard) && guard.zones.snap_new_windows,
            guard.zones.seamless,
        )
    };
    if !enabled {
        return VerifyNewResult::Abort;
    }
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || dwm_cloaked_flags(hwnd) != 0
        {
            return VerifyNewResult::Abort;
        }
    }
    let Some((_, vis, insets)) = measure_window_bounds(hwnd) else {
        return VerifyNewResult::Abort;
    };
    let zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    if !zoomed && is_aligned_to_zone(vis, target_rect) {
        seamless::reapply_if_seamless(hwnd, seamless_on);
        return VerifyNewResult::Aligned;
    }
    if !zoomed
        && prev_placed_vis == Some(vis)
        && (vis.x - target_rect.x).abs() <= 10
        && (vis.y - target_rect.y).abs() <= 10
    {
        seamless::reapply_if_seamless(hwnd, seamless_on);
        return VerifyNewResult::Aligned;
    }
    if place_target_once(hwnd, target_rect, insets, zoomed) {
        seamless::sync_window(&state.root, hwnd, seamless_on);
        let new_vis = measure_window_bounds(hwnd).map(|(_, v, _)| v);
        let label = process_key(hwnd).unwrap_or_else(|| class_name(hwnd));
        crate::core::debug::note(
            "debug",
            format!("zones: доводка нового окна {label} -> зона {}", target_idx + 1),
        );
        VerifyNewResult::Reapplied(new_vis)
    } else {
        VerifyNewResult::Abort
    }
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
    ensure_app_zones_loaded(root);
    win_snap::boot(root, active);
    let prefs = current_zones_prefs(app);
    if active {
        seed_app_zones_from_open_windows(root, &prefs);
    }
    seamless::boot(root, active && prefs.seamless, &prefs);
    drag::sync(app.clone(), active);
}

pub fn sync(app: &AppHandle, root: &Path, active: bool) {
    ensure_app_zones_loaded(root);
    win_snap::sync(root, active);
    let prefs = current_zones_prefs(app);
    if active {
        seed_app_zones_from_open_windows(root, &prefs);
    }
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

#[cfg(test)]
mod tests {
    use super::{decode_app_zones, is_borderless_fullscreen, is_owned_dialog};
    use crate::features::zones::layout::RectI;

    #[test]
    fn maximized_window_is_not_rejected_as_borderless_fullscreen() {
        let mon = RectI {
            x: 0,
            y: 0,
            w: 5120,
            h: 1440,
        };
        assert!(!is_borderless_fullscreen(mon, mon, true));
        assert!(is_borderless_fullscreen(mon, mon, false));
        let smaller = RectI {
            x: 100,
            y: 100,
            w: 1200,
            h: 800,
        };
        assert!(!is_borderless_fullscreen(smaller, mon, false));
    }

    #[test]
    fn owned_dialog_allows_appwindow_with_hidden_owner_but_rejects_visible_owner() {
        assert!(!is_owned_dialog(false, false, false));
        assert!(is_owned_dialog(true, false, false));
        assert!(is_owned_dialog(true, false, true));
        assert!(!is_owned_dialog(true, true, false));
        assert!(is_owned_dialog(true, true, true));
    }

    #[test]
    fn decode_app_zones_normalizes_keys_and_filters_invalid_indices() {
        let raw = r#"{"Browser.exe": 1, "  antigravity.exe ": 2, "": 0, "bad.exe": 99}"#;
        let map = decode_app_zones(raw);
        assert_eq!(map.get("browser.exe"), Some(&1));
        assert_eq!(map.get("antigravity.exe"), Some(&2));
        assert!(!map.contains_key(""));
        assert!(!map.contains_key("bad.exe"));
    }
}
