//! Нативное GPU-окно стека уведомлений (`Lumen.NativeNotice`).
//!
//! Работает на выделенном потоке `shell::native_ui::runtime` (Direct2D + DirectWrite +
//! DirectComposition) с плавной 240 Гц VSync-анимацией входа карточек и раскрытия колоды.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect, LoadCursorW, RegisterClassW,
    SetCursor, SetWindowPos, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
    MA_NOACTIVATE, MB_OK, SWP_NOACTIVATE, SWP_SHOWWINDOW, WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_SETCURSOR, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::NoticeTone;
use crate::core::debug;
use crate::core::models::NotificationPrefs;
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::runtime::{self, monitor_at_cursor, primary_monitor};
use crate::shell::native_ui::Theme;
use crate::shell::window::geometry::place_in_bounds;

mod paint;

use paint::{card_width, stack_height, HitAction, RenderState, SHADOW_PAD};

const CLASS: windows::core::PCWSTR = w!("Lumen.NativeNotice");
const WM_MOUSELEAVE: u32 = 0x02A3;
const ENTER_SECS: f32 = 0.21;

#[derive(Clone, Debug)]
pub(super) struct NoticeItem {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub tone: NoticeTone,
    pub source: Option<String>,
    pub priority: bool,
}

thread_local! {
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static WINDOW: RefCell<Option<NoticeHost>> = const { RefCell::new(None) };
}

struct NoticeHost {
    hwnd: HWND,
    surface: Surface,
    scale: f32,
    theme: Theme,
    prefs: NotificationPrefs,
    items: Vec<NoticeItem>,
    enter_times: HashMap<u64, Instant>,
    hovered: bool,
    tracking_leave: bool,
    hover_hit: Option<HitAction>,
    pressed_id: Option<u64>,
    expand_t: f32,
    last_tick: Instant,
    win_x: i32,
    win_y: i32,
    win_w_px: i32,
    win_h_px: i32,
    logical_w: f32,
    logical_h: f32,
}

pub(super) fn sync(
    items: Vec<NoticeItem>,
    prefs: NotificationPrefs,
    theme_name: String,
    play_sound: bool,
) {
    if play_sound {
        std::thread::spawn(|| unsafe {
            let _ = MessageBeep(MB_OK);
        });
    }
    runtime::post(move || {
        runtime::register_ticker(tick_animation);
        if items.is_empty() || !prefs.enabled {
            close_on_ui();
            return;
        }
        if let Err(err) = apply_on_ui(items, prefs, Theme::by_name(&theme_name)) {
            close_on_ui();
            debug::note("warn", format!("Native notice: {err}"));
        }
    });
}

pub(super) fn close() {
    runtime::post(close_on_ui);
}

fn compute_window_frame(
    count: usize,
    expanded_space: bool,
    prefs: &NotificationPrefs,
) -> (i32, i32, i32, i32, f32, f32, f32) {
    let monitor = if prefs.monitor == "cursor" {
        monitor_at_cursor().1
    } else {
        primary_monitor()
    };
    let scale = monitor.scale.max(0.5);
    let cw = card_width(prefs.compact);
    let sh = stack_height(count, expanded_space, prefs.compact);
    let lw = cw + SHADOW_PAD * 2.0;
    let lh = sh + SHADOW_PAD * 2.0;
    let w_px = (f64::from(lw) * f64::from(scale)).round() as i32;
    let h_px = (f64::from(lh) * f64::from(scale)).round() as i32;

    // Компенсируем прозрачную тень, чтобы видимая карточка стояла на точном prefs.margin от края.
    let effective_margin = (f64::from(prefs.margin) - f64::from(SHADOW_PAD - 8.0)).max(0.0);
    let work = monitor.work;
    let (x, y) = place_in_bounds(
        f64::from(work.left),
        f64::from(work.top),
        f64::from(work.right - work.left),
        f64::from(work.bottom - work.top),
        f64::from(w_px),
        f64::from(h_px),
        &prefs.position,
        effective_margin * f64::from(scale),
    );
    (x.round() as i32, y.round() as i32, w_px, h_px, lw, lh, scale)
}

fn apply_on_ui(
    items: Vec<NoticeItem>,
    prefs: NotificationPrefs,
    theme: Theme,
) -> Result<(), String> {
    let now = Instant::now();
    let updated = WINDOW.with(|slot| -> Result<Option<(HWND, i32, i32, i32, i32)>, String> {
        let mut borrow = slot.borrow_mut();
        let Some(host) = borrow.as_mut() else {
            return Ok(None);
        };
        host.theme = theme;
        host.prefs = prefs.clone();
        for item in &items {
            host.enter_times.entry(item.id).or_insert(now);
        }
        host.enter_times
            .retain(|id, _| items.iter().any(|item| item.id == *id));
        if items.len() <= 1 {
            host.expand_t = 0.0;
        }
        host.items = items.clone();
        host.last_tick = now;

        let need_expanded = (host.hovered || host.expand_t > 0.02) && host.items.len() > 1;
        let (x, y, w_px, h_px, lw, lh, scale) =
            compute_window_frame(host.items.len(), need_expanded, &host.prefs);
        let resized = w_px != host.win_w_px
            || h_px != host.win_h_px
            || (scale - host.scale).abs() > 0.001;
        host.scale = scale;
        host.logical_w = lw;
        host.logical_h = lh;
        host.win_x = x;
        host.win_y = y;
        host.win_w_px = w_px;
        host.win_h_px = h_px;
        if resized {
            with_gpu(|gpu| host.surface.resize(gpu, w_px as u32, h_px as u32, scale))
                .map_err(|e| e.to_string())?;
        }
        host.draw(now).map_err(|e| e.to_string())?;
        Ok(Some((host.hwnd, x, y, w_px, h_px)))
    })?;

    if let Some((hwnd, x, y, w_px, h_px)) = updated {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                w_px,
                h_px,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        runtime::request_animation();
        return Ok(());
    }

    let (x, y, w_px, h_px, lw, lh, scale) = compute_window_frame(items.len(), false, &prefs);
    let hwnd = create_window(x, y, w_px, h_px).map_err(|e| e.to_string())?;
    let surface = with_gpu(|gpu| Surface::new(gpu, hwnd, w_px as u32, h_px as u32, scale))
        .map_err(|e| e.to_string())?;

    let mut enter_times = HashMap::new();
    for item in &items {
        enter_times.insert(item.id, now);
    }

    let host = NoticeHost {
        hwnd,
        surface,
        scale,
        theme,
        prefs,
        items,
        enter_times,
        hovered: false,
        tracking_leave: false,
        hover_hit: None,
        pressed_id: None,
        expand_t: 0.0,
        last_tick: now,
        win_x: x,
        win_y: y,
        win_w_px: w_px,
        win_h_px: h_px,
        logical_w: lw,
        logical_h: lh,
    };
    host.draw(now).map_err(|e| e.to_string())?;
    WINDOW.with(|slot| *slot.borrow_mut() = Some(host));
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            w_px,
            h_px,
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
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Lumen — Уведомление"),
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
    let host = WINDOW.with(|slot| slot.borrow_mut().take());
    if let Some(host) = host {
        unsafe {
            let _ = DestroyWindow(host.hwnd);
        }
    }
}

fn tick_animation(now: Instant) -> bool {
    let mut resize_pos: Option<(HWND, i32, i32, i32, i32)> = None;
    let active = WINDOW.with(|slot| {
        let Ok(mut borrow) = slot.try_borrow_mut() else {
            return false;
        };
        let Some(host) = borrow.as_mut() else {
            return false;
        };
        let (keep, pending_pos) = host.step(now);
        resize_pos = pending_pos;
        keep
    });
    if let Some((hwnd, x, y, w, h)) = resize_pos {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
    active
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => {
            let hit = WINDOW.with(|slot| {
                let Ok(borrow) = slot.try_borrow() else {
                    return HTTRANSPARENT;
                };
                let Some(host) = borrow.as_ref() else {
                    return HTTRANSPARENT;
                };
                let sx = lparam.0 as i16 as i32;
                let sy = (lparam.0 >> 16) as i16 as i32;
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_err() {
                    return HTTRANSPARENT;
                }
                let lx = (sx - rect.left) as f32 / host.scale;
                let ly = (sy - rect.top) as f32 / host.scale;
                if host.hit_test(lx, ly).is_some() {
                    HTCLIENT as i32
                } else {
                    HTTRANSPARENT
                }
            });
            return LRESULT(hit as isize);
        }
        WM_SETCURSOR => {
            let hand = WINDOW.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|b| b.as_ref().map(|h| h.hover_hit.is_some()))
                    .unwrap_or(false)
            });
            let id = if hand { IDC_HAND } else { IDC_ARROW };
            if let Ok(cursor) = LoadCursorW(None, id) {
                SetCursor(Some(cursor));
                return LRESULT(1);
            }
        }
        WM_CLOSE => {
            super::on_native_dismiss(None);
        }
        WM_MOUSELEAVE => {
            let mut hover_changed = false;
            WINDOW.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(host) = borrow.as_mut() {
                        host.tracking_leave = false;
                        host.pressed_id = None;
                        if host.hovered || host.hover_hit.is_some() {
                            host.hovered = false;
                            host.hover_hit = None;
                            host.last_tick = Instant::now();
                            let _ = host.draw(host.last_tick);
                            hover_changed = true;
                        }
                    }
                }
            });
            if hover_changed {
                super::on_native_hover(false);
                runtime::request_animation();
            }
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            let mut dismiss_id: Option<u64> = None;
            let mut hover_became_true = false;
            let mut resize_pos: Option<(HWND, i32, i32, i32, i32)> = None;
            WINDOW.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                let Some(host) = borrow.as_mut() else {
                    return;
                };
                let x = lparam.0 as i16 as i32;
                let y = (lparam.0 >> 16) as i16 as i32;
                let lx = x as f32 / host.scale;
                let ly = y as f32 / host.scale;
                match message {
                    WM_MOUSEMOVE => {
                        if !host.tracking_leave {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            if TrackMouseEvent(&mut tme).is_ok() {
                                host.tracking_leave = true;
                            }
                        }
                        if !host.hovered {
                            host.hovered = true;
                            hover_became_true = true;
                            host.last_tick = Instant::now();
                            if host.items.len() > 1 {
                                resize_pos = host.resize_for(true);
                            }
                        }
                        let next = host.hit_test(lx, ly);
                        if next != host.hover_hit || hover_became_true {
                            host.hover_hit = next;
                            let _ = host.draw(Instant::now());
                        }
                    }
                    WM_LBUTTONDOWN => {
                        host.pressed_id = host.hit_test(lx, ly).map(|h| h.id());
                    }
                    WM_LBUTTONUP => {
                        let pressed = host.pressed_id.take();
                        let hit = host.hit_test(lx, ly).map(|h| h.id());
                        if pressed.is_some() && pressed == hit {
                            dismiss_id = hit;
                        }
                    }
                    _ => {}
                }
            });
            if let Some((hwnd, x, y, w, h)) = resize_pos {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if hover_became_true {
                super::on_native_hover(true);
                runtime::request_animation();
            }
            if let Some(id) = dismiss_id {
                super::on_native_dismiss(Some(id));
            }
        }
        _ => return DefWindowProcW(hwnd, message, wparam, lparam),
    }
    LRESULT(0)
}

impl NoticeHost {
    fn resize_for(&mut self, expanded_space: bool) -> Option<(HWND, i32, i32, i32, i32)> {
        let (x, y, w_px, h_px, lw, lh, scale) =
            compute_window_frame(self.items.len(), expanded_space, &self.prefs);
        if w_px == self.win_w_px
            && h_px == self.win_h_px
            && x == self.win_x
            && y == self.win_y
            && (scale - self.scale).abs() <= 0.001
        {
            return None;
        }
        self.scale = scale;
        self.logical_w = lw;
        self.logical_h = lh;
        self.win_x = x;
        self.win_y = y;
        self.win_w_px = w_px;
        self.win_h_px = h_px;
        let _ = with_gpu(|gpu| self.surface.resize(gpu, w_px as u32, h_px as u32, scale));
        Some((self.hwnd, x, y, w_px, h_px))
    }

    fn enter_progress(&self, id: u64, now: Instant) -> f32 {
        let Some(started) = self.enter_times.get(&id) else {
            return 1.0;
        };
        let raw = (now.saturating_duration_since(*started).as_secs_f32() / ENTER_SECS)
            .clamp(0.0, 1.0);
        1.0 - (1.0 - raw).powi(3)
    }

    fn hit_test(&self, lx: f32, ly: f32) -> Option<HitAction> {
        paint::hit_test(
            &self.items,
            &self.prefs.position,
            self.prefs.compact,
            self.expand_t,
            self.logical_w,
            self.logical_h,
            lx,
            ly,
        )
    }

    fn draw(&self, now: Instant) -> windows::core::Result<()> {
        let progress: Vec<f32> = self
            .items
            .iter()
            .map(|item| self.enter_progress(item.id, now))
            .collect();
        let state = RenderState {
            theme: self.theme,
            items: &self.items,
            enter_progress: &progress,
            position: &self.prefs.position,
            compact: self.prefs.compact,
            expand_t: self.expand_t,
            logical_w: self.logical_w,
            logical_h: self.logical_h,
            hover_hit: self.hover_hit,
        };
        with_gpu(|gpu| self.surface.draw(gpu, |ctx| paint::render(ctx, &state)))
    }

    fn step(&mut self, now: Instant) -> (bool, Option<(HWND, i32, i32, i32, i32)>) {
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .min(0.05);
        self.last_tick = now;

        let mut changed = false;
        let mut active = false;
        let mut pending_pos = None;

        // 1. Вход новых карточек.
        for item in &self.items {
            if self.enter_progress(item.id, now) < 0.999 {
                changed = true;
                active = true;
            }
        }

        // 2. Плавное раскрытие/сворачивание колоды при наведении.
        let target_expand = if self.hovered && self.items.len() > 1 {
            1.0
        } else {
            0.0
        };
        let diff = target_expand - self.expand_t;
        if diff.abs() > 0.002 {
            let factor = 1.0 - (-18.0 * dt).exp();
            self.expand_t += diff * factor;
            changed = true;
            active = true;
        } else if (self.expand_t - target_expand).abs() > 0.0 {
            self.expand_t = target_expand;
            changed = true;
            if target_expand == 0.0 && !self.hovered {
                pending_pos = self.resize_for(false);
            }
        }

        if changed {
            let _ = self.draw(now);
        }
        (active, pending_pos)
    }
}
