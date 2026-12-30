mod native;

use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible, SW_SHOWNORMAL,
};

use super::layout::DockEdge;
use super::tray_drag::DockTrayDragEvent;
use super::win32::window_rect;
use super::{APPS_LABEL, FLYOUT_LABEL, SENSORS_LABEL, TOOLS_LABEL};

pub(crate) const FLYOUT_PAD: f64 = 12.0;
const FLYOUT_GAP: f64 = 8.0;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockFlyoutEvent {
    pub kind: Option<String>,
    pub seq: u64,
    pub width: Option<f64>,
}

#[derive(Clone)]
struct FlyoutMeta {
    width: f64,
    height: f64,
    align: String,
    anchor_label: String,
    anchor_point: Option<(f64, f64)>,
}

static OPEN_FLYOUT: Mutex<Option<String>> = Mutex::new(None);
static FLYOUT_META: Mutex<FlyoutMeta> = Mutex::new(FlyoutMeta {
    width: 336.0,
    height: 360.0,
    align: String::new(),
    anchor_label: String::new(),
    anchor_point: None,
});
static PREV_FOREGROUND: AtomicIsize = AtomicIsize::new(0);
static FLYOUT_WATCH: AtomicU64 = AtomicU64::new(0);
static FLYOUT_GEN: AtomicU64 = AtomicU64::new(0);

pub(crate) fn native_visible_rect() -> Option<(i32, i32, i32, i32)> {
    native::visible_rect()
}

pub(crate) fn handle_tray_drag(ev: &DockTrayDragEvent) {
    native::handle_tray_drag_event(ev.clone());
}

pub(crate) fn is_open() -> bool {
    OPEN_FLYOUT
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .is_some()
}

pub(crate) fn open_kind() -> Option<String> {
    OPEN_FLYOUT
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

pub(crate) fn prev_foreground() -> Option<HWND> {
    let raw = PREV_FOREGROUND.load(Ordering::SeqCst);
    (raw != 0).then_some(HWND(raw as *mut std::ffi::c_void))
}

fn capture_foreground() {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return;
        }
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid != 0 && pid != std::process::id() {
            PREV_FOREGROUND.store(fg.0 as isize, Ordering::SeqCst);
        }
    }
}

fn is_sensors_kind(kind: &str) -> bool {
    kind == "sensors" || kind.starts_with("sensors:")
}

fn select_sensor_kind(app: &AppHandle, previous: &str, next: &str) {
    let updated = {
        let mut current = OPEN_FLYOUT.lock().unwrap_or_else(|err| err.into_inner());
        if current.as_deref() != Some(previous) {
            return;
        }
        let updated = next.to_owned();
        *current = Some(updated.clone());
        updated
    };
    emit_flyout_state(app, Some(updated));
}

fn emit_flyout_state(app: &AppHandle, kind: Option<String>) -> u64 {
    let seq = FLYOUT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let width = if kind.is_some() {
        Some(
            FLYOUT_META
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .width,
        )
    } else {
        None
    };
    let payload = DockFlyoutEvent { kind, seq, width };
    for label in [FLYOUT_LABEL, TOOLS_LABEL, SENSORS_LABEL] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.emit("dock-flyout", &payload);
        }
    }
    for (label, win) in app.webview_windows() {
        if label.starts_with(super::modules::MOD_PREFIX) {
            let _ = win.emit("dock-flyout", &payload);
        }
    }
    super::native_bar::repaint_now();
    seq
}

pub(crate) fn close_immediate(app: &AppHandle) {
    FLYOUT_WATCH.fetch_add(1, Ordering::SeqCst);
    {
        let mut slot = OPEN_FLYOUT.lock().unwrap_or_else(|err| err.into_inner());
        *slot = None;
    }
    native::close_now();
    emit_flyout_state(app, None);
}

pub(crate) fn close(app: &AppHandle) {
    FLYOUT_WATCH.fetch_add(1, Ordering::SeqCst);
    {
        let mut slot = OPEN_FLYOUT.lock().unwrap_or_else(|err| err.into_inner());
        if slot.is_none() {
            native::close_now();
            return;
        }
        *slot = None;
    }
    native::close_animated();
    let _ = emit_flyout_state(app, None);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn flyout_rect(
    anchor: (i32, i32, i32, i32),
    mon: (i32, i32, i32, i32),
    scale: f64,
    edge: DockEdge,
    card_w: f64,
    card_h: f64,
    align: &str,
) -> (i32, i32, i32, i32) {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let (ax, ay, aw, ah) = anchor;
    let (mx, my, mw, mh) = mon;
    let pad = (FLYOUT_PAD * scale).round() as i32;
    let gap = (FLYOUT_GAP * scale).round() as i32;
    let margin = (8.0 * scale).round() as i32;
    let cw = (card_w.clamp(120.0, 520.0) * scale).round() as i32;
    let ch = (card_h.clamp(80.0, 760.0) * scale).round() as i32;

    let max_x = mx + mw - margin - cw;
    let min_x = mx + margin;
    let max_y = my + mh - margin - ch;
    let min_y = my + margin;

    let clamp_x = |x: i32| if max_x >= min_x { x.clamp(min_x, max_x) } else { min_x };
    let clamp_y = |y: i32| if max_y >= min_y { y.clamp(min_y, max_y) } else { min_y };

    let (card_x, card_y) = match edge {
        DockEdge::Bottom => {
            let x = match align {
                "left" => ax,
                "center" => ax + (aw - cw) / 2,
                _ => ax + aw - cw,
            };
            (clamp_x(x), clamp_y(ay - gap - ch))
        }
        DockEdge::Top => {
            let x = match align {
                "left" => ax,
                "center" => ax + (aw - cw) / 2,
                _ => ax + aw - cw,
            };
            (clamp_x(x), clamp_y(ay + ah + gap))
        }
        DockEdge::Left => {
            let y = match align {
                "left" => ay,
                "center" => ay + (ah - ch) / 2,
                _ => ay + ah - ch,
            };
            (clamp_x(ax + aw + gap), clamp_y(y))
        }
        DockEdge::Right => {
            let y = match align {
                "left" => ay,
                "center" => ay + (ah - ch) / 2,
                _ => ay + ah - ch,
            };
            (clamp_x(ax - gap - cw), clamp_y(y))
        }
    };

    (card_x - pad, card_y - pad, cw + pad * 2, ch + pad * 2)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn flyout_rect_anchored(
    slot_rect: (i32, i32, i32, i32),
    mon: (i32, i32, i32, i32),
    scale: f64,
    edge: DockEdge,
    card_w: f64,
    card_h: f64,
    anchor_x: f64,
    anchor_y: f64,
) -> (i32, i32, i32, i32) {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let (ax, ay, aw, ah) = slot_rect;
    let (mx, my, mw, mh) = mon;
    let pad = (FLYOUT_PAD * scale).round() as i32;
    let gap = (FLYOUT_GAP * scale).round() as i32;
    let margin = (8.0 * scale).round() as i32;
    let cw = (card_w.clamp(120.0, 520.0) * scale).round() as i32;
    let ch = (card_h.clamp(80.0, 760.0) * scale).round() as i32;

    let max_x = mx + mw - margin - cw;
    let min_x = mx + margin;
    let max_y = my + mh - margin - ch;
    let min_y = my + margin;

    let clamp_x = |x: i32| if max_x >= min_x { x.clamp(min_x, max_x) } else { min_x };
    let clamp_y = |y: i32| if max_y >= min_y { y.clamp(min_y, max_y) } else { min_y };

    let cx = ax + (anchor_x * scale).round() as i32;
    let cy = ay + (anchor_y * scale).round() as i32;

    let (card_x, card_y) = match edge {
        DockEdge::Bottom => (clamp_x(cx - cw / 2), clamp_y(ay - gap - ch)),
        DockEdge::Top => (clamp_x(cx - cw / 2), clamp_y(ay + ah + gap)),
        DockEdge::Left => (clamp_x(ax + aw + gap), clamp_y(cy - ch / 2)),
        DockEdge::Right => (clamp_x(ax - gap - cw), clamp_y(cy - ch / 2)),
    };

    (card_x - pad, card_y - pad, cw + pad * 2, ch + pad * 2)
}

fn watch_flyout_dismiss(app: AppHandle) {
    let ticket = FLYOUT_WATCH.fetch_add(1, Ordering::SeqCst) + 1;
    let opened_at = Instant::now();
    let tools_raw = super::native_bar::hwnd_of(TOOLS_LABEL).unwrap_or(0);
    let apps_raw = super::native_bar::hwnd_of(APPS_LABEL).unwrap_or(0);
    let sensors_raw = super::native_bar::hwnd_of(SENSORS_LABEL).unwrap_or(0);
    let anchor_label = FLYOUT_META
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .anchor_label
        .clone();
    let anchor_raw = super::native_bar::hwnd_of(&anchor_label).unwrap_or(0);
    let mod_raws: Vec<isize> = Vec::new();
    std::thread::spawn(move || {
        let tools_hwnd = (tools_raw != 0).then_some(HWND(tools_raw as *mut std::ffi::c_void));
        let apps_hwnd = (apps_raw != 0).then_some(HWND(apps_raw as *mut std::ffi::c_void));
        let sensors_hwnd = (sensors_raw != 0).then_some(HWND(sensors_raw as *mut std::ffi::c_void));
        let anchor_hwnd = (anchor_raw != 0).then_some(HWND(anchor_raw as *mut std::ffi::c_void));
        let mod_hwnds: Vec<HWND> = mod_raws
            .into_iter()
            .map(|raw| HWND(raw as *mut std::ffi::c_void))
            .collect();
        let mut was_left = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        let mut was_right = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON.0)) } < 0;
        let mut was_esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
        while FLYOUT_WATCH.load(Ordering::SeqCst) == ticket && is_open() {
            std::thread::sleep(Duration::from_millis(30));
            if super::tray_drag::is_dragging() {
                was_left = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
                was_right = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON.0)) } < 0;
                was_esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
                continue;
            }
            let Some(flyout_raw) = native::hwnd_raw() else {
                continue;
            };
            let flyout_hwnd = HWND(flyout_raw as *mut std::ffi::c_void);
            if !unsafe { IsWindowVisible(flyout_hwnd).as_bool() } {
                continue;
            }
            let esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
            if esc && !was_esc && unsafe { GetForegroundWindow() } != flyout_hwnd {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if FLYOUT_WATCH.load(Ordering::SeqCst) == ticket {
                        close(&handle);
                    }
                });
                return;
            }
            was_esc = esc;

            let left = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
            let right = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON.0)) } < 0;
            let left_pressed = left && !was_left;
            let right_pressed = right && !was_right;
            was_left = left;
            was_right = right;
            if (!left_pressed && !right_pressed) || opened_at.elapsed() < Duration::from_millis(100)
            {
                continue;
            }
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt) }.is_err() {
                continue;
            }
            let in_flyout = point_in_hwnd(flyout_hwnd, pt);
            if in_flyout {
                continue;
            }
            let in_tools = tools_hwnd.is_some_and(|hwnd| point_in_hwnd(hwnd, pt));
            let in_apps = apps_hwnd.is_some_and(|hwnd| point_in_hwnd(hwnd, pt));
            let in_sensors = sensors_hwnd.is_some_and(|hwnd| point_in_hwnd(hwnd, pt));
            let in_anchor = anchor_hwnd.is_some_and(|hwnd| point_in_hwnd(hwnd, pt));
            let in_mod = mod_hwnds.iter().any(|&hwnd| point_in_hwnd(hwnd, pt));
            let current_kind = open_kind();
            if current_kind.as_deref() == Some("app-menu") {
                if right_pressed && in_apps {
                    continue;
                }
            } else if current_kind.as_deref().is_some_and(is_sensors_kind) {
                if in_sensors || in_anchor || in_mod {
                    continue;
                }
            } else if in_tools || in_anchor {
                continue;
            }
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                if FLYOUT_WATCH.load(Ordering::SeqCst) == ticket {
                    close(&handle);
                }
            });
            return;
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

fn show_flyout_with_meta(handle: &AppHandle, kind: String, meta: FlyoutMeta) {
    let active = open_kind();
    let same_sensor_anchor = active.as_deref().is_some_and(is_sensors_kind)
        && is_sensors_kind(&kind)
        && {
            let previous = FLYOUT_META.lock().unwrap_or_else(|err| err.into_inner());
            previous.anchor_label == meta.anchor_label
                && previous.anchor_point == meta.anchor_point
                && previous.align == meta.align
        };
    if !same_sensor_anchor {
        capture_foreground();
        super::start_menu::close(handle);
        super::preview_win::hide_now();
    }
    {
        let mut slot = OPEN_FLYOUT.lock().unwrap_or_else(|err| err.into_inner());
        *slot = Some(kind.clone());
    }
    {
        let mut guard_meta = FLYOUT_META.lock().unwrap_or_else(|err| err.into_inner());
        *guard_meta = meta.clone();
    }
    let _ = emit_flyout_state(handle, Some(kind.clone()));
    native::show(native::OpenSpec {
        app: handle.clone(),
        kind,
        width: meta.width,
        height: meta.height,
        align: meta.align,
        anchor_label: meta.anchor_label,
        anchor_point: meta.anchor_point,
    });
    if !same_sensor_anchor {
        watch_flyout_dismiss(handle.clone());
    }
}

pub(crate) fn toggle_from_native(
    app: &AppHandle,
    kind: &str,
    width: f64,
    height: f64,
    align: &str,
    anchor_label: &str,
) {
    if super::editor::is_open() {
        return;
    }
    let already = {
        let slot = OPEN_FLYOUT.lock().unwrap_or_else(|err| err.into_inner());
        slot.as_deref() == Some(kind)
    };
    if already {
        close(app);
        return;
    }
    show_flyout_with_meta(
        app,
        kind.to_string(),
        FlyoutMeta {
            width,
            height,
            align: align.to_string(),
            anchor_label: anchor_label.to_string(),
            anchor_point: None,
        },
    );
}

pub(crate) fn open_anchored(
    app: &AppHandle,
    kind: &str,
    width: f64,
    height: f64,
    anchor_label: &'static str,
    anchor_x: f64,
    anchor_y: f64,
) {
    show_flyout_with_meta(
        app,
        kind.to_string(),
        FlyoutMeta {
            width,
            height,
            align: "center".into(),
            anchor_label: anchor_label.to_string(),
            anchor_point: Some((anchor_x, anchor_y)),
        },
    );
}

#[tauri::command]
pub async fn dock_flyout_toggle(
    window: tauri::WebviewWindow,
    app: AppHandle,
    kind: String,
    width: f64,
    height: f64,
    align: Option<String>,
) -> Result<bool, String> {
    let caller_label = window.label().to_string();
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        if super::editor::is_open() {
            return false;
        }
        let already = {
            let slot = OPEN_FLYOUT.lock().unwrap_or_else(|err| err.into_inner());
            slot.as_deref() == Some(kind.as_str())
        };
        if already {
            close(&handle);
            return false;
        }
        let (anchor_label, resolved_width, resolved_align) = if caller_label == FLYOUT_LABEL {
            let cur = FLYOUT_META.lock().unwrap_or_else(|err| err.into_inner()).clone();
            let label = if cur.anchor_label.is_empty() {
                if is_sensors_kind(&kind) {
                    SENSORS_LABEL.to_string()
                } else {
                    TOOLS_LABEL.to_string()
                }
            } else {
                cur.anchor_label
            };
            let align_val = if cur.align.is_empty() {
                align.unwrap_or_else(|| "right".into())
            } else {
                cur.align
            };
            let w = if cur.width >= 160.0 { cur.width } else { width };
            (label, w, align_val)
        } else {
            let label = if caller_label.starts_with(super::modules::MOD_PREFIX)
                || caller_label == TOOLS_LABEL
                || caller_label == SENSORS_LABEL
                || caller_label == APPS_LABEL
            {
                caller_label
            } else if is_sensors_kind(&kind) {
                SENSORS_LABEL.to_string()
            } else {
                TOOLS_LABEL.to_string()
            };
            (label, width, align.unwrap_or_else(|| "right".into()))
        };
        show_flyout_with_meta(
            &handle,
            kind,
            FlyoutMeta {
                width: resolved_width,
                height,
                align: resolved_align,
                anchor_label,
                anchor_point: None,
            },
        );
        true
    })
    .await
}

#[tauri::command]
pub async fn dock_flyout_resize(_app: AppHandle, _width: f64, _height: f64) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub async fn dock_flyout_close(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || close(&handle)).await
}

#[tauri::command]
pub async fn dock_flyout_focusable(_app: AppHandle, _allow: bool) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub fn dock_flyout_state() -> Option<String> {
    OPEN_FLYOUT
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

pub(crate) fn is_allowed_settings_uri(uri: &str) -> bool {
    matches!(
        uri.trim(),
        "ms-settings:"
            | "ms-settings:typing"
            | "ms-settings:regionlanguage"
            | "ms-settings:network-wifi"
            | "ms-settings:bluetooth"
            | "ms-settings:nightlight"
            | "ms-settings:sound"
            | "ms-settings:display"
            | "ms-settings:powersleep"
            | "ms-settings:notifications"
    )
}

#[tauri::command]
pub async fn dock_open_settings(app: AppHandle, uri: String) -> Result<(), String> {
    let trimmed = uri.trim().to_string();
    if !is_allowed_settings_uri(&trimmed) {
        return Err("Неподдерживаемый адрес настроек".into());
    }
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || close(&handle)).await?;
    crate::shell::off_ui(move || {
        let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let code = unsafe {
            ShellExecuteW(
                None,
                windows::core::PCWSTR(op.as_ptr()),
                windows::core::PCWSTR(wide.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        if (code.0 as isize) <= 32 {
            return Err("Не удалось открыть параметры Windows".into());
        }
        Ok(())
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::{flyout_rect, flyout_rect_anchored, is_allowed_settings_uri};
    use crate::shell::dock::layout::DockEdge;

    #[test]
    fn settings_uri_allowlist_blocks_arbitrary_schemes() {
        assert!(is_allowed_settings_uri("ms-settings:"));
        assert!(is_allowed_settings_uri("ms-settings:typing"));
        assert!(is_allowed_settings_uri("ms-settings:network-wifi"));
        assert!(is_allowed_settings_uri("ms-settings:bluetooth"));
        assert!(is_allowed_settings_uri("ms-settings:sound"));
        assert!(!is_allowed_settings_uri("cmd.exe"));
        assert!(!is_allowed_settings_uri("https://example.com"));
        assert!(!is_allowed_settings_uri("ms-settings:privacy-microphone"));
    }

    #[test]
    fn flyout_sits_above_bottom_tools_bar_and_clamps_to_monitor() {
        let (x, y, w, h) = flyout_rect(
            (1500, 1020, 280, 52),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Bottom,
            336.0,
            400.0,
            "right",
        );
        // card right = 1780, card_x = 1444, win_x = 1444 - 12 = 1432
        assert_eq!(x, 1432);
        // card bottom = 1020 - 8 = 1012, card_y = 612, win_y = 612 - 12 = 600
        assert_eq!(y, 600);
        assert_eq!(w, 336 + 24);
        assert_eq!(h, 400 + 24);
    }

    #[test]
    fn flyout_rect_anchored_centers_on_icon_and_clamps_to_monitor() {
        // Bottom dock: icon at anchor_x=100 inside slot x=600..1100, y=1020..1072
        let (x, y, w, h) = flyout_rect_anchored(
            (600, 1020, 500, 52),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Bottom,
            232.0,
            200.0,
            100.0,
            26.0,
        );
        // cx = 700, card_x = 700 - 116 = 584, win_x = 584 - 12 = 572
        assert_eq!(x, 572);
        // card_y = 1020 - 8 - 200 = 812, win_y = 812 - 12 = 800
        assert_eq!(y, 800);
        assert_eq!(w, 232 + 24);
        assert_eq!(h, 200 + 24);

        // Top dock: clamped to left monitor margin (8) when icon near left edge
        let (tx, ty, _, _) = flyout_rect_anchored(
            (10, 8, 500, 52),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Top,
            232.0,
            180.0,
            20.0,
            26.0,
        );
        // card_x clamped to 8 => win_x = 8 - 12 = -4; card_y = 8 + 52 + 8 = 68 => win_y = 56
        assert_eq!(tx, -4);
        assert_eq!(ty, 56);

        // Left dock: sits to the right of slot (x=8+52+8=68 => win_x=56), vertically centered
        let (lx, ly, _, _) = flyout_rect_anchored(
            (8, 200, 52, 400),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Left,
            232.0,
            180.0,
            26.0,
            120.0,
        );
        assert_eq!(lx, 56);
        // cy = 320, card_y = 320 - 90 = 230, win_y = 218
        assert_eq!(ly, 218);

        // Right dock: sits to the left of slot (x=1860-8-232=1620 => win_x=1608)
        let (rx, ry, _, _) = flyout_rect_anchored(
            (1860, 200, 52, 400),
            (0, 0, 1920, 1080),
            1.0,
            DockEdge::Right,
            232.0,
            180.0,
            26.0,
            120.0,
        );
        assert_eq!(rx, 1608);
        assert_eq!(ry, 218);
    }
}
