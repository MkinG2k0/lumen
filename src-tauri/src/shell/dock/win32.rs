use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetColorizationColor, DwmGetWindowAttribute, DwmSetWindowAttribute, DWMNCRP_DISABLED,
    DWMWA_CLOAKED, DWMWA_NCRENDERING_POLICY, DWMWINDOWATTRIBUTE,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, IsWindowEnabled, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SHQueryUserNotificationState, SetWindowSubclass,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BeginDeferWindowPos, BringWindowToTop, DeferWindowPos,
    EndDeferWindowPos, GetAncestor, GetCursorPos, GetDesktopWindow, GetForegroundWindow,
    GetLastActivePopup, GetShellWindow, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, SendMessageTimeoutW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    ShowWindowAsync, SwitchToThisWindow, ASFW_ANY, GA_ROOT, GA_ROOTOWNER, GWL_EXSTYLE, GWL_STYLE,
    GW_HWNDPREV, HWND_TOP, HWND_TOPMOST, SC_MINIMIZE, SC_RESTORE, SIZE_MINIMIZED, SMTO_ABORTIFHUNG,
    SMTO_BLOCK, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, SW_SHOWNOACTIVATE, WINDOWPOS, WM_NCDESTROY,
    WM_SIZE, WM_SYSCOMMAND, WM_WINDOWPOSCHANGING, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_CLIENTEDGE,
    WS_EX_NOACTIVATE, WS_EX_STATICEDGE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_WINDOWEDGE,
    WS_MAXIMIZEBOX, WS_MINIMIZE, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

use super::layout::{
    bar_place, dock_applied_rect, dock_beside, dock_bounds, dock_ease, dock_edge_span,
    dock_iconic_park, dock_margin_px, dock_peek_px, dock_reveal_rect, dock_visible, edge_from,
    parse_edge, parse_place, point_in_rect, sensors_place, DockEdge,
};
use super::{
    hwnd_labels, place_seqs, placed_get, placed_map, placed_set, sensors_dock_visible, Bounds,
    Placed, APPS_LABEL, DOCK_HWND, EPOCH, HIDE_GEN, RESTORING, REVEALED, SENSORS_LABEL, SHOWN,
    SLIDE_GEN, TOOLS_LABEL,
};
use crate::core::models::DockPrefs;
use crate::core::state::{guard, AppState};

const DOCK_BAR_SUBCLASS: usize = 0x4C55_4D44;
const POPUP_CHROME_SUBCLASS: usize = 0x4C55_5043;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCPAINT: u32 = 0x0085;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_NCACTIVATE: u32 = 0x0086;
const MA_NOACTIVATE: isize = 3;
static INTENTIONAL_HIDE: AtomicBool = AtomicBool::new(false);

fn hide_dock_hwnd(hwnd: HWND) {
    INTENTIONAL_HIDE.store(true, Ordering::SeqCst);
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    INTENTIONAL_HIDE.store(false, Ordering::SeqCst);
}

pub(crate) fn hide_dock_window(window: &tauri::WebviewWindow) {
    let label = window.label();
    {
        let mut map = hwnd_labels()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if let Ok(foreign) = window.hwnd() {
            map.remove(&(foreign.0 as isize));
        }
        map.retain(|_, v| v != label);
    }
    INTENTIONAL_HIDE.store(true, Ordering::SeqCst);
    if let Ok(foreign) = window.hwnd() {
        unsafe {
            let _ = ShowWindow(HWND(foreign.0), SW_HIDE);
        }
    }
    let _ = window.hide();
    INTENTIONAL_HIDE.store(false, Ordering::SeqCst);
}

pub(crate) fn claim_place_seq(label: &str, seq: u64) -> bool {
    let mut map = place_seqs().lock().unwrap_or_else(|err| err.into_inner());
    let current = map.get(label).copied().unwrap_or(0);
    if seq < current {
        return false;
    }
    map.insert(label.to_string(), seq);
    true
}

pub(crate) fn remembered_logical(label: &str) -> f64 {
    placed_get(label).map(|slot| slot.logical_w).unwrap_or(0.0)
}

pub(crate) fn remembered_size(label: &str, fallback_h: u32) -> (f64, f64) {
    placed_get(label)
        .map(|slot| (slot.logical_w, slot.logical_h))
        .unwrap_or(if label == TOOLS_LABEL {
            (280.0, fallback_h as f64)
        } else if label == SENSORS_LABEL {
            (380.0, fallback_h as f64)
        } else {
            (720.0, fallback_h as f64)
        })
}

/// Панель у выбранного края. Приложения по центру, значки у конца края.
/// LogicalPosition до первого show берёт scale 1 и поднимает окно вверх,
/// а WebView2 после show иногда возвращает позицию по умолчанию.
pub(crate) fn place_dock(
    window: &tauri::WebviewWindow,
    prefs: &DockPrefs,
    width: f64,
    height: f64,
    shell_layout: Option<&serde_json::Value>,
) -> Option<f64> {
    if !width.is_finite() || !height.is_finite() || width < 8.0 || height < 8.0 {
        return None;
    }
    let Some(monitor) = dock_monitor(window, &prefs.monitor) else {
        return None;
    };
    let label = window.label().to_string();
    let (edge, end) = bar_place(&label, prefs);
    let pos = monitor.position();
    let size = monitor.size();
    let scale = monitor.scale_factor();
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let eff_margin = prefs.effective_margin();
    let is_notch = prefs.is_notch();
    let (mut x, mut y, mut w, mut h, logical) = dock_bounds(
        pos.x,
        pos.y,
        size.width,
        size.height,
        scale,
        width,
        height,
        eff_margin,
        edge,
        end,
    );
    let apps_slot = placed_get(APPS_LABEL);
    let mut edge = edge;
    let tools_panel = shell_layout
        .and_then(|v| super::modules::parse_layout(&Some(v.clone())))
        .and_then(|l| l.tools_panel);
    let is_companion = label == TOOLS_LABEL || label == SENSORS_LABEL;
    if label == TOOLS_LABEL {
        if let Some(tp) = &tools_panel {
            let (rx, ry, rw, rh) = super::modules::resolve_tools_panel_standalone_px(
                tp,
                w,
                h,
                pos.x,
                pos.y,
                size.width.max(1) as i32,
                size.height.max(1) as i32,
                scale,
                prefs,
                apps_slot.as_ref(),
            );
            x = rx;
            y = ry;
            w = rw;
            h = rh;
            if let Some(apps) = apps_slot {
                edge = edge_from(apps.edge);
            }
        } else if let Some(apps) = apps_slot {
            let gap = (8.0 * scale).round().max(4.0) as i32;
            let (bx, by) = dock_beside(
                (apps.rest_x, apps.rest_y, apps.rest_w, apps.rest_h),
                (w, h),
                parse_place(&prefs.tools_place),
                gap,
            );
            x = bx;
            y = by;
            edge = edge_from(apps.edge);
        }
    } else if label == SENSORS_LABEL {
        if let Some(apps) = apps_slot {
            let gap = (8.0 * scale).round().max(4.0) as i32;
            let place = sensors_place(edge_from(apps.edge), parse_place(&prefs.tools_place));
            let (bx, by) = dock_beside(
                (apps.rest_x, apps.rest_y, apps.rest_w, apps.rest_h),
                (w, h),
                place,
                gap,
            );
            x = bx;
            y = by;
            edge = edge_from(apps.edge);
        }
    }
    let margin_px = dock_margin_px(eff_margin, scale, edge, size.width, size.height, w, h);
    let peek_px = if is_notch {
        0
    } else {
        dock_peek_px(prefs.peek, scale)
    };
    let revealed = !prefs.auto_hide || REVEALED.load(Ordering::SeqCst);
    let span = size.height.max(size.width).max(1) as f64;
    let zone_px = (prefs.reveal_zone as f64 * scale)
        .round()
        .clamp(1.0, span) as i32;
    let mut placed = Placed {
        scale,
        logical_w: width,
        logical_h: height,
        rest_x: x,
        rest_y: y,
        rest_w: w,
        rest_h: h,
        margin_px,
        peek_px,
        mon_x: pos.x,
        mon_y: pos.y,
        mon_w: size.width.max(1) as i32,
        mon_h: size.height.max(1) as i32,
        zone_px,
        zone_width_pct: prefs.reveal_width.clamp(10, 500),
        edge: edge as u8,
        bounds: Bounds {
            x,
            y,
            w: w.max(1),
            h: h.max(1),
        },
    };
    let slides_with_dock = if label == TOOLS_LABEL && tools_panel.is_some() {
        super::modules::module_slides_with_dock(&placed, apps_slot.as_ref())
    } else {
        true
    };
    let (applied_x, applied_y, applied_w, applied_h) = if is_notch || !slides_with_dock {
        (x, y, w.max(1), h.max(1))
    } else if is_companion {
        if let Some(apps) = placed_get(APPS_LABEL) {
            follow_apps(&apps, (x, y, w, h), prefs.auto_hide, revealed)
        } else {
            dock_applied_rect(x, y, w, h, edge, margin_px, peek_px, prefs.auto_hide, revealed)
        }
    } else {
        dock_applied_rect(x, y, w, h, edge, margin_px, peek_px, prefs.auto_hide, revealed)
    };
    placed.bounds = Bounds {
        x: applied_x,
        y: applied_y,
        w: applied_w,
        h: applied_h,
    };
    let unchanged = placed_get(&label).is_some_and(|prev| {
        prev.rest_x == placed.rest_x
            && prev.rest_y == placed.rest_y
            && prev.rest_w == placed.rest_w
            && prev.rest_h == placed.rest_h
            && prev.margin_px == placed.margin_px
            && prev.peek_px == placed.peek_px
            && prev.edge == placed.edge
            && prev.mon_x == placed.mon_x
            && prev.mon_y == placed.mon_y
            && prev.mon_w == placed.mon_w
            && prev.mon_h == placed.mon_h
            && prev.zone_px == placed.zone_px
            && prev.zone_width_pct == placed.zone_width_pct
    });
    if unchanged && prefs.auto_hide {
        return Some(logical);
    }
    if !is_notch {
        SLIDE_GEN.fetch_add(1, Ordering::SeqCst);
    }
    placed_set(&label, placed);
    if let Ok(foreign) = window.hwnd() {
        hwnd_labels()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(foreign.0 as isize, label.clone());
        DOCK_HWND.store(foreign.0 as isize, Ordering::SeqCst);
    }
    apply_bounds(window, placed.bounds);
    if label == APPS_LABEL {
        stick_companion(window, TOOLS_LABEL, &placed, prefs, scale, tools_panel.as_ref());
        stick_companion(window, SENSORS_LABEL, &placed, prefs, scale, None);
    }
    Some(logical)
}

fn stick_companion(
    window: &tauri::WebviewWindow,
    companion_label: &str,
    apps: &Placed,
    prefs: &DockPrefs,
    scale: f64,
    tools_panel: Option<&super::modules::ParsedToolsPanel>,
) {
    let Some(mut comp) = placed_get(companion_label) else {
        return;
    };
    let (x, y, rw, rh) = if companion_label == TOOLS_LABEL {
        if let Some(tp) = tools_panel {
            super::modules::resolve_tools_panel_standalone_px(
                tp,
                comp.rest_w,
                comp.rest_h,
                apps.mon_x,
                apps.mon_y,
                apps.mon_w,
                apps.mon_h,
                scale,
                prefs,
                Some(apps),
            )
        } else {
            let gap = (8.0 * scale).round().max(4.0) as i32;
            let (bx, by) = dock_beside(
                (apps.rest_x, apps.rest_y, apps.rest_w, apps.rest_h),
                (comp.rest_w, comp.rest_h),
                parse_place(&prefs.tools_place),
                gap,
            );
            (bx, by, comp.rest_w, comp.rest_h)
        }
    } else {
        let gap = (8.0 * scale).round().max(4.0) as i32;
        let place = sensors_place(edge_from(apps.edge), parse_place(&prefs.tools_place));
        let (bx, by) = dock_beside(
            (apps.rest_x, apps.rest_y, apps.rest_w, apps.rest_h),
            (comp.rest_w, comp.rest_h),
            place,
            gap,
        );
        (bx, by, comp.rest_w, comp.rest_h)
    };
    comp.scale = scale;
    comp.rest_x = x;
    comp.rest_y = y;
    comp.rest_w = rw;
    comp.rest_h = rh;
    comp.mon_x = apps.mon_x;
    comp.mon_y = apps.mon_y;
    comp.mon_w = apps.mon_w;
    comp.mon_h = apps.mon_h;
    comp.zone_px = apps.zone_px;
    comp.zone_width_pct = apps.zone_width_pct;
    comp.edge = apps.edge;
    let revealed = !prefs.auto_hide || REVEALED.load(Ordering::SeqCst);
    let slides_with_dock = if companion_label == TOOLS_LABEL && tools_panel.is_some() {
        super::modules::module_slides_with_dock(&comp, Some(apps))
    } else {
        true
    };
    let (ax, ay, aw, ah) = if prefs.is_notch() || !slides_with_dock {
        (x, y, comp.rest_w.max(1), comp.rest_h.max(1))
    } else {
        follow_apps(
            apps,
            (x, y, comp.rest_w, comp.rest_h),
            prefs.auto_hide,
            revealed,
        )
    };
    comp.bounds = Bounds {
        x: ax,
        y: ay,
        w: aw,
        h: ah,
    };
    placed_set(companion_label, comp);
    if let Some(comp_window) = window.app_handle().get_webview_window(companion_label) {
        apply_bounds(&comp_window, comp.bounds);
    }
}

pub(crate) fn follow_apps(
    apps: &Placed,
    tools: (i32, i32, i32, i32),
    auto_hide: bool,
    revealed: bool,
) -> (i32, i32, i32, i32) {
    let (ax, ay, _, _) = dock_applied_rect(
        apps.rest_x,
        apps.rest_y,
        apps.rest_w,
        apps.rest_h,
        edge_from(apps.edge),
        apps.margin_px,
        apps.peek_px,
        auto_hide,
        revealed,
    );
    let (x, y, w, h) = tools;
    (x + ax - apps.rest_x, y + ay - apps.rest_y, w, h)
}

pub(crate) fn arm_hotzone(app: &AppHandle) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut hide_at: Option<Instant> = None;
        loop {
            std::thread::sleep(Duration::from_millis(40));
            if !SHOWN.load(Ordering::SeqCst)
                || super::editor::is_open()
                || crate::features::screenshot::is_overlay_active()
            {
                hide_at = None;
                continue;
            }
            let Some(state) = app.try_state::<AppState>() else {
                continue;
            };
            let (auto, shown, enabled, over_fullscreen) = {
                let prefs = guard(&state.prefs);
                (
                    prefs.dock.auto_hide,
                    crate::shell::effective_taskbar_shown(&prefs),
                    prefs.dock.enabled,
                    prefs.dock.over_fullscreen,
                )
            };
            if !dock_visible(shown, enabled) {
                hide_at = None;
                continue;
            }
            if dock_hwnd_needs_restore(auto) {
                let _ = app.clone().run_on_main_thread(move || {
                    if SHOWN.load(Ordering::SeqCst) {
                        pull_dock_back(auto);
                    }
                });
            }
            if !auto {
                hide_at = None;
                continue;
            }
            if super::flyout::is_open()
                || super::start_menu::is_open()
                || super::preview_win::is_hovered()
                || super::tray_drag::is_dragging()
                || super::APP_DRAGGING.load(Ordering::SeqCst)
            {
                hide_at = None;
                if !REVEALED.load(Ordering::SeqCst) {
                    REVEALED.store(true, Ordering::SeqCst);
                    post_slide(&app, true);
                }
                continue;
            }
            if !over_fullscreen && foreground_covers() {
                hide_at = None;
                if REVEALED.load(Ordering::SeqCst) {
                    REVEALED.store(false, Ordering::SeqCst);
                    post_slide(&app, false);
                }
                continue;
            }
            let Some(hot) = cursor_wants_dock() else {
                continue;
            };
            if hot {
                hide_at = None;
                if !REVEALED.load(Ordering::SeqCst) {
                    REVEALED.store(true, Ordering::SeqCst);
                    post_slide(&app, true);
                }
            } else if REVEALED.load(Ordering::SeqCst) {
                let due =
                    hide_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(300));
                if Instant::now() >= *due {
                    hide_at = None;
                    REVEALED.store(false, Ordering::SeqCst);
                    post_slide(&app, false);
                }
            } else {
                hide_at = None;
            }
        }
    });
}

fn reveal_zone_from_slots(slots: &[Placed], anchor: &Placed) -> Option<(i32, i32, i32, i32)> {
    let edge = edge_from(anchor.edge);
    let rects: Vec<(i32, i32, i32, i32)> = slots
        .iter()
        .filter(|slot| {
            slot.edge == anchor.edge && slot.mon_x == anchor.mon_x && slot.mon_y == anchor.mon_y
        })
        .map(|slot| (slot.rest_x, slot.rest_y, slot.rest_w, slot.rest_h))
        .collect();
    let (span_start, span_len) = dock_edge_span(
        edge,
        anchor.mon_x,
        anchor.mon_y,
        anchor.mon_w,
        anchor.mon_h,
        &rects,
    )?;
    Some(dock_reveal_rect(
        anchor.mon_x,
        anchor.mon_y,
        anchor.mon_w,
        anchor.mon_h,
        edge,
        span_start,
        span_len,
        anchor.zone_px,
        anchor.zone_width_pct,
    ))
}

fn cursor_wants_dock() -> Option<bool> {
    let (slots, anchor) = {
        let map = placed_map()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if map.is_empty() {
            return None;
        }
        let anchor = map
            .get(APPS_LABEL)
            .or_else(|| map.values().next())
            .copied()?;
        let slots: Vec<Placed> = map.values().copied().collect();
        (slots, anchor)
    };
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).ok()? };
    let in_zone = reveal_zone_from_slots(&slots, &anchor)
        .is_some_and(|rect| point_in_rect(point.x, point.y, rect));
    if in_zone {
        return Some(true);
    }
    if !REVEALED.load(Ordering::SeqCst) {
        return Some(false);
    }
    Some(slots.iter().any(|slot| {
        let edge = edge_from(slot.edge);
        let pad = slot.margin_px.max(0);
        let hitbox = match edge {
            DockEdge::Bottom => (slot.bounds.x, slot.bounds.y, slot.bounds.w, slot.bounds.h + pad),
            DockEdge::Top => (
                slot.bounds.x,
                slot.bounds.y.saturating_sub(pad),
                slot.bounds.w,
                slot.bounds.h + pad,
            ),
            DockEdge::Left => (
                slot.bounds.x.saturating_sub(pad),
                slot.bounds.y,
                slot.bounds.w + pad,
                slot.bounds.h,
            ),
            DockEdge::Right => (slot.bounds.x, slot.bounds.y, slot.bounds.w + pad, slot.bounds.h),
        };
        point_in_rect(point.x, point.y, hitbox)
    }))
}

pub(crate) async fn reveal_preview_spec(
    app: &AppHandle,
    prefs: &DockPrefs,
    reveal_zone: u32,
    reveal_width: u32,
) -> Option<super::reveal_overlay::OverlaySpec> {
    let reveal_zone = reveal_zone.clamp(1, 1000);
    let reveal_width = reveal_width.clamp(10, 500);
    let edge = parse_edge(&prefs.apps_edge);
    let accent = super::reveal_overlay::resolve_overlay_accent(prefs);
    let label = format!("{reveal_width}% · {reveal_zone} px");

    if SHOWN.load(Ordering::SeqCst) {
        let live = {
            let map = placed_map()
                .lock()
                .unwrap_or_else(|err| err.into_inner());
            map.get(APPS_LABEL)
                .or_else(|| map.values().next())
                .copied()
                .filter(|anchor| edge_from(anchor.edge) == edge)
                .map(|anchor| {
                    let slots: Vec<Placed> = map.values().copied().collect();
                    (anchor, slots)
                })
        };
        if let Some((anchor, slots)) = live {
            let rects: Vec<(i32, i32, i32, i32)> = slots
                .iter()
                .filter(|slot| {
                    slot.edge == anchor.edge
                        && slot.mon_x == anchor.mon_x
                        && slot.mon_y == anchor.mon_y
                })
                .map(|slot| (slot.rest_x, slot.rest_y, slot.rest_w, slot.rest_h))
                .collect();
            if let Some((span_start, span_len)) = dock_edge_span(
                edge,
                anchor.mon_x,
                anchor.mon_y,
                anchor.mon_w,
                anchor.mon_h,
                &rects,
            ) {
                let span = anchor.mon_h.max(anchor.mon_w).max(1) as f64;
                let zone_px = (reveal_zone as f64 * anchor.scale)
                    .round()
                    .clamp(1.0, span) as i32;
                let (x, y, w, h) = dock_reveal_rect(
                    anchor.mon_x,
                    anchor.mon_y,
                    anchor.mon_w,
                    anchor.mon_h,
                    edge,
                    span_start,
                    span_len,
                    zone_px,
                    reveal_width,
                );
                return Some(super::reveal_overlay::OverlaySpec {
                    x,
                    y,
                    w,
                    h,
                    edge,
                    scale: anchor.scale,
                    accent,
                    label,
                });
            }
        }
    }

    let handle = app.clone();
    let prefs_fallback = prefs.clone();
    let label_fallback = label.clone();
    crate::shell::run_on_main(app, move || {
        let win = handle
            .get_webview_window(APPS_LABEL)
            .or_else(|| handle.get_webview_window("main"))?;
        let monitor = dock_monitor(&win, &prefs_fallback.monitor)?;
        let pos = monitor.position();
        let size = monitor.size();
        let raw_scale = monitor.scale_factor();
        let scale = if raw_scale.is_finite() {
            raw_scale.max(0.5)
        } else {
            1.0
        };
        let (apps_w, _) = remembered_size(APPS_LABEL, prefs_fallback.height);
        let (tools_w, _) = remembered_size(TOOLS_LABEL, prefs_fallback.height);
        let h_logical = prefs_fallback.height.max(16) as f64;
        let (ax, ay, aw, ah, _) = dock_bounds(
            pos.x,
            pos.y,
            size.width,
            size.height,
            scale,
            apps_w,
            h_logical,
            prefs_fallback.effective_margin(),
            edge,
            false,
        );
        let (_, _, tw, th, _) = dock_bounds(
            pos.x,
            pos.y,
            size.width,
            size.height,
            scale,
            tools_w,
            h_logical,
            prefs_fallback.effective_margin(),
            edge,
            false,
        );
        let gap = (8.0 * scale).round().max(4.0) as i32;
        let (bx, by) = dock_beside(
            (ax, ay, aw, ah),
            (tw, th),
            parse_place(&prefs_fallback.tools_place),
            gap,
        );
        let mut rects = vec![(ax, ay, aw, ah), (bx, by, tw, th)];
        if prefs_fallback.sensors {
            let (sensors_w, _) = remembered_size(SENSORS_LABEL, prefs_fallback.height);
            let (_, _, sw, sh, _) = dock_bounds(
                pos.x,
                pos.y,
                size.width,
                size.height,
                scale,
                sensors_w,
                h_logical,
                prefs_fallback.effective_margin(),
                edge,
                false,
            );
            let (sx, sy) = dock_beside(
                (ax, ay, aw, ah),
                (sw, sh),
                sensors_place(edge, parse_place(&prefs_fallback.tools_place)),
                gap,
            );
            rects.push((sx, sy, sw, sh));
        }
        let mon_w = size.width.max(1) as i32;
        let mon_h = size.height.max(1) as i32;
        let (span_start, span_len) = dock_edge_span(
            edge,
            pos.x,
            pos.y,
            mon_w,
            mon_h,
            &rects,
        )?;
        let span = mon_h.max(mon_w).max(1) as f64;
        let zone_px = (reveal_zone as f64 * scale).round().clamp(1.0, span) as i32;
        let (x, y, w, h) = dock_reveal_rect(
            pos.x,
            pos.y,
            mon_w,
            mon_h,
            edge,
            span_start,
            span_len,
            zone_px,
            reveal_width,
        );
        Some(super::reveal_overlay::OverlaySpec {
            x,
            y,
            w,
            h,
            edge,
            scale,
            accent,
            label: label_fallback,
        })
    })
    .await
    .ok()
    .flatten()
}

pub(crate) fn sync_dock_for_start_menu(app: &AppHandle, opening: bool) -> Option<u32> {
    if !SHOWN.load(Ordering::SeqCst) {
        return None;
    }
    let state = app.try_state::<AppState>()?;
    let (auto, ms, shown, enabled) = {
        let prefs = guard(&state.prefs);
        let ms = if opening {
            prefs.dock.show_ms
        } else {
            prefs.dock.hide_ms
        };
        (
            prefs.dock.auto_hide,
            ms.min(1500),
            crate::shell::effective_taskbar_shown(&prefs),
            prefs.dock.enabled,
        )
    };
    if !auto || !dock_visible(shown, enabled) {
        return None;
    }
    if opening {
        if crate::features::screenshot::is_overlay_active() {
            return None;
        }
        if !REVEALED.swap(true, Ordering::SeqCst) {
            slide_dock(app, true, ms, true);
            return Some(ms);
        }
        return None;
    }
    if super::flyout::is_open()
        || super::preview_win::is_hovered()
        || super::tray_drag::is_dragging()
        || super::APP_DRAGGING.load(Ordering::SeqCst)
    {
        return None;
    }
    if cursor_wants_dock() != Some(false) {
        return None;
    }
    if REVEALED.swap(false, Ordering::SeqCst) {
        slide_dock(app, false, ms, true);
        return Some(ms);
    }
    None
}

fn post_slide(app: &AppHandle, open: bool) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if open && crate::features::screenshot::is_overlay_active() {
            return;
        }
        if REVEALED.load(Ordering::SeqCst) != open {
            return;
        }
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let (auto, ms, shown, enabled) = {
            let prefs = guard(&state.prefs);
            let ms = if open {
                prefs.dock.show_ms
            } else {
                prefs.dock.hide_ms
            };
            (
                prefs.dock.auto_hide,
                ms,
                crate::shell::effective_taskbar_shown(&prefs),
                prefs.dock.enabled,
            )
        };
        if !SHOWN.load(Ordering::SeqCst) || !auto || !dock_visible(shown, enabled) {
            return;
        }
        slide_dock(&app, open, ms.min(1500), true);
    });
}

pub(crate) fn dock_monitor(window: &tauri::WebviewWindow, which: &str) -> Option<tauri::Monitor> {
    let Ok(monitors) = window.available_monitors() else {
        return None;
    };
    if which == "cursor" {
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
    }
    window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.into_iter().next())
}

pub(crate) fn apply_bounds(window: &tauri::WebviewWindow, bounds: Bounds) {
    if !bounds_match(window, bounds) {
        let _ = window.set_size(PhysicalSize::new(
            bounds.w.max(1) as u32,
            bounds.h.max(1) as u32,
        ));
        let _ = window.set_position(PhysicalPosition::new(bounds.x, bounds.y));
        if let Ok(foreign) = window.hwnd() {
            unsafe {
                let _ = SetWindowPos(
                    HWND(foreign.0),
                    None,
                    bounds.x,
                    bounds.y,
                    bounds.w.max(1),
                    bounds.h.max(1),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
    if let Ok(foreign) = window.hwnd() {
        strip_chrome(HWND(foreign.0));
    }
}

fn bounds_match(window: &tauri::WebviewWindow, bounds: Bounds) -> bool {
    let Ok(foreign) = window.hwnd() else {
        return false;
    };
    let mut rect = RECT::default();
    if window_rect(HWND(foreign.0), &mut rect).is_err() {
        return false;
    }
    (rect.left - bounds.x).abs() <= 1
        && (rect.top - bounds.y).abs() <= 1
        && ((rect.right - rect.left) - bounds.w).abs() <= 1
        && ((rect.bottom - rect.top) - bounds.h).abs() <= 1
}

fn reveal(app: &AppHandle, window: &tauri::WebviewWindow) {
    let _ = window.set_always_on_top(true);
    let _ = window.show();
    present_without_focus(window);
    let app = app.clone();
    let window = window.clone();
    let focus = app.clone();
    let _ = app.run_on_main_thread(move || {
        present_without_focus(&window);
        let Some(main) = focus.get_webview_window("main") else {
            return;
        };
        if main.is_visible().unwrap_or(false) {
            let _ = main.set_focus();
        }
    });
}

#[link(name = "uxtheme")]
extern "system" {
    fn SetWindowTheme(hwnd: HWND, sub_app: *const u16, sub_id: *const u16) -> i32;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChromeSubclass {
    Dock,
    Popup,
}

/// Win11 рисует свернуть / развернуть / закрыть под полупрозрачным webview.
pub(crate) fn strip_chrome(hwnd: HWND) {
    unsafe {
        let root = GetAncestor(hwnd, GA_ROOT);
        apply_strip_opts(
            if root.0.is_null() { hwnd } else { root },
            true,
            ChromeSubclass::Dock,
        );
    }
}

pub(crate) fn strip_popup_chrome(hwnd: HWND, no_activate: bool) {
    unsafe {
        let root = GetAncestor(hwnd, GA_ROOT);
        apply_strip_opts(
            if root.0.is_null() { hwnd } else { root },
            no_activate,
            ChromeSubclass::Popup,
        );
    }
}

fn apply_strip_opts(hwnd: HWND, no_activate: bool, subclass: ChromeSubclass) {
    match subclass {
        ChromeSubclass::Dock => install_dock_subclass(hwnd),
        ChromeSubclass::Popup => install_popup_subclass(hwnd),
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let stripped = (style
            & !(WS_CAPTION.0
                | WS_THICKFRAME.0
                | WS_SYSMENU.0
                | WS_MINIMIZEBOX.0
                | WS_MAXIMIZEBOX.0
                | WS_MINIMIZE.0))
            | WS_POPUP.0;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        // Панель, не приложение: Win+D перебирает окна без WS_EX_TOOLWINDOW.
        let mut ex_stripped = (ex
            & !(WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0 | WS_EX_STATICEDGE.0 | WS_EX_APPWINDOW.0))
            | WS_EX_TOOLWINDOW.0;
        if no_activate {
            ex_stripped |= WS_EX_NOACTIVATE.0;
        } else {
            ex_stripped &= !WS_EX_NOACTIVATE.0;
        }
        let blanked = blank_caption(hwnd);
        if stripped != style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, stripped as isize);
        }
        if ex_stripped != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_stripped as isize);
        }
        let policy = DWMNCRP_DISABLED.0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &policy as *const _ as *const _,
            std::mem::size_of_val(&policy) as u32,
        );
        // Угол и цвет рамки: иначе DWM оставляет кнопки заливки за прозрачным фоном.
        dwm_i32(hwnd, 33, 1);
        dwm_u32(hwnd, 34, 0xFFFF_FFFE);
        dwm_u32(hwnd, 35, 0xFFFF_FFFE);
        dwm_u32(hwnd, 36, 0);
        let changed = blanked || stripped != style || ex_stripped != ex;
        if changed || chrome_unflushed(hwnd) {
            let empty = [0u16];
            let _ = SetWindowTheme(hwnd, empty.as_ptr(), empty.as_ptr());
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

fn blank_caption(hwnd: HWND) -> bool {
    unsafe {
        if GetWindowTextLengthW(hwnd) <= 0 {
            return false;
        }
        SetWindowTextW(hwnd, windows::core::w!("")).is_ok()
    }
}

fn subclassed_hwnds() -> &'static Mutex<HashSet<isize>> {
    static SET: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

fn popup_subclassed_hwnds() -> &'static Mutex<HashSet<isize>> {
    static SET: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

fn install_dock_subclass(hwnd: HWND) {
    let key = hwnd.0 as isize;
    if key == 0 {
        return;
    }
    {
        let mut set = subclassed_hwnds()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if !set.insert(key) {
            return;
        }
    }
    let ok = unsafe { SetWindowSubclass(hwnd, Some(dock_bar_proc), DOCK_BAR_SUBCLASS, 0) };
    if !ok.as_bool() {
        subclassed_hwnds()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&key);
    }
}

fn install_popup_subclass(hwnd: HWND) {
    let key = hwnd.0 as isize;
    if key == 0 {
        return;
    }
    {
        let mut set = popup_subclassed_hwnds()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if !set.insert(key) {
            return;
        }
    }
    let ok = unsafe { SetWindowSubclass(hwnd, Some(popup_chrome_proc), POPUP_CHROME_SUBCLASS, 0) };
    if !ok.as_bool() {
        popup_subclassed_hwnds()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&key);
    }
}

unsafe extern "system" fn popup_chrome_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_NCACTIVATE => return LRESULT(1),
        WM_NCCALCSIZE if wparam.0 != 0 => return LRESULT(0),
        WM_NCPAINT => return LRESULT(0),
        WM_SYSCOMMAND if wparam.0 & 0xFFF0 == SC_MINIMIZE as usize => return LRESULT(0),
        WM_NCDESTROY => {
            popup_subclassed_hwnds()
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .remove(&(hwnd.0 as isize));
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(popup_chrome_proc), POPUP_CHROME_SUBCLASS);
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn dock_bar_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        // Клик не должен включать рамку окна: сверху вспыхивает полоса заголовка.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE),
        WM_NCACTIVATE => return LRESULT(1),
        WM_NCCALCSIZE if wparam.0 != 0 => return LRESULT(0),
        WM_SYSCOMMAND if wparam.0 & 0xFFF0 == SC_MINIMIZE as usize => return LRESULT(0),
        WM_WINDOWPOSCHANGING => {
            let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            if dock_iconic_park(pos.x, pos.y) {
                pos.flags |= SWP_NOMOVE | SWP_NOSIZE;
                pos.flags &= !SWP_HIDEWINDOW;
            }
            if SHOWN.load(Ordering::SeqCst)
                && !INTENTIONAL_HIDE.load(Ordering::SeqCst)
                && (pos.flags & SWP_HIDEWINDOW).0 != 0
            {
                pos.flags &= !SWP_HIDEWINDOW;
            }
        }
        WM_SIZE if wparam.0 == SIZE_MINIMIZED as usize => pull_dock_hwnd(hwnd, false),
        WM_NCDESTROY => {
            subclassed_hwnds()
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .remove(&(hwnd.0 as isize));
            if DOCK_HWND.load(Ordering::SeqCst) == hwnd.0 as isize {
                DOCK_HWND.store(0, Ordering::SeqCst);
            }
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(dock_bar_proc), DOCK_BAR_SUBCLASS);
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn is_desktop_cover_class(class: &str) -> bool {
    matches!(class, "WorkerW" | "Progman")
}

fn is_desktop_or_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Shell_InputSwitchTopLevelWindow"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
            | "TaskListThumbnailWnd"
            | "Dwm"
            | "Windows.UI.Core.CoreWindow"
    )
}

fn buried_under_desktop(hwnd: HWND) -> bool {
    let mut cur = hwnd;
    for _ in 0..64 {
        let Ok(prev) = (unsafe { GetWindow(cur, GW_HWNDPREV) }) else {
            break;
        };
        if prev.0.is_null() {
            break;
        }
        cur = prev;
        if unsafe { !IsWindowVisible(cur).as_bool() } {
            continue;
        }
        if is_desktop_cover_class(&super::windows::class_name(cur)) {
            let mut rect = RECT::default();
            if window_rect(cur, &mut rect).is_ok()
                && rect.right > rect.left
                && rect.bottom > rect.top
            {
                return true;
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn should_restore_dock_slot(
    slot: Option<Placed>,
    auto_hide: bool,
    revealed: bool,
    iconic: bool,
    parked: bool,
    visible: bool,
    topmost: bool,
    buried: bool,
) -> bool {
    let Some(slot) = slot else {
        return false;
    };
    if iconic || parked {
        return true;
    }
    let hidden_parked = auto_hide && !revealed && slot.peek_px == 0;
    if hidden_parked {
        return false;
    }
    !visible || !topmost || buried
}

fn dock_hwnd_needs_restore(auto_hide: bool) -> bool {
    if RESTORING.load(Ordering::SeqCst) {
        return false;
    }
    let raws: Vec<isize> = hwnd_labels()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .keys()
        .copied()
        .collect();
    raws.into_iter().any(|raw| hwnd_needs_restore(raw, auto_hide))
}

fn hwnd_needs_restore(raw: isize, auto_hide: bool) -> bool {
    if raw == 0 {
        return false;
    }
    let label = hwnd_labels()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .get(&raw)
        .cloned();
    let Some(slot) = label.as_deref().and_then(placed_get) else {
        return false;
    };
    let hwnd = HWND(raw as *mut std::ffi::c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let iconic = IsIconic(hwnd).as_bool();
        let mut rect = RECT::default();
        let parked = window_rect(hwnd, &mut rect).is_ok() && dock_iconic_park(rect.left, rect.top);
        let visible = IsWindowVisible(hwnd).as_bool();
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let topmost = (ex & WS_EX_TOPMOST.0) != 0;
        let buried = if visible && topmost {
            buried_under_desktop(hwnd)
        } else {
            false
        };
        should_restore_dock_slot(
            Some(slot),
            auto_hide,
            REVEALED.load(Ordering::SeqCst),
            iconic,
            parked,
            visible,
            topmost,
            buried,
        )
    }
}

fn pull_dock_back(auto_hide: bool) {
    let raws: Vec<isize> = hwnd_labels()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .keys()
        .copied()
        .collect();
    for raw in raws {
        pull_dock_hwnd(HWND(raw as *mut std::ffi::c_void), auto_hide);
    }
}

fn pull_dock_hwnd(hwnd: HWND, auto_hide: bool) {
    let label = hwnd_labels()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .get(&(hwnd.0 as isize))
        .cloned();
    let Some(slot) = label.as_deref().and_then(placed_get) else {
        return;
    };
    let iconic = unsafe { IsWindow(Some(hwnd)).as_bool() && IsIconic(hwnd).as_bool() };
    let mut rect = RECT::default();
    let parked = window_rect(hwnd, &mut rect).is_ok() && dock_iconic_park(rect.left, rect.top);
    let needs_raise = !iconic && !parked && hwnd_needs_restore(hwnd.0 as isize, auto_hide);
    if !iconic && !parked && !needs_raise {
        return;
    }
    if RESTORING.swap(true, Ordering::SeqCst) {
        return;
    }
    if iconic || parked {
        let bounds = slot.bounds;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                bounds.x,
                bounds.y,
                bounds.w.max(1),
                bounds.h.max(1),
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        strip_chrome(hwnd);
    } else {
        unsafe {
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
        strip_chrome(hwnd);
    }
    RESTORING.store(false, Ordering::SeqCst);
}

fn chrome_unflushed(hwnd: HWND) -> bool {
    static SEEN: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
    let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));
    seen.lock()
        .unwrap_or_else(|err| err.into_inner())
        .insert(hwnd.0 as isize)
}

fn dwm_i32(hwnd: HWND, attr: i32, value: i32) {
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(attr),
            &value as *const _ as *const _,
            std::mem::size_of_val(&value) as u32,
        );
    }
}

fn dwm_u32(hwnd: HWND, attr: i32, value: u32) {
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(attr),
            &value as *const _ as *const _,
            std::mem::size_of_val(&value) as u32,
        );
    }
}

fn clear_native_shadow(hwnd: HWND) {
    strip_chrome(hwnd);
}

pub(crate) fn present_without_focus(window: &tauri::WebviewWindow) {
    let Ok(foreign) = window.hwnd() else {
        return;
    };
    unsafe {
        let hwnd = HWND(foreign.0);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        clear_native_shadow(hwnd);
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

pub(crate) fn show_placed(app: &AppHandle, window: &tauri::WebviewWindow) {
    if super::editor::is_open() || crate::features::screenshot::is_overlay_active() {
        return;
    }
    let Some(slot) = placed_get(window.label()) else {
        return;
    };
    let hidden_park = app
        .try_state::<AppState>()
        .is_some_and(|state| guard(&state.prefs).dock.auto_hide)
        && !REVEALED.load(Ordering::SeqCst)
        && slot.peek_px == 0;
    apply_bounds(window, slot.bounds);
    if hidden_park {
        if let Ok(foreign) = window.hwnd() {
            hide_dock_hwnd(HWND(foreign.0));
        }
        return;
    }
    if window.is_visible().unwrap_or(false) {
        return;
    }
    reveal(app, window);
    apply_bounds(window, slot.bounds);
}

pub(crate) fn settle(app: AppHandle, epoch: u64) {
    std::thread::spawn(move || {
        for delay_ms in [16u64, 64, 160, 320] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            if EPOCH.load(Ordering::SeqCst) != epoch {
                return;
            }
            let app = app.clone();
            let snap = app.clone();
            let _ = app.run_on_main_thread(move || {
                if EPOCH.load(Ordering::SeqCst) != epoch || !SHOWN.load(Ordering::SeqCst) {
                    return;
                }
                snap_back(&snap);
            });
        }
    });
}

fn snap_back(app: &AppHandle) {
    let allow_sensors = app
        .try_state::<AppState>()
        .is_some_and(|state| sensors_dock_visible(&guard(&state.prefs)));
    for label in [APPS_LABEL, TOOLS_LABEL, SENSORS_LABEL] {
        if label == SENSORS_LABEL && !allow_sensors {
            continue;
        }
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        if placed_get(label).is_some() {
            show_placed(app, &window);
            continue;
        }
        if let Some(state) = app.try_state::<AppState>() {
            let (prefs, shell_layout) = {
                let g = guard(&state.prefs);
                (g.dock.clone(), g.shell_layout.clone())
            };
            let (width, height) = remembered_size(label, prefs.height);
            if place_dock(&window, &prefs, width, height, shell_layout.as_ref()).is_some() {
                show_placed(app, &window);
            }
        }
    }
}

pub(crate) fn slide_dock(app: &AppHandle, open: bool, ms: u32, auto_hide: bool) {
    if super::editor::is_open() || (open && crate::features::screenshot::is_overlay_active()) {
        return;
    }
    let gen = SLIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let hide_gen = HIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let is_notch = app
        .try_state::<AppState>()
        .is_some_and(|state| guard(&state.prefs).dock.is_notch());
    let mut motions = Vec::new();
    let mut hide_at_end = auto_hide && !open;
    let apps_slot = placed_get(APPS_LABEL);
    let mod_labels = super::modules::all_active_module_labels();
    let mut sliding_mods = Vec::new();
    let mut fading_mods = Vec::new();
    for mlabel in mod_labels {
        let slides = placed_get(&mlabel)
            .is_some_and(|slot| super::modules::module_slides_with_dock(&slot, apps_slot.as_ref()));
        if slides {
            sliding_mods.push(mlabel);
        } else {
            fading_mods.push(mlabel);
        }
    }

    if is_notch {
        if let Some(state) = app.try_state::<AppState>() {
            let prefs_snap = guard(&state.prefs).clone();
            if let Some(layout) = super::modules::parse_layout(&prefs_snap.shell_layout) {
                super::modules::emit_explicit_notch_joins(app, &layout, &prefs_snap);
            }
        }
        let mod_open = !auto_hide || open;
        let slide_mod_payload = serde_json::json!({ "open": true, "ms": 0 });
        let mut edge_labels: Vec<String> = vec![
            APPS_LABEL.to_string(),
            TOOLS_LABEL.to_string(),
            SENSORS_LABEL.to_string(),
        ];
        edge_labels.extend(sliding_mods.iter().cloned());
        for label in &edge_labels {
            let Some(window) = app.get_webview_window(label) else {
                continue;
            };
            let Some(mut slot) = placed_get(label) else {
                continue;
            };
            let was_visible = window.is_visible().unwrap_or(false);
            if mod_open {
                slot.bounds = Bounds {
                    x: slot.rest_x,
                    y: slot.rest_y,
                    w: slot.rest_w.max(1),
                    h: slot.rest_h.max(1),
                };
                placed_set(label, slot);
                if let Ok(foreign) = window.hwnd() {
                    unsafe {
                        let _ = SetWindowPos(
                            HWND(foreign.0),
                            Some(HWND_TOPMOST),
                            slot.rest_x,
                            slot.rest_y,
                            slot.rest_w.max(1),
                            slot.rest_h.max(1),
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                }
            }
            if label.starts_with(super::modules::MOD_PREFIX) {
                let _ = app.emit_to(label, "dock-modules-reveal", &slide_mod_payload);
            }
            let _ = app.emit_to(
                label,
                "dock-notch-reveal",
                serde_json::json!({ "open": mod_open, "ms": ms, "fresh": mod_open && !was_visible }),
            );
        }
        let fade_payload = serde_json::json!({ "open": mod_open, "ms": ms });
        for mlabel in &fading_mods {
            if let Some(mwin) = app.get_webview_window(mlabel) {
                if mod_open && !mwin.is_visible().unwrap_or(false) {
                    if let (Some(slot), Ok(foreign)) = (placed_get(mlabel), mwin.hwnd()) {
                        unsafe {
                            let _ = SetWindowPos(
                                HWND(foreign.0),
                                Some(HWND_TOPMOST),
                                slot.rest_x,
                                slot.rest_y,
                                slot.rest_w.max(1),
                                slot.rest_h.max(1),
                                SWP_NOACTIVATE | SWP_SHOWWINDOW,
                            );
                        }
                    }
                }
                let _ = app.emit_to(mlabel, "dock-modules-reveal", &fade_payload);
            }
        }
        if auto_hide && !open {
            if ms == 0 {
                hide_dock_windows(app);
            } else {
                let hide_app = app.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(u64::from(ms) + 25));
                    if HIDE_GEN.load(Ordering::SeqCst) != hide_gen
                        || REVEALED.load(Ordering::SeqCst)
                    {
                        return;
                    }
                    let target = hide_app.clone();
                    let _ = hide_app.run_on_main_thread(move || {
                        if HIDE_GEN.load(Ordering::SeqCst) == hide_gen
                            && !REVEALED.load(Ordering::SeqCst)
                        {
                            hide_dock_windows(&target);
                        }
                    });
                });
            }
        }
        return;
    }

    let slide_mod_payload = serde_json::json!({ "open": true, "ms": 0 });
    for mlabel in &sliding_mods {
        if let Some(mwin) = app.get_webview_window(mlabel) {
            let _ = mwin.emit("dock-modules-reveal", &slide_mod_payload);
        }
    }

    let mod_open = !auto_hide || open;
    let mod_payload = serde_json::json!({ "open": mod_open, "ms": ms });
    for mlabel in &fading_mods {
        if let Some(mwin) = app.get_webview_window(mlabel) {
            if mod_open && !mwin.is_visible().unwrap_or(false) {
                if let (Some(slot), Ok(foreign)) = (placed_get(mlabel), mwin.hwnd()) {
                    unsafe {
                        let _ = SetWindowPos(
                            HWND(foreign.0),
                            Some(HWND_TOPMOST),
                            slot.rest_x,
                            slot.rest_y,
                            slot.rest_w.max(1),
                            slot.rest_h.max(1),
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                }
            }
            let _ = mwin.emit("dock-modules-reveal", &mod_payload);
        }
    }

    let mut labels: Vec<String> = vec![
        APPS_LABEL.to_string(),
        TOOLS_LABEL.to_string(),
        SENSORS_LABEL.to_string(),
    ];
    labels.extend(sliding_mods.iter().cloned());
    for label_str in labels {
        let label = label_str.as_str();
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        let Some(slot) = placed_get(label) else {
            continue;
        };
        if slot.peek_px > 0 {
            hide_at_end = false;
        }
        let revealed = !auto_hide || open;
        let is_companion = label != APPS_LABEL;
        let (to_x, to_y, _, _) = match (is_companion, apps_slot) {
            (true, Some(apps)) => follow_apps(
                &apps,
                (slot.rest_x, slot.rest_y, slot.rest_w, slot.rest_h),
                auto_hide,
                revealed,
            ),
            _ => dock_applied_rect(
                slot.rest_x,
                slot.rest_y,
                slot.rest_w,
                slot.rest_h,
                edge_from(slot.edge),
                slot.margin_px,
                slot.peek_px,
                auto_hide,
                revealed,
            ),
        };
        let visible_now = window.is_visible().unwrap_or(false);
        let frame = if visible_now {
            window_frame(&window)
        } else {
            None
        };
        let from_x = frame.map(|rect| rect.left).unwrap_or(slot.bounds.x);
        let from_y = frame.map(|rect| rect.top).unwrap_or(slot.bounds.y);
        if revealed && !visible_now {
            if let Ok(foreign) = window.hwnd() {
                unsafe {
                    let _ = SetWindowPos(
                        HWND(foreign.0),
                        Some(HWND_TOPMOST),
                        from_x,
                        from_y,
                        slot.rest_w.max(1),
                        slot.rest_h.max(1),
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
        }
        motions.push((label.to_string(), (from_x, from_y), (to_x, to_y)));
    }
    let hide_fading_at_end = auto_hide && !open && !fading_mods.is_empty();
    if motions.is_empty() {
        if hide_fading_at_end {
            schedule_hide_module_windows(app, fading_mods, ms, hide_gen);
        }
        return;
    }
    let settled = motions
        .iter()
        .all(|(_, (fx, fy), (tx, ty))| (fx - tx).abs() <= 1 && (fy - ty).abs() <= 1);
    if ms == 0 || settled {
        let final_pos: Vec<(String, i32, i32)> = motions
            .iter()
            .map(|(label, _, (tx, ty))| (label.clone(), *tx, *ty))
            .collect();
        move_dock_frame(app, &final_pos);
        if hide_at_end {
            for label in [APPS_LABEL, TOOLS_LABEL, SENSORS_LABEL] {
                if let Some(window) = app.get_webview_window(label) {
                    if let Ok(foreign) = window.hwnd() {
                        hide_dock_hwnd(HWND(foreign.0));
                    }
                }
            }
            hide_module_windows_for(app, &sliding_mods);
        }
        if hide_fading_at_end {
            schedule_hide_module_windows(app, fading_mods, ms, hide_gen);
        }
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let start = Instant::now();
        let dur = (ms as f64).max(1.0);
        loop {
            if SLIDE_GEN.load(Ordering::SeqCst) != gen {
                if (hide_at_end || hide_fading_at_end)
                    && HIDE_GEN.load(Ordering::SeqCst) == hide_gen
                    && !REVEALED.load(Ordering::SeqCst)
                {
                    let elapsed = start.elapsed();
                    let target_dur = Duration::from_millis(u64::from(ms) + 25);
                    if elapsed < target_dur {
                        std::thread::sleep(target_dur - elapsed);
                    }
                    if HIDE_GEN.load(Ordering::SeqCst) == hide_gen
                        && !REVEALED.load(Ordering::SeqCst)
                    {
                        let step = app.clone();
                        let fading_done = fading_mods.clone();
                        let _ = app.run_on_main_thread(move || {
                            if HIDE_GEN.load(Ordering::SeqCst) == hide_gen
                                && !REVEALED.load(Ordering::SeqCst)
                            {
                                if hide_at_end {
                                    hide_dock_windows(&step);
                                } else if hide_fading_at_end {
                                    hide_module_windows_for(&step, &fading_done);
                                }
                            }
                        });
                    }
                }
                return;
            }
            let t = (start.elapsed().as_secs_f64() * 1000.0 / dur).clamp(0.0, 1.0);
            let eased = dock_ease(t);
            let frame: Vec<(String, i32, i32)> = motions
                .iter()
                .map(|(label, (fx, fy), (tx, ty))| {
                    (
                        label.clone(),
                        fx + ((*tx - *fx) as f64 * eased).round() as i32,
                        fy + ((*ty - *fy) as f64 * eased).round() as i32,
                    )
                })
                .collect();
            let done = t >= 1.0;
            let step = app.clone();
            let fading_done = if done { fading_mods.clone() } else { Vec::new() };
            let _ = app.run_on_main_thread(move || {
                if SLIDE_GEN.load(Ordering::SeqCst) != gen {
                    return;
                }
                move_dock_frame(&step, &frame);
                if done {
                    if hide_at_end {
                        hide_dock_windows(&step);
                    } else if hide_fading_at_end {
                        hide_module_windows_for(&step, &fading_done);
                    }
                }
            });
            if done {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    });
}

fn schedule_hide_module_windows(app: &AppHandle, labels: Vec<String>, ms: u32, hide_gen: u64) {
    if labels.is_empty() {
        return;
    }
    if ms == 0 {
        hide_module_windows_for(app, &labels);
        return;
    }
    let hide_app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(u64::from(ms) + 25));
        if HIDE_GEN.load(Ordering::SeqCst) != hide_gen || REVEALED.load(Ordering::SeqCst) {
            return;
        }
        let target = hide_app.clone();
        let _ = hide_app.run_on_main_thread(move || {
            if HIDE_GEN.load(Ordering::SeqCst) == hide_gen && !REVEALED.load(Ordering::SeqCst) {
                hide_module_windows_for(&target, &labels);
            }
        });
    });
}

fn hide_module_windows_for(app: &AppHandle, labels: &[String]) {
    for label in labels {
        if let Some(window) = app.get_webview_window(label) {
            if let Ok(foreign) = window.hwnd() {
                hide_dock_hwnd(HWND(foreign.0));
            }
        }
    }
}

fn hide_module_windows(app: &AppHandle) {
    let labels = super::modules::all_active_module_labels();
    hide_module_windows_for(app, &labels);
}

fn hide_dock_windows(app: &AppHandle) {
    for label in [APPS_LABEL, TOOLS_LABEL, SENSORS_LABEL] {
        if let Some(window) = app.get_webview_window(label) {
            if let Ok(foreign) = window.hwnd() {
                hide_dock_hwnd(HWND(foreign.0));
            }
        }
    }
    hide_module_windows(app);
}

fn window_frame(window: &tauri::WebviewWindow) -> Option<RECT> {
    let foreign = window.hwnd().ok()?;
    let mut rect = RECT::default();
    window_rect(HWND(foreign.0), &mut rect).ok()?;
    Some(rect)
}

fn move_dock_frame(app: &AppHandle, items: &[(String, i32, i32)]) {
    let mut targets: Vec<(HWND, i32, i32)> = Vec::with_capacity(items.len());
    for (label, x, y) in items {
        if let Some(mut slot) = placed_get(label) {
            slot.bounds.x = *x;
            slot.bounds.y = *y;
            placed_set(label, slot);
        }
        if let Some(window) = app.get_webview_window(label) {
            if let Ok(foreign) = window.hwnd() {
                targets.push((HWND(foreign.0), *x, *y));
            }
        }
    }
    if targets.is_empty() {
        return;
    }
    unsafe {
        if let Ok(mut hdwp) = BeginDeferWindowPos(targets.len() as i32) {
            let mut ok = true;
            for &(hwnd, x, y) in &targets {
                match DeferWindowPos(
                    hdwp,
                    hwnd,
                    None,
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                ) {
                    Ok(next) => hdwp = next,
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok && EndDeferWindowPos(hdwp).is_ok() {
                return;
            }
        }
        for (hwnd, x, y) in targets {
            let _ = SetWindowPos(
                hwnd,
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

pub(crate) fn com_init() {
    use std::cell::Cell;
    thread_local! {
        static READY: Cell<bool> = const { Cell::new(false) };
    }
    READY.with(|flag| {
        if flag.get() {
            return;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        flag.set(true);
    });
}

pub(crate) fn parse_hwnd(value: &str) -> Option<HWND> {
    let bits: usize = value.parse().ok()?;
    let hwnd = HWND(bits as *mut std::ffi::c_void);
    (!hwnd.0.is_null()).then_some(hwnd)
}

pub(crate) fn hwnd_key(hwnd: HWND) -> String {
    format!("{}", hwnd.0 as usize)
}

pub(crate) fn lang_name(lang_id: u32) -> &'static str {
    match lang_id & 0x3ff {
        0x19 => "РУС",
        0x09 => "ENG",
        0x22 => "УКР",
        0x07 => "DEU",
        0x0c => "FRA",
        0x0a => "ESP",
        0x10 => "ITA",
        0x15 => "POL",
        0x04 => "中文",
        0x11 => "日本",
        0x12 => "한글",
        _ => "—",
    }
}

pub(crate) fn parent_pid(pid: u32) -> Option<u32> {
    #[repr(C)]
    #[allow(dead_code)]
    struct Basic {
        exit_status: i32,
        peb: *mut core::ffi::c_void,
        affinity: usize,
        base_priority: i32,
        unique: usize,
        parent: usize,
    }
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationProcess(
            process: windows::Win32::Foundation::HANDLE,
            class: u32,
            info: *mut core::ffi::c_void,
            len: u32,
            ret_len: *mut u32,
        ) -> i32;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut info = std::mem::zeroed::<Basic>();
        let status = NtQueryInformationProcess(
            handle,
            0,
            &mut info as *mut Basic as *mut core::ffi::c_void,
            std::mem::size_of::<Basic>() as u32,
            std::ptr::null_mut(),
        );
        let _ = CloseHandle(handle);
        if status < 0 || info.parent == 0 {
            return None;
        }
        Some(info.parent as u32)
    }
}

pub(crate) fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

pub(crate) fn current_lang() -> String {
    unsafe {
        let foreground = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(foreground, None);
        let layout = GetKeyboardLayout(thread);
        lang_name(layout.0 as usize as u32).to_string()
    }
}

pub(crate) fn net_online() -> bool {
    unsafe {
        let mut flags = windows::Win32::Networking::WinInet::INTERNET_CONNECTION(0);
        windows::Win32::Networking::WinInet::InternetGetConnectedState(&mut flags, Some(0)).is_ok()
    }
}

pub(crate) fn volume_state() -> (u8, bool) {
    com_init();
    unsafe {
        let enumerator: windows::Win32::Media::Audio::IMMDeviceEnumerator = match CoCreateInstance(
            &windows::Win32::Media::Audio::MMDeviceEnumerator,
            None,
            CLSCTX_ALL,
        ) {
            Ok(value) => value,
            Err(_) => return (0, false),
        };
        let device = match enumerator.GetDefaultAudioEndpoint(
            windows::Win32::Media::Audio::eRender,
            windows::Win32::Media::Audio::eConsole,
        ) {
            Ok(value) => value,
            Err(_) => return (0, false),
        };
        let volume = match device
            .Activate::<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume>(
                CLSCTX_ALL, None,
            ) {
            Ok(value) => value,
            Err(_) => return (0, false),
        };
        let level = volume.GetMasterVolumeLevelScalar().unwrap_or(0.0);
        let muted = volume.GetMute().map(|flag| flag.as_bool()).unwrap_or(false);
        ((level.clamp(0.0, 1.0) * 100.0).round() as u8, muted)
    }
}

pub(crate) fn system_accent() -> String {
    unsafe {
        let mut color = 0u32;
        let mut opaque = BOOL(0);
        if DwmGetColorizationColor(&mut color, &mut opaque).is_err() {
            return "#EABB39".into();
        }
        let r = (color >> 16) & 0xff;
        let g = (color >> 8) & 0xff;
        let b = color & 0xff;
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

pub(crate) fn is_fullscreen_window_style(
    style: u32,
    zoomed: bool,
    covers_monitor: bool,
    d3d_fullscreen: bool,
) -> bool {
    if !covers_monitor {
        return false;
    }
    if d3d_fullscreen {
        return true;
    }
    if zoomed {
        return false;
    }
    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
    let has_thickframe = (style & WS_THICKFRAME.0) != 0;
    !(has_caption || has_thickframe)
}

pub(crate) fn foreground_covers() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() || hwnd == GetDesktopWindow() || hwnd == GetShellWindow() {
            return false;
        }
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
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
        if is_desktop_or_shell_class(&super::windows::class_name(hwnd)) {
            return false;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        if !root.0.is_null()
            && root != hwnd
            && (root == GetDesktopWindow()
                || root == GetShellWindow()
                || is_desktop_or_shell_class(&super::windows::class_name(root)))
        {
            return false;
        }
        let mut window = RECT::default();
        if window_rect(hwnd, &mut window).is_err() {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let mon = info.rcMonitor;
        if let Some(slot) = placed_get(APPS_LABEL) {
            if mon.left != slot.mon_x || mon.top != slot.mon_y {
                return false;
            }
        }
        let covers_monitor = window.left <= mon.left + 2
            && window.top <= mon.top + 2
            && window.right >= mon.right - 2
            && window.bottom >= mon.bottom - 2;
        if !covers_monitor {
            return false;
        }
        let d3d_fullscreen =
            SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let zoomed = IsZoomed(hwnd).as_bool();
        is_fullscreen_window_style(style, zoomed, covers_monitor, d3d_fullscreen)
    }
}

pub(crate) fn window_rect(hwnd: HWND, rect: &mut RECT) -> windows::core::Result<()> {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, rect) }
}

pub(crate) fn is_foreground_satisfied(target_iconic: bool, fg_matches_target: bool) -> bool {
    !target_iconic && fg_matches_target
}

unsafe fn is_foreground_target(target: HWND, root: HWND) -> bool {
    let iconic = IsIconic(target).as_bool() || IsIconic(root).as_bool();
    let fg = GetForegroundWindow();
    let fg_matches = !fg.0.is_null()
        && (fg == target
            || fg == root
            || GetAncestor(fg, GA_ROOTOWNER) == root
            || GetAncestor(target, GA_ROOTOWNER) == fg);
    is_foreground_satisfied(iconic, fg_matches)
}

unsafe fn resolve_focus_target(target: HWND) -> HWND {
    let popup = GetLastActivePopup(target);
    if !popup.0.is_null()
        && popup != target
        && IsWindow(Some(popup)).as_bool()
        && IsWindowVisible(popup).as_bool()
        && IsWindowEnabled(popup).as_bool()
    {
        popup
    } else {
        target
    }
}

unsafe fn wait_until_not_iconic(hwnd: HWND, max_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(max_ms);
    loop {
        if !IsIconic(hwnd).as_bool() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn attach_and_foreground(target: HWND, bring_to_top: bool) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if bring_to_top {
            let _ = BringWindowToTop(target);
        }
        if SetForegroundWindow(target).as_bool() && is_foreground_target(target, target) {
            return true;
        }

        let current = GetCurrentThreadId();
        let foreground = GetForegroundWindow();
        let fg_thread = if !foreground.0.is_null() {
            GetWindowThreadProcessId(foreground, None)
        } else {
            0
        };
        let target_thread = GetWindowThreadProcessId(target, None);
        let attached_fg = fg_thread != 0
            && fg_thread != current
            && AttachThreadInput(current, fg_thread, true).as_bool();
        let attached_target = target_thread != 0
            && target_thread != current
            && target_thread != fg_thread
            && AttachThreadInput(current, target_thread, true).as_bool();

        if bring_to_top && !IsIconic(target).as_bool() {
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
        }
        let ok = SetForegroundWindow(target).as_bool() && is_foreground_target(target, target);

        if attached_target {
            let _ = AttachThreadInput(current, target_thread, false);
        }
        if attached_fg {
            let _ = AttachThreadInput(current, fg_thread, false);
        }
        ok
    }
}

pub(crate) fn focus_window(target: HWND) {
    if !attach_and_foreground(target, true) {
        unsafe {
            SwitchToThisWindow(target, true);
        }
    }
}

pub(crate) fn restore_and_focus_window(target: HWND) {
    unsafe {
        if !IsWindow(Some(target)).as_bool() {
            return;
        }
        if IsIconic(target).as_bool() {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = ShowWindowAsync(target, SW_RESTORE);
            if !wait_until_not_iconic(target, 60) {
                let _ = send_timeout(
                    target,
                    WM_SYSCOMMAND,
                    WPARAM(SC_RESTORE as usize),
                    LPARAM(0),
                );
                if !wait_until_not_iconic(target, 40) {
                    SwitchToThisWindow(target, true);
                    let _ = wait_until_not_iconic(target, 60);
                }
            }
        }
        let focus_target = resolve_focus_target(target);
        if focus_target != target && IsIconic(focus_target).as_bool() {
            let _ = ShowWindowAsync(focus_target, SW_RESTORE);
            let _ = wait_until_not_iconic(focus_target, 40);
        }
        focus_window(focus_target);
        if IsIconic(target).as_bool() || !is_foreground_target(focus_target, target) {
            SwitchToThisWindow(focus_target, true);
            if focus_target != target && IsIconic(target).as_bool() {
                SwitchToThisWindow(target, true);
            }
        }
    }
}

pub(crate) fn foreground_tray_window(target: HWND) -> bool {
    attach_and_foreground(target, false)
}

pub(crate) fn win_key(up: bool) -> INPUT {
    key(VK_LWIN, up)
}

pub(crate) fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS::default()
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub(crate) fn send_timeout(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<usize> {
    let mut result = 0usize;
    let code = unsafe {
        SendMessageTimeoutW(
            hwnd,
            msg,
            wparam,
            lparam,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            150,
            Some(&mut result),
        )
    };
    (code != LRESULT(0)).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::{
        is_desktop_cover_class, is_desktop_or_shell_class, is_foreground_satisfied,
        is_fullscreen_window_style, lang_name, should_restore_dock_slot,
    };
    use crate::shell::dock::{Bounds, Placed};
    use windows::Win32::UI::WindowsAndMessaging::{
        WS_CAPTION, WS_MAXIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
    };

    fn sample_slot(peek_px: i32) -> Placed {
        Placed {
            scale: 1.0,
            logical_w: 320.0,
            logical_h: 520.0,
            rest_x: 40,
            rest_y: 80,
            rest_w: 320,
            rest_h: 520,
            margin_px: 10,
            peek_px,
            mon_x: 0,
            mon_y: 0,
            mon_w: 1920,
            mon_h: 1080,
            zone_px: 24,
            zone_width_pct: 100,
            edge: 0,
            bounds: Bounds {
                x: 40,
                y: 80,
                w: 320,
                h: 520,
            },
        }
    }

    #[test]
    fn unplaced_or_stale_dock_window_is_never_restored() {
        assert!(!should_restore_dock_slot(
            None, false, true, false, false, false, false, true
        ));
        assert!(!should_restore_dock_slot(
            None, true, false, true, true, false, false, true
        ));
    }

    #[test]
    fn hidden_parked_module_is_not_restored_while_auto_hidden() {
        let fading_card = sample_slot(0);
        assert!(!should_restore_dock_slot(
            Some(fading_card),
            true,
            false,
            false,
            false,
            false,
            false,
            false
        ));
        // When revealed, a hidden window must be restored.
        assert!(should_restore_dock_slot(
            Some(fading_card),
            true,
            true,
            false,
            false,
            false,
            true,
            false
        ));
        // When peeking (peek_px > 0), a hidden window must be restored.
        let peeking_bar = sample_slot(4);
        assert!(should_restore_dock_slot(
            Some(peeking_bar),
            true,
            false,
            false,
            false,
            false,
            true,
            false
        ));
    }

    #[test]
    fn russian_layout_is_cyrillic_label() {
        assert_eq!(lang_name(0x0419), "РУС");
        assert_eq!(lang_name(0x0409), "ENG");
    }

    #[test]
    fn desktop_and_shell_classes_are_not_treated_as_fullscreen_apps() {
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "Windows.UI.Core.CoreWindow",
            "ForegroundStaging",
            "MultitaskingViewFrame",
            "Dwm",
        ] {
            assert!(is_desktop_or_shell_class(class), "{class} should match");
        }
        for class in [
            "Chrome_WidgetWin_1",
            "ApplicationFrameWindow",
            "UnrealWindow",
            "SDL_app",
        ] {
            assert!(!is_desktop_or_shell_class(class), "{class} should not match");
        }
    }

    #[test]
    fn desktop_cover_classes_match_workerw_and_progman_only() {
        assert!(is_desktop_cover_class("WorkerW"));
        assert!(is_desktop_cover_class("Progman"));
        assert!(!is_desktop_cover_class("Shell_TrayWnd"));
        assert!(!is_desktop_cover_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn foreground_is_never_satisfied_while_window_is_iconic() {
        assert!(!is_foreground_satisfied(true, true));
        assert!(!is_foreground_satisfied(true, false));
        assert!(!is_foreground_satisfied(false, false));
        assert!(is_foreground_satisfied(false, true));
    }

    #[test]
    fn fullscreen_detection_ignores_maximized_and_framed_windows() {
        let normal_style = WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MAXIMIZEBOX.0;
        let frameless_style = WS_POPUP.0;

        // Maximized standard desktop app (Explorer, browser, editor) when taskbar is hidden.
        assert!(!is_fullscreen_window_style(normal_style, true, true, false));
        // Zones-snapped framed window filling the monitor.
        assert!(!is_fullscreen_window_style(normal_style, false, true, false));
        // Maximized frameless Electron / Chromium window.
        assert!(!is_fullscreen_window_style(frameless_style, true, true, false));
        // Non-covering window is never fullscreen, even if D3D flag is set.
        assert!(!is_fullscreen_window_style(frameless_style, false, false, true));
        // Borderless fullscreen game or F11 / video fullscreen.
        assert!(is_fullscreen_window_style(frameless_style, false, true, false));
        // Explicit D3D fullscreen covering the monitor.
        assert!(is_fullscreen_window_style(normal_style, true, true, true));
    }
}
