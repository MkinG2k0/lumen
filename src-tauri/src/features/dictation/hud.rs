//! Нативный GPU-HUD диктовки (`Lumen.NativeDictationHud`).
//!
//! Не забирает фокус (`WS_EX_NOACTIVATE` + `MA_NOACTIVATE`) и пропускает клики
//! (`WS_EX_TRANSPARENT` + `HTTRANSPARENT`), работает на выделенном потоке
//! `shell::native_ui::runtime`.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, LoadCursorW,
    RegisterClassW, SetWindowPos, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, MA_NOACTIVATE,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, WM_CLOSE, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::core::debug;
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::runtime::{self, monitor_at_cursor};
use crate::shell::native_ui::Theme;

mod paint;

use paint::{measure_card_height, render, CARD_W, SHADOW_PAD};

const CLASS: windows::core::PCWSTR = w!("Lumen.NativeDictationHud");
const EXIT_SECS: f32 = 0.2;
const INPUT_GAP_PX: f32 = 12.0;
const BOTTOM_GAP_PX: f32 = 14.0;

static HUD_HWND: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static HOST: RefCell<Option<HudHost>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug)]
pub(super) enum HudContent {
    Downloading {
        file: String,
        progress: f32,
        downloaded_mb: f32,
        total_mb: f32,
    },
    Loading,
    Listening {
        text: String,
        lang: String,
        target_is_input: bool,
        locked: bool,
        level: f32,
        elapsed_secs: u32,
        hotkey_label: String,
    },
    Finalizing {
        text: String,
        lang: String,
        target_is_input: bool,
    },
    Done {
        text: String,
        copied: bool,
    },
    Empty,
    Error {
        message: String,
    },
}

#[derive(Clone, Debug)]
pub(super) struct HudShowRequest {
    pub content: HudContent,
    pub mode: String,
    pub anchor: Option<RECT>,
    pub theme_name: String,
    pub auto_hide_ms: Option<u64>,
}

struct HudHost {
    hwnd: HWND,
    surface: Surface,
    theme: Theme,
    content: HudContent,
    mode: String,
    anchor: Option<RECT>,
    scale: f32,
    card_h: f32,
    win_x: i32,
    win_y: i32,
    win_w_px: i32,
    win_h_px: i32,
    opened_at: Instant,
    hide_at: Option<Instant>,
    exiting_at: Option<Instant>,
}

pub(super) fn current_hwnd() -> isize {
    HUD_HWND.load(Ordering::Acquire)
}

pub(super) fn show(req: HudShowRequest) {
    runtime::post(move || {
        runtime::register_ticker(tick_animation);
        if let Err(err) = apply_on_ui(req) {
            close_on_ui();
            debug::note("warn", format!("Native dictation HUD: {err}"));
        }
    });
}

pub(super) fn hide() {
    runtime::post(close_on_ui);
}

fn is_above_input(mode: &str) -> bool {
    matches!(mode, "above-input" | "aboveInput")
}

fn visible_bottom_dock_top(work: RECT) -> Option<i32> {
    use crate::shell::dock::{native_bar, APPS_LABEL, SENSORS_LABEL, TOOLS_LABEL};

    let mid_y = (work.top + work.bottom) / 2;
    let mut best_top: Option<i32> = None;
    for label in [APPS_LABEL, TOOLS_LABEL, SENSORS_LABEL] {
        let Some((left, top, right, bottom)) = native_bar::visible_rect_of(label) else {
            continue;
        };
        if right <= left || bottom <= top {
            continue;
        }
        let cx = (left + right) / 2;
        if cx < work.left || cx > work.right {
            continue;
        }
        // Только нижний тулбар на этом мониторе.
        if top < mid_y || top > work.bottom + 80 {
            continue;
        }
        best_top = Some(match best_top {
            Some(prev) => prev.min(top),
            None => top,
        });
    }
    best_top
}

pub(super) fn compute_hud_position(
    work: RECT,
    scale: f32,
    card_w: f32,
    card_h: f32,
    pad: f32,
    mode: &str,
    anchor: Option<RECT>,
    bottom_dock_top: Option<i32>,
) -> (i32, i32) {
    let s = scale.max(0.5);
    let card_w_px = card_w * s;
    let card_h_px = card_h * s;
    let pad_px = pad * s;
    let gap_px = INPUT_GAP_PX * s;
    let bottom_gap_px = BOTTOM_GAP_PX * s;
    let margin_px = 8.0 * s;

    let work_left = work.left as f32;
    let work_top = work.top as f32;
    let work_right = work.right as f32;
    let work_bottom = work.bottom as f32;
    let effective_bottom = bottom_dock_top
        .map(|top| (top as f32).min(work_bottom))
        .unwrap_or(work_bottom);

    let bottom_center = (
        work_left + (work_right - work_left - card_w_px) * 0.5,
        effective_bottom - bottom_gap_px - card_h_px,
    );

    let (card_x, card_y) = if is_above_input(mode) {
        if let Some(rect) = anchor {
            let center_x = (rect.left + rect.right) as f32 * 0.5;
            let raw_x = center_x - card_w_px * 0.5;
            let above_y = rect.top as f32 - gap_px - card_h_px;
            let below_y = rect.bottom as f32 + gap_px;
            let raw_y = if above_y >= work_top + margin_px {
                above_y
            } else if below_y + card_h_px <= effective_bottom - margin_px {
                below_y
            } else {
                work_top + margin_px
            };
            (raw_x, raw_y)
        } else {
            bottom_center
        }
    } else {
        bottom_center
    };

    let min_x = work_left + margin_px;
    let max_x = (work_right - margin_px - card_w_px).max(min_x);
    let min_y = work_top + margin_px;
    let max_y = (effective_bottom - margin_px - card_h_px).max(min_y);

    let clamped_x = card_x.clamp(min_x, max_x);
    let clamped_y = card_y.clamp(min_y, max_y);

    (
        (clamped_x - pad_px).round() as i32,
        (clamped_y - pad_px).round() as i32,
    )
}

fn monitor_for_hmonitor(hmon: HMONITOR) -> (RECT, f32) {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let work = if !hmon.is_invalid() && GetMonitorInfoW(hmon, &mut info).as_bool() {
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
        (work, scale.max(0.5))
    }
}

fn target_monitor(mode: &str, anchor: Option<RECT>) -> (RECT, f32) {
    if is_above_input(mode) {
        if let Some(rect) = anchor {
            let pt = POINT {
                x: (rect.left + rect.right) / 2,
                y: (rect.top + rect.bottom) / 2,
            };
            let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
            return monitor_for_hmonitor(hmon);
        }
    }
    let fg = unsafe { GetForegroundWindow() };
    if !fg.0.is_null() && fg.0 as isize != current_hwnd() {
        let hmon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
        if !hmon.is_invalid() {
            return monitor_for_hmonitor(hmon);
        }
    }
    let (_, mon) = monitor_at_cursor();
    (mon.work, mon.scale.max(0.5))
}

fn apply_on_ui(req: HudShowRequest) -> Result<(), String> {
    let now = Instant::now();
    let theme = Theme::by_name(&req.theme_name);
    let card_h = with_gpu(|gpu| Ok(measure_card_height(gpu, &req.content)))
        .map_err(|e| e.to_string())?;
    let (work, scale) = target_monitor(&req.mode, req.anchor);
    let dock_top = visible_bottom_dock_top(work);
    let (win_x, win_y) = compute_hud_position(
        work,
        scale,
        CARD_W,
        card_h,
        SHADOW_PAD,
        &req.mode,
        req.anchor,
        dock_top,
    );
    let win_w_px = ((CARD_W + SHADOW_PAD * 2.0) * scale).round() as i32;
    let win_h_px = ((card_h + SHADOW_PAD * 2.0) * scale).round() as i32;
    let hide_at = req
        .auto_hide_ms
        .map(|ms| now + Duration::from_millis(ms));

    let updated = HOST.with(|slot| -> Result<Option<HWND>, String> {
        let mut borrow = slot.borrow_mut();
        let Some(host) = borrow.as_mut() else {
            return Ok(None);
        };
        let resized = win_w_px != host.win_w_px
            || win_h_px != host.win_h_px
            || (scale - host.scale).abs() > 0.001;
        host.theme = theme;
        host.content = req.content.clone();
        host.mode = req.mode.clone();
        host.anchor = req.anchor;
        host.scale = scale;
        host.card_h = card_h;
        host.win_x = win_x;
        host.win_y = win_y;
        host.win_w_px = win_w_px;
        host.win_h_px = win_h_px;
        host.hide_at = hide_at;
        host.exiting_at = None;
        if resized {
            with_gpu(|gpu| {
                host.surface
                    .resize(gpu, win_w_px as u32, win_h_px as u32, scale)
            })
            .map_err(|e| e.to_string())?;
        }
        host.draw(now).map_err(|e| e.to_string())?;
        Ok(Some(host.hwnd))
    })?;

    if let Some(hwnd) = updated {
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
        return Ok(());
    }

    let hwnd = create_window(win_x, win_y, win_w_px, win_h_px).map_err(|e| e.to_string())?;
    let surface = with_gpu(|gpu| Surface::new(gpu, hwnd, win_w_px as u32, win_h_px as u32, scale))
        .map_err(|e| e.to_string())?;
    HUD_HWND.store(hwnd.0 as isize, Ordering::Release);
    let host = HudHost {
        hwnd,
        surface,
        theme,
        content: req.content,
        mode: req.mode,
        anchor: req.anchor,
        scale,
        card_h,
        win_x,
        win_y,
        win_w_px,
        win_h_px,
        opened_at: now,
        hide_at,
        exiting_at: None,
    };
    host.draw(now).map_err(|e| e.to_string())?;
    HOST.with(|slot| *slot.borrow_mut() = Some(host));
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
            WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW
                | WS_EX_TOPMOST
                | WS_EX_TRANSPARENT,
            CLASS,
            w!("Lumen — Диктовка"),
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
    HUD_HWND.store(0, Ordering::Release);
    let host = HOST.with(|slot| slot.borrow_mut().take());
    if let Some(host) = host {
        unsafe {
            let _ = DestroyWindow(host.hwnd);
        }
    }
}

fn tick_animation(now: Instant) -> bool {
    let mut should_close = false;
    let keep = HOST.with(|slot| {
        let Ok(mut borrow) = slot.try_borrow_mut() else {
            return false;
        };
        let Some(host) = borrow.as_mut() else {
            return false;
        };
        if let Some(hide_at) = host.hide_at {
            if now >= hide_at && host.exiting_at.is_none() {
                host.exiting_at = Some(now);
            }
        }
        if let Some(exiting_at) = host.exiting_at {
            let t = (now.saturating_duration_since(exiting_at).as_secs_f32() / EXIT_SECS)
                .clamp(0.0, 1.0);
            if t >= 1.0 {
                should_close = true;
                return false;
            }
        }
        let _ = host.draw(now);
        true
    });
    if should_close {
        close_on_ui();
        return false;
    }
    keep
}

impl HudHost {
    fn draw(&self, now: Instant) -> windows::core::Result<()> {
        let phase_secs = now.saturating_duration_since(self.opened_at).as_secs_f32();
        let enter_alpha = (phase_secs / 0.12).clamp(0.0, 1.0);
        let exit_alpha = match self.exiting_at {
            Some(at) => (1.0 - now.saturating_duration_since(at).as_secs_f32() / EXIT_SECS)
                .clamp(0.0, 1.0),
            None => 1.0,
        };
        let alpha = enter_alpha * exit_alpha;
        with_gpu(|gpu| {
            self.surface.draw(gpu, |_ctx| {
                render(gpu, self.theme, &self.content, self.card_h, alpha, phase_secs);
            })
        })
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_CLOSE => {
            close_on_ui();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn places_bottom_center_above_toolbar_when_mode_is_center_or_no_anchor() {
        let work = rect(0, 0, 1920, 1040);
        let (x, y) = compute_hud_position(work, 1.0, 420.0, 80.0, 14.0, "center", None, None);
        assert_eq!(x + 14, 750);
        assert_eq!(y + 14 + 80, 1040 - 14);

        // Falls back to bottom-center above toolbar when above-input has no anchor.
        let (x2, y2) =
            compute_hud_position(work, 1.0, 420.0, 80.0, 14.0, "above-input", None, None);
        assert_eq!((x2, y2), (x, y));

        // When Lumen custom dock sits above work.bottom (e.g. taskbar hidden), sits right above dock.
        let full_work = rect(0, 0, 1920, 1080);
        let (dx, dy) =
            compute_hud_position(full_work, 1.0, 420.0, 80.0, 14.0, "center", None, Some(1020));
        assert_eq!(dx + 14, 750);
        assert_eq!(dy + 14 + 80, 1020 - 14);

        // Growing card height keeps bottom edge pinned above toolbar.
        let (_, dy_tall) =
            compute_hud_position(full_work, 1.0, 420.0, 160.0, 14.0, "center", None, Some(1020));
        assert_eq!(dy_tall + 14 + 160, 1020 - 14);
    }

    #[test]
    fn above_input_pins_bottom_above_anchor_as_card_grows() {
        let work = rect(0, 0, 1920, 1040);
        let anchor = rect(800, 600, 1200, 640);
        let (x1, y1) =
            compute_hud_position(work, 1.0, 420.0, 68.0, 14.0, "above-input", Some(anchor), None);
        let (x2, y2) =
            compute_hud_position(work, 1.0, 420.0, 140.0, 14.0, "aboveInput", Some(anchor), None);
        assert_eq!(x1, x2);
        let bottom1 = y1 + 14 + 68;
        let bottom2 = y2 + 14 + 140;
        assert_eq!(bottom1, 600 - 12);
        assert_eq!(bottom2, 600 - 12);
    }

    #[test]
    fn above_input_flips_below_near_top_edge_and_clamps_sides() {
        let work = rect(0, 0, 1920, 1040);
        let top_anchor = rect(10, 20, 210, 56);
        let (x, y) = compute_hud_position(
            work,
            1.0,
            420.0,
            80.0,
            14.0,
            "above-input",
            Some(top_anchor),
            None,
        );
        assert_eq!(x + 14, 8);
        assert_eq!(y + 14, 56 + 12);

        let right_anchor = rect(1800, 500, 1915, 536);
        let (rx, _) = compute_hud_position(
            work,
            1.0,
            420.0,
            80.0,
            14.0,
            "above-input",
            Some(right_anchor),
            None,
        );
        assert_eq!(rx + 14 + 420, 1920 - 8);
    }

    #[test]
    fn supports_negative_multi_monitor_coordinates() {
        let work = rect(-1920, -200, 0, 880);
        let (x, y) = compute_hud_position(work, 1.0, 420.0, 80.0, 14.0, "center", None, None);
        assert_eq!(x + 14, -1920 + (1920 - 420) / 2);
        assert_eq!(y + 14 + 80, 880 - 14);
    }
}
