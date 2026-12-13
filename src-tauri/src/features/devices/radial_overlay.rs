//! Нативный полупрозрачный оверлей Actions Ring вокруг курсора (GDI UpdateLayeredWindow + fontdue).

use std::f32::consts::TAU;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use fontdue::{Font, FontSettings};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
    MonitorFromPoint, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, IsWindow,
    MsgWaitForMultipleObjects, PeekMessageW, RegisterClassExW, SetWindowPos, ShowWindow,
    TranslateMessage, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, MSG, PM_REMOVE,
    QS_ALLINPUT, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

#[derive(Debug, Clone, PartialEq)]
pub struct RadialOverlaySpec {
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub radius: u16,
    pub deadzone: u16,
    pub labels: Vec<String>,
    pub center_label: String,
    pub active_slot: Option<usize>,
    pub vector: (i32, i32),
    pub theme: String,
}

enum OverlayCmd {
    Show(RadialOverlaySpec),
    Hide,
    Shutdown(Sender<()>),
}

static TX: OnceLock<Mutex<Option<Sender<OverlayCmd>>>> = OnceLock::new();
static WAKE: OnceLock<isize> = OnceLock::new();
static START_GATE: Mutex<()> = Mutex::new(());

fn tx_slot() -> &'static Mutex<Option<Sender<OverlayCmd>>> {
    TX.get_or_init(|| Mutex::new(None))
}

fn wake_handle() -> Option<HANDLE> {
    WAKE.get()
        .copied()
        .map(|raw| HANDLE(raw as *mut std::ffi::c_void))
}

fn wake() {
    if let Some(handle) = wake_handle() {
        unsafe {
            let _ = SetEvent(handle);
        }
    }
}

fn ensure_worker() -> Option<Sender<OverlayCmd>> {
    let _guard = START_GATE.lock().unwrap_or_else(|e| e.into_inner());
    {
        let guard = tx_slot().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = guard.as_ref() {
            return Some(tx.clone());
        }
    }
    if WAKE.get().is_none() {
        let ev = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.ok()?;
        let _ = WAKE.set(ev.0 as isize);
    }
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("lumen-radial-overlay".into())
        .spawn(move || worker_loop(rx))
        .ok()?;
    *tx_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(tx.clone());
    Some(tx)
}

pub fn show(spec: RadialOverlaySpec) {
    let Some(tx) = ensure_worker() else {
        return;
    };
    if tx.send(OverlayCmd::Show(spec)).is_ok() {
        wake();
    }
}

pub fn hide() {
    let tx = tx_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if let Some(tx) = tx {
        if tx.send(OverlayCmd::Hide).is_ok() {
            wake();
        }
    }
}

pub fn shutdown() {
    let tx = tx_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some(tx) = tx else {
        return;
    };
    let (ack_tx, ack_rx) = mpsc::channel();
    if tx.send(OverlayCmd::Shutdown(ack_tx)).is_err() {
        return;
    }
    wake();
    let _ = ack_rx.recv_timeout(Duration::from_millis(500));
}

struct WorkerState {
    hwnd: Option<HWND>,
    class_ready: bool,
    visible: bool,
    last_spec: Option<RadialOverlaySpec>,
    pixels: Vec<u8>,
}

impl WorkerState {
    fn new() -> Self {
        Self {
            hwnd: None,
            class_ready: false,
            visible: false,
            last_spec: None,
            pixels: Vec::new(),
        }
    }

    fn ensure_window(&mut self) -> Option<HWND> {
        if let Some(hwnd) = self.hwnd {
            if unsafe { IsWindow(Some(hwnd)).as_bool() } {
                return Some(hwnd);
            }
            self.hwnd = None;
            self.visible = false;
        }
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            let class_name = w!("LumenRadialOverlay");
            if !self.class_ready {
                let _ = RegisterClassExW(&WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: HINSTANCE(instance.0),
                    lpszClassName: class_name,
                    ..Default::default()
                });
                self.class_ready = true;
            }
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST,
                class_name,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .ok()?;
            let _ = ShowWindow(hwnd, SW_HIDE);
            self.hwnd = Some(hwnd);
            Some(hwnd)
        }
    }

    fn hide_window(&mut self) {
        if self.visible {
            if let Some(hwnd) = self.hwnd {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            self.visible = false;
        }
        self.last_spec = None;
    }

    fn show_spec(&mut self, spec: RadialOverlaySpec) {
        if spec.labels.is_empty() {
            self.hide_window();
            return;
        }
        if self.visible && self.last_spec.as_ref() == Some(&spec) {
            return;
        }
        let Some(hwnd) = self.ensure_window() else {
            return;
        };
        let size = window_size_for_radius(spec.radius);
        let (win_x, win_y) = clamp_to_monitor(spec.cursor_x, spec.cursor_y, size);
        render_radial_menu(&mut self.pixels, size, &spec);
        if present_overlay(hwnd, win_x, win_y, size, &self.pixels, self.visible) {
            self.visible = true;
            self.last_spec = Some(spec);
        }
    }

    fn destroy(&mut self) {
        self.hide_window();
        if let Some(hwnd) = self.hwnd.take() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn worker_loop(rx: Receiver<OverlayCmd>) {
    let mut state = WorkerState::new();
    loop {
        let mut pending_show: Option<RadialOverlaySpec> = None;
        let mut pending_hide = false;
        let mut shutdown_ack: Option<Sender<()>> = None;

        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                OverlayCmd::Show(spec) => {
                    pending_show = Some(spec);
                    pending_hide = false;
                }
                OverlayCmd::Hide => {
                    pending_show = None;
                    pending_hide = true;
                }
                OverlayCmd::Shutdown(ack) => {
                    shutdown_ack = Some(ack);
                    break;
                }
            }
        }

        if let Some(ack) = shutdown_ack {
            state.destroy();
            let _ = ack.send(());
            return;
        }

        if pending_hide {
            state.hide_window();
        } else if let Some(spec) = pending_show {
            state.show_spec(spec);
        }

        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if let Some(handle) = wake_handle() {
                let handles = [handle];
                let _ = MsgWaitForMultipleObjects(Some(&handles), false, 500, QS_ALLINPUT);
            } else {
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

pub fn window_size_for_radius(radius: u16) -> i32 {
    let outer_r = i32::from(radius.clamp(90, 240));
    (outer_r + 16) * 2
}

fn clamp_to_monitor(cursor_x: i32, cursor_y: i32, size: i32) -> (i32, i32) {
    let half = size / 2;
    let mut x = cursor_x - half;
    let mut y = cursor_y - half;
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: cursor_x,
                y: cursor_y,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let rc = info.rcMonitor;
            let max_x = (rc.right - size).max(rc.left);
            let max_y = (rc.bottom - size).max(rc.top);
            x = x.clamp(rc.left, max_x);
            y = y.clamp(rc.top, max_y);
        }
    }
    (x, y)
}

fn present_overlay(
    hwnd: HWND,
    x: i32,
    y: i32,
    size: i32,
    pixels: &[u8],
    was_shown: bool,
) -> bool {
    let expected = (size as usize) * (size as usize) * 4;
    if size <= 0 || pixels.len() < expected {
        return false;
    }
    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.0.is_null() {
            return false;
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.0.is_null() {
            let _ = ReleaseDC(None, hdc_screen);
            return false;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(hdc_mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return false;
        };
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, expected);
        }
        let old = SelectObject(hdc_mem, bitmap.into());
        let win_size = SIZE { cx: size, cy: size };
        let src = POINT { x: 0, y: 0 };
        let dst = POINT { x, y };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let updated = UpdateLayeredWindow(
            hwnd,
            Some(hdc_screen),
            Some(&dst),
            Some(&win_size),
            Some(hdc_mem),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        let _ = SelectObject(hdc_mem, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);
        if updated.is_err() {
            return false;
        }
        if !was_shown {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                size,
                size,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        true
    }
}

struct Palette {
    bg: (u8, u8, u8),
    surface: (u8, u8, u8),
    ink: (u8, u8, u8),
    muted: (u8, u8, u8),
    border: (u8, u8, u8),
    accent: (u8, u8, u8),
}

fn theme_palette(theme: &str) -> Palette {
    match theme {
        "midnight" => Palette {
            bg: (12, 18, 32),
            surface: (19, 27, 44),
            ink: (232, 238, 252),
            muted: (143, 149, 165),
            border: (42, 56, 86),
            accent: (168, 192, 255),
        },
        "ember" => Palette {
            bg: (20, 16, 14),
            surface: (29, 24, 21),
            ink: (246, 239, 232),
            muted: (155, 149, 143),
            border: (58, 48, 42),
            accent: (232, 196, 160),
        },
        "chalk" => Palette {
            bg: (244, 244, 245),
            surface: (232, 232, 236),
            ink: (24, 24, 27),
            muted: (104, 104, 106),
            border: (196, 196, 204),
            accent: (63, 74, 60),
        },
        _ => Palette {
            bg: (16, 16, 18),
            surface: (24, 24, 28),
            ink: (244, 244, 245),
            muted: (152, 152, 153),
            border: (52, 52, 58),
            accent: (213, 221, 208),
        },
    }
}

fn ui_font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(|| {
        let bytes = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf")
            .or_else(|_| std::fs::read(r"C:\Windows\Fonts\segoeui.ttf"))
            .ok()?;
        Font::from_bytes(bytes, FontSettings::default()).ok()
    })
    .as_ref()
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
}

#[inline]
fn premultiply(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
    if a == 0 {
        return [0, 0, 0, 0];
    }
    let aa = u16::from(a);
    let pb = ((u16::from(b) * aa + 127) / 255).min(aa) as u8;
    let pg = ((u16::from(g) * aa + 127) / 255).min(aa) as u8;
    let pr = ((u16::from(r) * aa + 127) / 255).min(aa) as u8;
    [pb, pg, pr, a]
}

#[inline]
fn blend_pixel(buf: &mut [u8], width: usize, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
    if x < 0 || y < 0 || a == 0 {
        return;
    }
    let idx = (y as usize * width + x as usize) * 4;
    if idx + 3 >= buf.len() {
        return;
    }
    let src = premultiply(r, g, b, a);
    if a == 255 || buf[idx + 3] == 0 {
        buf[idx..idx + 4].copy_from_slice(&src);
        return;
    }
    let inv = 255 - u16::from(a);
    let na = a.saturating_add(((u16::from(buf[idx + 3]) * inv + 127) / 255) as u8);
    let nb = src[0]
        .saturating_add(((u16::from(buf[idx]) * inv + 127) / 255) as u8)
        .min(na);
    let ng = src[1]
        .saturating_add(((u16::from(buf[idx + 1]) * inv + 127) / 255) as u8)
        .min(na);
    let nr = src[2]
        .saturating_add(((u16::from(buf[idx + 2]) * inv + 127) / 255) as u8)
        .min(na);
    buf[idx] = nb;
    buf[idx + 1] = ng;
    buf[idx + 2] = nr;
    buf[idx + 3] = na;
}

fn is_light_theme(pal: &Palette) -> bool {
    pal.bg.0 > 128 && pal.bg.1 > 128 && pal.bg.2 > 128
}

#[inline]
fn lerp_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    (
        lerp_u8(a.0, b.0, t),
        lerp_u8(a.1, b.1, t),
        lerp_u8(a.2, b.2, t),
    )
}

/// Signed distance to a rounded-corner annular sector (petal) with uniform inter-sector gap.
#[allow(clippy::too_many_arguments)]
#[inline]
fn petal_sdf(
    u: f32,
    v: f32,
    dist: f32,
    inner_r: f32,
    outer_r: f32,
    sin_a: f32,
    cos_a: f32,
    half_gap: f32,
    cr_in: f32,
    cr_out: f32,
    x_ic_p: f32,
    u_ic: f32,
    v_ic: f32,
    x_oc_p: f32,
    u_oc: f32,
    v_oc: f32,
) -> f32 {
    let x_p = u * cos_a + v * sin_a;
    if x_p > x_oc_p && (u * v_oc - v * u_oc) < 0.0 {
        return (u - u_oc).hypot(v - v_oc) - cr_out;
    }
    if x_p < x_ic_p && (u * v_ic - v * u_ic) < 0.0 {
        return (u - u_ic).hypot(v - v_ic) - cr_in;
    }
    let d_outer = dist - outer_r;
    let d_inner = inner_r - dist;
    let d_side = v * cos_a - u * sin_a + half_gap;
    d_outer.max(d_inner).max(d_side)
}

pub fn render_radial_menu(pixels: &mut Vec<u8>, size: i32, spec: &RadialOverlaySpec) {
    if size <= 0 || spec.labels.is_empty() {
        pixels.clear();
        return;
    }
    let stride = size as usize;
    pixels.resize(stride * stride * 4, 0);
    pixels.fill(0);

    let pal = theme_palette(&spec.theme);
    let light = is_light_theme(&pal);
    let n = spec.labels.len();
    let step = TAU / (n as f32);
    let half_step = step * 0.5;
    let (sin_a, cos_a) = half_step.sin_cos();

    let cx = size as f32 * 0.5;
    let cy = size as f32 * 0.5;
    let outer_r = f32::from(spec.radius.clamp(90, 240));
    let inner_r = (outer_r * 0.23).clamp(24.0, 40.0);
    let half_gap = (outer_r * 0.016).clamp(1.8, 3.0);
    let cr_out = (outer_r * 0.115).clamp(10.0, 22.0);
    let cr_in_max = ((inner_r * sin_a - half_gap) / (1.0 - sin_a).max(0.15)).max(3.0);
    let cr_in = (outer_r * 0.052).clamp(4.5, 10.0).min(cr_in_max);

    let r_oc = outer_r - cr_out;
    let s_oc = cr_out + half_gap;
    let x_oc_p = (r_oc * r_oc - s_oc * s_oc).max(0.0).sqrt();
    let u_oc = x_oc_p * cos_a + s_oc * sin_a;
    let v_oc = x_oc_p * sin_a - s_oc * cos_a;

    let r_ic = inner_r + cr_in;
    let s_ic = cr_in + half_gap;
    let x_ic_p = (r_ic * r_ic - s_ic * s_ic).max(0.0).sqrt();
    let u_ic = x_ic_p * cos_a + s_ic * sin_a;
    let v_ic = x_ic_p * sin_a - s_ic * cos_a;

    let shadow_spread = 11.0_f32;
    let max_r = outer_r + shadow_spread + 1.0;

    let inactive_base = if light {
        pal.surface
    } else {
        lerp_rgb(pal.surface, pal.ink, 0.16)
    };
    let inactive_outer = if light {
        lerp_rgb(pal.surface, pal.bg, 0.25)
    } else {
        lerp_rgb(inactive_base, pal.ink, 0.06)
    };
    let inactive_border = if light {
        pal.border
    } else {
        lerp_rgb(inactive_base, pal.ink, 0.14)
    };

    let active_inner = if light {
        pal.accent
    } else {
        lerp_rgb(pal.ink, pal.accent, 0.42)
    };
    let active_outer = if light {
        lerp_rgb(pal.accent, pal.ink, 0.18)
    } else {
        lerp_rgb(pal.ink, pal.accent, 0.22)
    };
    let active_border = if light {
        pal.ink
    } else {
        lerp_rgb(pal.ink, pal.accent, 0.10)
    };

    let center_r = (inner_r - 2.0).max(16.0);
    let center_active = spec.active_slot.is_none();

    for y in 0..size {
        let dy = y as f32 + 0.5 - cy;
        for x in 0..size {
            let dx = x as f32 + 0.5 - cx;
            let dist = dx.hypot(dy);
            if dist > max_r {
                continue;
            }

            let theta = dx.atan2(-dy).rem_euclid(TAU);
            let shifted = (theta + half_step).rem_euclid(TAU);
            let sector = ((shifted / step).floor() as usize) % n;
            let local_theta = ((shifted.rem_euclid(step)) - half_step).abs();
            let u = dist * local_theta.cos();
            let v = dist * local_theta.sin();

            let d_petal = petal_sdf(
                u, v, dist, inner_r, outer_r, sin_a, cos_a, half_gap, cr_in, cr_out, x_ic_p, u_ic,
                v_ic, x_oc_p, u_oc, v_oc,
            );

            if d_petal < 0.5 {
                let is_active = spec.active_slot == Some(sector);
                let cov = (0.5 - d_petal).clamp(0.0, 1.0);
                let radial_t = ((dist - inner_r) / (outer_r - inner_r).max(1.0)).clamp(0.0, 1.0);
                let rim_t = ((d_petal + 1.25) / 1.25).clamp(0.0, 1.0);

                let (fill, edge_col, base_alpha) = if is_active {
                    (
                        lerp_rgb(active_inner, active_outer, radial_t),
                        active_border,
                        246.0_f32,
                    )
                } else {
                    (
                        lerp_rgb(inactive_base, inactive_outer, radial_t),
                        inactive_border,
                        232.0_f32,
                    )
                };

                let col = lerp_rgb(fill, edge_col, rim_t * 0.55);
                let a = (base_alpha * cov).round() as u8;
                if a > 0 {
                    let off = (y as usize * stride + x as usize) * 4;
                    pixels[off..off + 4].copy_from_slice(&premultiply(col.0, col.1, col.2, a));
                }
            } else if d_petal < shadow_spread {
                let t = 1.0 - (d_petal / shadow_spread).clamp(0.0, 1.0);
                let shadow_a = (t * t * 66.0).round() as u8;
                if shadow_a > 0 {
                    let off = (y as usize * stride + x as usize) * 4;
                    pixels[off..off + 4].copy_from_slice(&premultiply(0, 0, 0, shadow_a));
                }
            }

            if dist < center_r + 1.5 {
                let cov = ((center_r + 1.5 - dist) / 2.5).clamp(0.0, 1.0);
                let center_col = if center_active {
                    lerp_rgb(pal.bg, pal.accent, 0.14)
                } else {
                    pal.bg
                };
                let center_alpha = if center_active { 222.0 } else { 196.0 };
                let a = (center_alpha * cov).round() as u8;
                if a > 0 {
                    blend_pixel(
                        pixels,
                        stride,
                        x,
                        y,
                        center_col.0,
                        center_col.1,
                        center_col.2,
                        a,
                    );
                }
            }
        }
    }

    // Indicator dot showing current raw vector direction.
    let dz = f32::from(spec.deadzone.max(10));
    let scale = inner_r / dz;
    let mut vx = spec.vector.0 as f32 * scale;
    let mut vy = spec.vector.1 as f32 * scale;
    let vlen = vx.hypot(vy);
    let max_dot_r = outer_r - 10.0;
    if vlen > max_dot_r && vlen > 0.001 {
        vx *= max_dot_r / vlen;
        vy *= max_dot_r / vlen;
    }
    let dot_col = if spec.active_slot.is_some() && !light {
        pal.bg
    } else {
        pal.accent
    };
    draw_disc(
        pixels,
        size,
        cx + vx,
        cy + vy,
        3.8,
        dot_col.0,
        dot_col.1,
        dot_col.2,
        220,
    );

    // Center label.
    if !spec.center_label.trim().is_empty() {
        let col = if center_active { pal.ink } else { pal.muted };
        draw_centered_text(pixels, size, cx, cy, 10.5, col, &spec.center_label, 9);
    }

    // Sector labels.
    let mid_r = inner_r + (outer_r - inner_r) * 0.56;
    let font_px = if n >= 8 { 11.0 } else { 12.0 };
    let max_chars = if n >= 8 { 11 } else { 13 };
    let inactive_text = if light {
        pal.ink
    } else {
        lerp_rgb(pal.muted, pal.ink, 0.72)
    };
    for (idx, label) in spec.labels.iter().enumerate() {
        let angle = (idx as f32) * step;
        let lx = cx + angle.sin() * mid_r;
        let ly = cy - angle.cos() * mid_r;
        let col = if spec.active_slot == Some(idx) {
            pal.bg
        } else {
            inactive_text
        };
        draw_centered_text(pixels, size, lx, ly, font_px, col, label, max_chars);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_disc(
    pixels: &mut [u8],
    size: i32,
    cx: f32,
    cy: f32,
    radius: f32,
    r: u8,
    g: u8,
    b: u8,
    alpha: u8,
) {
    let x0 = ((cx - radius - 1.0).floor() as i32).max(0);
    let y0 = ((cy - radius - 1.0).floor() as i32).max(0);
    let x1 = ((cx + radius + 1.0).ceil() as i32).min(size - 1);
    let y1 = ((cy + radius + 1.0).ceil() as i32).min(size - 1);
    let stride = size as usize;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let d = dx.hypot(dy);
            if d > radius + 0.5 {
                continue;
            }
            let cov = (radius + 0.5 - d).clamp(0.0, 1.0);
            let a = (f32::from(alpha) * cov).round() as u8;
            blend_pixel(pixels, stride, x, y, r, g, b, a);
        }
    }
}

fn truncate_label(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_centered_text(
    pixels: &mut [u8],
    size: i32,
    cx: f32,
    cy: f32,
    font_px: f32,
    color: (u8, u8, u8),
    raw: &str,
    max_chars: usize,
) {
    let text = truncate_label(raw, max_chars);
    if text.is_empty() {
        return;
    }
    let Some(font) = ui_font() else {
        return;
    };
    let glyphs: Vec<_> = text.chars().map(|ch| font.rasterize(ch, font_px)).collect();
    let total_w: f32 = glyphs.iter().map(|(m, _)| m.advance_width).sum();
    let top_rel = glyphs
        .iter()
        .filter(|(m, _)| m.height > 0)
        .map(|(m, _)| -(m.height as i32) - m.ymin)
        .min()
        .unwrap_or(0);
    let bot_rel = glyphs
        .iter()
        .filter(|(m, _)| m.height > 0)
        .map(|(m, _)| -m.ymin)
        .max()
        .unwrap_or(0);
    let text_h = (bot_rel - top_rel).max(0);
    if total_w <= 0.0 || text_h <= 0 {
        return;
    }
    let mut pen_x = (cx - total_w * 0.5).round() as i32;
    let base_y = (cy - text_h as f32 * 0.5).round() as i32 - top_rel;
    let stride = size as usize;
    for (metrics, cov) in glyphs {
        let gx0 = pen_x + metrics.xmin;
        let gy0 = base_y - metrics.height as i32 - metrics.ymin;
        for row in 0..metrics.height {
            let py = gy0 + row as i32;
            if py < 0 || py >= size {
                continue;
            }
            for col in 0..metrics.width {
                let px = gx0 + col as i32;
                if px < 0 || px >= size {
                    continue;
                }
                let a = cov[row * metrics.width + col];
                if a > 0 {
                    blend_pixel(pixels, stride, px, py, color.0, color.1, color.2, a);
                }
            }
        }
        pen_x += metrics.advance_width.round() as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_premultiplied(pixels: &[u8]) {
        for chunk in pixels.chunks_exact(4) {
            let [b, g, r, a] = [chunk[0], chunk[1], chunk[2], chunk[3]];
            assert!(
                b <= a && g <= a && r <= a,
                "premultiplied invariant violated: b={b} g={g} r={r} a={a}"
            );
        }
    }

    #[test]
    fn renders_premultiplied_radial_ring_for_4_6_and_8_slots() {
        for count in [4usize, 6, 8] {
            let labels: Vec<String> = (0..count).map(|i| format!("Slot {i}")).collect();
            let spec = RadialOverlaySpec {
                cursor_x: 500,
                cursor_y: 500,
                radius: 140,
                deadzone: 90,
                labels,
                center_label: "Отмена".into(),
                active_slot: Some(0),
                vector: (0, -110),
                theme: "graphite".into(),
            };
            let size = window_size_for_radius(spec.radius);
            let mut pixels = Vec::new();
            render_radial_menu(&mut pixels, size, &spec);
            assert_eq!(pixels.len(), (size * size * 4) as usize);
            assert_premultiplied(&pixels);
            // Corner pixel (0, 0) is outside ring -> transparent.
            assert_eq!(pixels[3], 0);
            // Center pixel is painted.
            let mid = ((size as usize / 2) * (size as usize) + (size as usize / 2)) * 4;
            assert!(pixels[mid + 3] > 200);
        }
    }
}
