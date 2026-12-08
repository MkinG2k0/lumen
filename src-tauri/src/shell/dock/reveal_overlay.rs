//! Полупрозрачный клик-сквозной оверлей на экране, показывающий место открытия тулбара.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use fontdue::{Font, FontSettings};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, IsWindow,
    MsgWaitForMultipleObjects, PeekMessageW, RegisterClassExW, SetWindowPos, ShowWindow,
    TranslateMessage, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, MSG, PM_REMOVE,
    QS_ALLINPUT, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use super::layout::DockEdge;
use crate::core::models::DockPrefs;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OverlaySpec {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) w: i32,
    pub(crate) h: i32,
    pub(crate) edge: DockEdge,
    pub(crate) scale: f64,
    pub(crate) accent: (u8, u8, u8),
    pub(crate) label: String,
}

enum OverlayCmd {
    Show(OverlaySpec),
    Hide,
    Raise,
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
        .name("lumen-dock-reveal-overlay".into())
        .spawn(move || worker_loop(rx))
        .ok()?;
    *tx_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(tx.clone());
    Some(tx)
}

pub(crate) fn show(spec: OverlaySpec) {
    let Some(tx) = ensure_worker() else {
        return;
    };
    if tx.send(OverlayCmd::Show(spec)).is_ok() {
        wake();
    }
}

pub(crate) fn hide() {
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

pub(crate) fn raise_if_visible() {
    let tx = tx_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if let Some(tx) = tx {
        if tx.send(OverlayCmd::Raise).is_ok() {
            wake();
        }
    }
}

pub(crate) fn shutdown() {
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
    last_spec: Option<OverlaySpec>,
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
            let class_name = w!("LumenDockRevealOverlay");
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

    fn show_spec(&mut self, spec: OverlaySpec) {
        if spec.w <= 0 || spec.h <= 0 {
            self.hide_window();
            return;
        }
        if self.visible && self.last_spec.as_ref() == Some(&spec) {
            return;
        }
        let Some(hwnd) = self.ensure_window() else {
            return;
        };
        render_reveal_zone(&mut self.pixels, &spec);
        if present_overlay(hwnd, &spec, &self.pixels, self.visible) {
            self.visible = true;
            self.last_spec = Some(spec);
        }
    }

    fn raise(&self) {
        if !self.visible {
            return;
        }
        if let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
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
        let mut pending_show: Option<OverlaySpec> = None;
        let mut pending_hide = false;
        let mut pending_raise = false;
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
                    pending_raise = false;
                }
                OverlayCmd::Raise => {
                    pending_raise = true;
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
        } else if pending_raise {
            state.raise();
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

fn present_overlay(hwnd: HWND, spec: &OverlaySpec, pixels: &[u8], was_shown: bool) -> bool {
    let expected = (spec.w as usize) * (spec.h as usize) * 4;
    if spec.w <= 0 || spec.h <= 0 || pixels.len() < expected {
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
                biWidth: spec.w,
                biHeight: -spec.h,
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
        let win_size = SIZE {
            cx: spec.w,
            cy: spec.h,
        };
        let src = POINT { x: 0, y: 0 };
        let dst = POINT {
            x: spec.x,
            y: spec.y,
        };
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
                spec.x,
                spec.y,
                spec.w,
                spec.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        true
    }
}

pub(crate) fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let raw = hex.trim().strip_prefix('#')?;
    if raw.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some((r, g, b))
}

pub(crate) fn resolve_overlay_accent(prefs: &DockPrefs) -> (u8, u8, u8) {
    resolve_overlay_accent_with(prefs, super::win32::system_accent)
}

fn resolve_overlay_accent_with<F: FnOnce() -> String>(
    prefs: &DockPrefs,
    get_sys: F,
) -> (u8, u8, u8) {
    let raw = prefs
        .custom_theme
        .as_ref()
        .and_then(|theme| parse_hex_rgb(&theme.accent))
        .or_else(|| {
            if prefs.accent_system {
                parse_hex_rgb(&get_sys())
            } else {
                None
            }
        })
        .or_else(|| parse_hex_rgb(&prefs.accent))
        .unwrap_or((234, 187, 57));

    let luma = 0.2126 * f32::from(raw.0) + 0.7152 * f32::from(raw.1) + 0.0722 * f32::from(raw.2);
    if luma < 60.0 {
        (
            lerp_u8(raw.0, 234, 0.55),
            lerp_u8(raw.1, 187, 0.55),
            lerp_u8(raw.2, 57, 0.55),
        )
    } else {
        raw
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

#[inline]
fn rounded_box_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = px.abs() - (half_w - radius);
    let qy = py.abs() - (half_h - radius);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - radius
}

#[inline]
fn corner_radius(px: f32, py: f32, edge: DockEdge, inner_r: f32) -> f32 {
    match edge {
        DockEdge::Bottom => {
            if py < 0.0 {
                inner_r
            } else {
                0.0
            }
        }
        DockEdge::Top => {
            if py >= 0.0 {
                inner_r
            } else {
                0.0
            }
        }
        DockEdge::Left => {
            if px >= 0.0 {
                inner_r
            } else {
                0.0
            }
        }
        DockEdge::Right => {
            if px < 0.0 {
                inner_r
            } else {
                0.0
            }
        }
    }
}

pub(crate) fn render_reveal_zone(pixels: &mut Vec<u8>, spec: &OverlaySpec) {
    if spec.w <= 0 || spec.h <= 0 {
        pixels.clear();
        return;
    }
    let w = spec.w;
    let h = spec.h;
    let stride = w as usize;
    pixels.resize(stride * (h as usize) * 4, 0);
    pixels.fill(0);

    let scale = if spec.scale.is_finite() {
        spec.scale.max(0.5) as f32
    } else {
        1.0
    };
    let half_w = w as f32 * 0.5;
    let half_h = h as f32 * 0.5;
    let inner_r = (10.0 * scale).min(half_w).min(half_h).max(0.0);
    let border_max = ((w.min(h) as f32) * 0.35).max(0.5);
    let border_px = (2.0 * scale).min(border_max).max(0.5);

    let accent = spec.accent;
    let fill_base = (accent.0, accent.1, accent.2, 86u8);
    let fill_stripe = (
        lerp_u8(accent.0, 255, 0.28),
        lerp_u8(accent.1, 255, 0.28),
        lerp_u8(accent.2, 255, 0.28),
        124u8,
    );
    let border_col = (
        lerp_u8(accent.0, 255, 0.2),
        lerp_u8(accent.1, 255, 0.2),
        lerp_u8(accent.2, 255, 0.2),
        232u8,
    );

    let period = (12.0 * scale).round().max(6.0) as i32;
    let stripe_w = (3.0 * scale).round().max(1.0) as i32;

    for y in 0..h {
        let py = y as f32 + 0.5 - half_h;
        for x in 0..w {
            let px = x as f32 + 0.5 - half_w;
            let rad = corner_radius(px, py, spec.edge, inner_r);
            let d = rounded_box_sdf(px, py, half_w, half_h, rad);
            if d > 0.5 {
                continue;
            }
            let edge_cov = (0.5 - d).clamp(0.0, 1.0);
            let border_t = (d + border_px + 0.5).clamp(0.0, 1.0);
            let is_stripe = (x + y).rem_euclid(period) < stripe_w;
            let fill = if is_stripe { fill_stripe } else { fill_base };
            let r = lerp_u8(fill.0, border_col.0, border_t);
            let g = lerp_u8(fill.1, border_col.1, border_t);
            let b = lerp_u8(fill.2, border_col.2, border_t);
            let a = (f32::from(lerp_u8(fill.3, border_col.3, border_t)) * edge_cov).round() as u8;
            if a > 0 {
                let off = (y as usize * stride + x as usize) * 4;
                pixels[off..off + 4].copy_from_slice(&premultiply(r, g, b, a));
            }
        }
    }

    draw_label_pill(pixels, w, h, scale, accent, &spec.label);
}

fn draw_label_pill(
    pixels: &mut [u8],
    buf_w: i32,
    buf_h: i32,
    scale: f32,
    accent: (u8, u8, u8),
    label: &str,
) {
    if label.trim().is_empty() {
        return;
    }
    let Some(font) = ui_font() else {
        return;
    };
    let font_px = (12.0 * scale).clamp(10.0, 22.0);
    let glyphs: Vec<_> = label.chars().map(|ch| font.rasterize(ch, font_px)).collect();
    let text_w: i32 = glyphs
        .iter()
        .map(|(m, _)| m.advance_width.round() as i32)
        .sum();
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
    let max_h = (bot_rel - top_rel).max(0);
    if text_w <= 0 || max_h <= 0 {
        return;
    }
    let pad_x = (9.0 * scale).round() as i32;
    let pad_y = (4.0 * scale).round() as i32;
    let pill_w = text_w + pad_x * 2;
    let pill_h = max_h + pad_y * 2;
    if pill_w + 12 > buf_w || pill_h + 6 > buf_h {
        return;
    }

    let px0 = (buf_w - pill_w) / 2;
    let py0 = (buf_h - pill_h) / 2;
    let half_w = pill_w as f32 * 0.5;
    let half_h = pill_h as f32 * 0.5;
    let cx = px0 as f32 + half_w;
    let cy = py0 as f32 + half_h;
    let rad = half_h;
    let stride = buf_w as usize;

    for y in py0..(py0 + pill_h) {
        let py = y as f32 + 0.5 - cy;
        for x in px0..(px0 + pill_w) {
            let px = x as f32 + 0.5 - cx;
            let d = rounded_box_sdf(px, py, half_w, half_h, rad);
            if d > 0.5 {
                continue;
            }
            let cov = (0.5 - d).clamp(0.0, 1.0);
            let border_t = (d + 1.25).clamp(0.0, 1.0);
            let r = lerp_u8(16, accent.0, border_t * 0.75);
            let g = lerp_u8(18, accent.1, border_t * 0.75);
            let b = lerp_u8(24, accent.2, border_t * 0.75);
            let a = (f32::from(lerp_u8(212, 224, border_t)) * cov).round() as u8;
            blend_pixel(pixels, stride, x, y, r, g, b, a);
        }
    }

    let mut pen_x = px0 + pad_x;
    let base_y = py0 + pad_y - top_rel;
    for (metrics, cov) in glyphs {
        let gx0 = pen_x + metrics.xmin;
        let gy0 = base_y - metrics.height as i32 - metrics.ymin;
        for row in 0..metrics.height {
            let py = gy0 + row as i32;
            if py < 0 || py >= buf_h {
                continue;
            }
            for col in 0..metrics.width {
                let px = gx0 + col as i32;
                if px < 0 || px >= buf_w {
                    continue;
                }
                let a = cov[row * metrics.width + col];
                if a > 0 {
                    blend_pixel(pixels, stride, px, py, 245, 247, 250, a);
                }
            }
        }
        pen_x += metrics.advance_width.round() as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::{render_reveal_zone, resolve_overlay_accent_with, OverlaySpec};
    use crate::core::models::{DockPrefs, DockThemeColors};
    use crate::shell::dock::layout::DockEdge;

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
    fn renders_premultiplied_shaded_region_with_flat_screen_edge_and_rounded_inner_corners() {
        let spec = OverlaySpec {
            x: 600,
            y: 1040,
            w: 360,
            h: 40,
            edge: DockEdge::Bottom,
            scale: 1.0,
            accent: (234, 187, 57),
            label: "100% · 40 px".into(),
        };
        let mut pixels = Vec::new();
        render_reveal_zone(&mut pixels, &spec);
        assert_eq!(pixels.len(), (spec.w * spec.h * 4) as usize);
        assert_premultiplied(&pixels);

        // Top-left pixel (0, 0) is outside the 10px rounded inner corner -> transparent.
        assert_eq!(pixels[3], 0);
        // Bottom-left corner (0, h-1) touches the screen edge (radius 0) -> painted border.
        let bl = ((spec.h as usize - 1) * spec.w as usize) * 4;
        assert!(pixels[bl + 3] >= 180);

        // Interior pixel near top-left quarter is shaded translucent.
        let interior = (12 * spec.w as usize + 30) * 4;
        assert!((40..=200).contains(&pixels[interior + 3]));

        // Top-center border pixel is bright and opaque-ish.
        let top_border = (spec.w as usize / 2) * 4;
        assert!(pixels[top_border + 3] >= 180);
    }

    #[test]
    fn handles_tiny_and_vertical_rects_without_panicking() {
        let mut pixels = Vec::new();
        for (w, h, edge) in [
            (1, 1, DockEdge::Bottom),
            (40, 8, DockEdge::Top),
            (200, 10, DockEdge::Bottom),
            (28, 320, DockEdge::Left),
            (28, 320, DockEdge::Right),
        ] {
            render_reveal_zone(
                &mut pixels,
                &OverlaySpec {
                    x: 0,
                    y: 0,
                    w,
                    h,
                    edge,
                    scale: 1.5,
                    accent: (100, 180, 255),
                    label: "100% · 28 px".into(),
                },
            );
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            assert_premultiplied(&pixels);
        }
    }

    #[test]
    fn accent_resolver_prefers_custom_theme_and_lifts_near_black() {
        let custom = DockPrefs {
            custom_theme: Some(DockThemeColors {
                bg: "#101012".into(),
                ink: "#ffffff".into(),
                surface: "#202024".into(),
                accent: "#3366aa".into(),
            }),
            accent_system: true,
            accent: "#EABB39".into(),
            ..DockPrefs::default()
        };
        assert_eq!(
            resolve_overlay_accent_with(&custom, || "#111111".into()),
            (51, 102, 170)
        );

        let dark_sys = DockPrefs {
            custom_theme: None,
            accent_system: true,
            ..DockPrefs::default()
        };
        let lifted = resolve_overlay_accent_with(&dark_sys, || "#050505".into());
        assert!(lifted.0 > 100 && lifted.1 > 90);
    }
}
