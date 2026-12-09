use std::cell::RefCell;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmFlush, DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, FillRect, GdiAlphaBlend, GetDC,
    GetStockObject, InvalidateRect, Rectangle, ReleaseDC, SelectObject, SetBrushOrgEx,
    SetStretchBltMode, StretchBlt, UpdateWindow, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, COLORONCOLOR, DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC, NULL_BRUSH,
    PAINTSTRUCT, PS_SOLID, SRCCOPY,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, DrawIconEx,
    GetClassLongPtrW, GetClassNameW, GetClientRect, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsWindow, MsgWaitForMultipleObjects, PeekMessageW, RegisterClassExW,
    SendMessageTimeoutW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, DI_NORMAL, GCLP_HICON, GCLP_HICONSM, GWL_EXSTYLE,
    HICON, HWND_TOPMOST, LWA_ALPHA, MSG, PM_REMOVE, PW_RENDERFULLCONTENT, QS_ALLINPUT,
    SMTO_ABORTIFHUNG, SMTO_BLOCK, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, WM_ERASEBKGND, WM_GETICON,
    WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use super::layout::{ease, lerp_rect, RectI};
use crate::core::models::ZonesPrefs;
use crate::shell::dock::win32::process_path;

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, hdc: HDC, flags: u32) -> i32;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FrameInsets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl FrameInsets {
    pub fn to_raw(self, visible: RectI) -> RectI {
        RectI {
            x: visible.x.saturating_sub(self.left),
            y: visible.y.saturating_sub(self.top),
            w: (visible.w + self.left + self.right).max(1),
            h: (visible.h + self.top + self.bottom).max(1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GhostStyle {
    Blur,
    Glass,
    Crop,
    Stretch,
}

impl GhostStyle {
    fn from_str(raw: &str) -> Self {
        match raw {
            "glass" => Self::Glass,
            "crop" => Self::Crop,
            "stretch" => Self::Stretch,
            _ => Self::Blur,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MoveRequest {
    pub hwnd: isize,
    pub from_visible: RectI,
    pub to_visible: RectI,
    pub insets: FrameInsets,
    pub was_zoomed: bool,
    pub target_zone: usize,
    pub prefs: ZonesPrefs,
}

#[derive(Debug, Clone)]
pub struct ToastRequest {
    pub hwnd: isize,
    pub target_visible: RectI,
    pub demote: Option<(isize, isize)>,
    pub dir: i32,
    pub prefs: ZonesPrefs,
}

enum PendingJob {
    Move(MoveRequest),
    Toast(ToastRequest),
}

enum Cmd {
    Move(MoveRequest),
    Toast(ToastRequest),
    Shutdown(Sender<()>),
}

struct BlurPyramid {
    soft: (HBITMAP, i32, i32),
    mid: (HBITMAP, i32, i32),
    deep: (HBITMAP, i32, i32),
}

impl BlurPyramid {
    fn free(self) {
        unsafe {
            let _ = DeleteObject(self.soft.0.into());
            let _ = DeleteObject(self.mid.0.into());
            let _ = DeleteObject(self.deep.0.into());
        }
    }
}

struct PaintData {
    raw_bmp: HBITMAP,
    raw_w: i32,
    raw_h: i32,
    from_pyramid: Option<BlurPyramid>,
    to_pyramid: Option<BlurPyramid>,
    glass_bmp: Option<(HBITMAP, i32, i32)>,
    edge_color: u32,
    icon: Option<(HICON, bool)>,
    style: GhostStyle,
    blur_level: f64,
    to_mix: f64,
}

impl PaintData {
    fn free_resources(self) {
        unsafe {
            let _ = DeleteObject(self.raw_bmp.into());
            if let Some(pyr) = self.from_pyramid {
                pyr.free();
            }
            if let Some(pyr) = self.to_pyramid {
                pyr.free();
            }
            if let Some((bmp, _, _)) = self.glass_bmp {
                let _ = DeleteObject(bmp.into());
            }
            if let Some((hicon, owned)) = self.icon {
                if owned && !hicon.0.is_null() {
                    let _ = DestroyIcon(hicon);
                }
            }
        }
    }
}

thread_local! {
    static PAINT_DATA: RefCell<Option<PaintData>> = const { RefCell::new(None) };
}

static ACTIVE_STATE: OnceLock<Mutex<Option<(isize, usize)>>> = OnceLock::new();
static TX: OnceLock<Mutex<Option<Sender<Cmd>>>> = OnceLock::new();
static WAKE: OnceLock<isize> = OnceLock::new();
static START_GATE: Mutex<()> = Mutex::new(());

fn active_slot() -> &'static Mutex<Option<(isize, usize)>> {
    ACTIVE_STATE.get_or_init(|| Mutex::new(None))
}

fn set_active_zone(hwnd: isize, zone: usize) {
    *active_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some((hwnd, zone));
}

fn clear_active_zone() {
    *active_slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn active_zone_for(hwnd: isize) -> Option<usize> {
    active_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .and_then(|(active_hwnd, zone)| (active_hwnd == hwnd).then_some(zone))
}

fn tx_slot() -> &'static Mutex<Option<Sender<Cmd>>> {
    TX.get_or_init(|| Mutex::new(None))
}

fn wake() {
    if let Some(&raw) = WAKE.get() {
        unsafe {
            let _ = SetEvent(HANDLE(raw as *mut std::ffi::c_void));
        }
    }
}

fn ensure_worker() -> Result<Sender<Cmd>, String> {
    let _guard = START_GATE.lock().unwrap_or_else(|e| e.into_inner());
    {
        let guard = tx_slot().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = guard.as_ref() {
            return Ok(tx.clone());
        }
    }
    if WAKE.get().is_none() {
        let ev = unsafe {
            CreateEventW(None, false, false, PCWSTR::null())
                .map_err(|err| format!("Событие анимации зон: {err}"))?
        };
        let _ = WAKE.set(ev.0 as isize);
    }
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("lumen-zones-ghost".into())
        .spawn(move || worker_loop(rx))
        .map_err(|err| format!("Поток анимации зон не запустился: {err}"))?;
    *tx_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(tx.clone());
    Ok(tx)
}

pub fn animate(req: MoveRequest) -> Result<(), String> {
    let tx = ensure_worker()?;
    set_active_zone(req.hwnd, req.target_zone);
    if tx.send(Cmd::Move(req)).is_err() {
        clear_active_zone();
        return Err("Поток анимации зон остановился".into());
    }
    wake();
    Ok(())
}

pub fn animate_toast(req: ToastRequest) -> Result<(), String> {
    let tx = ensure_worker()?;
    if tx.send(Cmd::Toast(req)).is_err() {
        return Err("Поток анимации зон остановился".into());
    }
    wake();
    Ok(())
}

pub fn shutdown() {
    let tx = {
        let guard = tx_slot().lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };
    let Some(tx) = tx else {
        return;
    };
    let (ack_tx, ack_rx) = mpsc::channel();
    if tx.send(Cmd::Shutdown(ack_tx)).is_err() {
        return;
    }
    wake();
    let _ = ack_rx.recv_timeout(Duration::from_millis(500));
    *tx_slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
}

struct Engine {
    ghost_hwnd: Option<HWND>,
    class_ready: bool,
    cloaked: Option<(HWND, isize)>,
}

impl Engine {
    fn new() -> Self {
        Self {
            ghost_hwnd: None,
            class_ready: false,
            cloaked: None,
        }
    }

    fn ensure_ghost_window(&mut self) -> Result<HWND, String> {
        if let Some(hwnd) = self.ghost_hwnd {
            if unsafe { IsWindow(Some(hwnd)).as_bool() } {
                return Ok(hwnd);
            }
            self.ghost_hwnd = None;
        }
        unsafe {
            let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
            let class_name = w!("LumenZonesGhost");
            if !self.class_ready {
                let _ = RegisterClassExW(&WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: instance.into(),
                    lpszClassName: class_name,
                    ..Default::default()
                });
                self.class_ready = true;
            }
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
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
            .map_err(|e| format!("Окно призрака зон не создалось: {e}"))?;
            set_ghost_corners(hwnd, false);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            self.ghost_hwnd = Some(hwnd);
            Ok(hwnd)
        }
    }

    fn hide_ghost(&mut self) {
        if let Some(hwnd) = self.ghost_hwnd {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        clear_paint_data();
    }

    fn uncloak_current(&mut self) {
        if let Some((hwnd, orig_ex)) = self.cloaked.take() {
            uncloak_target(hwnd, orig_ex);
        }
    }

    fn cleanup(&mut self) {
        self.uncloak_current();
        self.hide_ghost();
        clear_active_zone();
    }

    fn destroy(&mut self) {
        self.cleanup();
        if let Some(hwnd) = self.ghost_hwnd.take() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

unsafe fn set_ghost_corners(hwnd: HWND, seamless: bool) {
    let corner = if seamless {
        DWMWCP_DONOTROUND.0 as i32
    } else {
        DWMWCP_ROUND.0 as i32
    };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &corner as *const _ as *const _,
        std::mem::size_of_val(&corner) as u32,
    );
}

fn clear_paint_data() {
    PAINT_DATA.with(|cell| {
        if let Some(prev) = cell.borrow_mut().take() {
            prev.free_resources();
        }
    });
}

fn set_paint_data(data: PaintData) {
    PAINT_DATA.with(|cell| {
        if let Some(prev) = cell.borrow_mut().replace(data) {
            prev.free_resources();
        }
    });
}

fn update_paint_blur(blur_level: f64, to_mix: f64, style: Option<GhostStyle>) {
    PAINT_DATA.with(|cell| {
        if let Some(data) = cell.borrow_mut().as_mut() {
            data.blur_level = blur_level.clamp(0.0, 1.0);
            data.to_mix = to_mix.clamp(0.0, 1.0);
            if let Some(next_style) = style {
                data.style = next_style;
            }
        }
    });
}

fn set_paint_to_pyramid(pyr: Option<BlurPyramid>) {
    PAINT_DATA.with(|cell| {
        if let Some(data) = cell.borrow_mut().as_mut() {
            if let Some(prev) = data.to_pyramid.take() {
                prev.free();
            }
            data.to_pyramid = pyr;
        } else if let Some(pyr) = pyr {
            pyr.free();
        }
    });
}

fn smoothstep(t: f64) -> f64 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    t * t * (3.0 - 2.0 * t)
}

fn is_non_blank_bgra(buf: &[u8]) -> bool {
    for px in buf.chunks_exact(4).step_by(7) {
        if u16::from(px[0]) + u16::from(px[1]) + u16::from(px[2]) > 8 {
            return true;
        }
    }
    false
}

fn box_blur_bgra(buf: &mut [u8], w: usize, h: usize, radius: usize, passes: usize) {
    if w == 0 || h == 0 || radius == 0 || passes == 0 || buf.len() < w * h * 4 {
        return;
    }
    let mut scratch = vec![0u8; w * h * 4];
    for _ in 0..passes {
        for y in 0..h {
            let row = y * w * 4;
            for x in 0..w {
                let x0 = x.saturating_sub(radius);
                let x1 = (x + radius).min(w - 1);
                let count = (x1 - x0 + 1) as u32;
                let (mut sb, mut sg, mut sr) = (0u32, 0u32, 0u32);
                for sx in x0..=x1 {
                    let i = row + sx * 4;
                    sb += u32::from(buf[i]);
                    sg += u32::from(buf[i + 1]);
                    sr += u32::from(buf[i + 2]);
                }
                let dst = row + x * 4;
                scratch[dst] = (sb / count) as u8;
                scratch[dst + 1] = (sg / count) as u8;
                scratch[dst + 2] = (sr / count) as u8;
                scratch[dst + 3] = 255;
            }
        }
        for x in 0..w {
            for y in 0..h {
                let y0 = y.saturating_sub(radius);
                let y1 = (y + radius).min(h - 1);
                let count = (y1 - y0 + 1) as u32;
                let (mut sb, mut sg, mut sr) = (0u32, 0u32, 0u32);
                for sy in y0..=y1 {
                    let i = (sy * w + x) * 4;
                    sb += u32::from(scratch[i]);
                    sg += u32::from(scratch[i + 1]);
                    sr += u32::from(scratch[i + 2]);
                }
                let dst = (y * w + x) * 4;
                buf[dst] = (sb / count) as u8;
                buf[dst + 1] = (sg / count) as u8;
                buf[dst + 2] = (sr / count) as u8;
                buf[dst + 3] = 255;
            }
        }
    }
}

fn tint_bgra(buf: &mut [u8], factor: f32) {
    let factor = factor.clamp(0.0, 1.0);
    for px in buf.chunks_exact_mut(4) {
        px[0] = (f32::from(px[0]) * factor).round() as u8;
        px[1] = (f32::from(px[1]) * factor).round() as u8;
        px[2] = (f32::from(px[2]) * factor).round() as u8;
    }
}

fn sample_edge_color(buf: &[u8], w: usize, h: usize) -> u32 {
    if w == 0 || h == 0 || buf.len() < w * h * 4 {
        return 0x001E1E1E;
    }
    let mut sb = 0u64;
    let mut sg = 0u64;
    let mut sr = 0u64;
    let mut count = 0u64;
    let rx = w - 1;
    for y in 0..h {
        let i = (y * w + rx) * 4;
        sb += u64::from(buf[i]);
        sg += u64::from(buf[i + 1]);
        sr += u64::from(buf[i + 2]);
        count += 1;
    }
    let by = h - 1;
    for x in 0..w.saturating_sub(1) {
        let i = (by * w + x) * 4;
        sb += u64::from(buf[i]);
        sg += u64::from(buf[i + 1]);
        sr += u64::from(buf[i + 2]);
        count += 1;
    }
    if count == 0 {
        return 0x001E1E1E;
    }
    let r = (sr / count) as u32;
    let g = (sg / count) as u32;
    let b = (sb / count) as u32;
    r | (g << 8) | (b << 16)
}

#[allow(clippy::too_many_arguments)]
unsafe fn downscale_and_process(
    src_bmp: HBITMAP,
    src_x: i32,
    src_y: i32,
    src_w: i32,
    src_h: i32,
    dst_w: i32,
    dst_h: i32,
    blur_radius: usize,
    blur_passes: usize,
    darken: Option<f32>,
) -> Option<(HBITMAP, i32, i32, u32, bool)> {
    let hdc_screen = GetDC(None);
    if hdc_screen.0.is_null() {
        return None;
    }
    let hdc_src = CreateCompatibleDC(Some(hdc_screen));
    let hdc_dst = CreateCompatibleDC(Some(hdc_screen));
    if hdc_src.0.is_null() || hdc_dst.0.is_null() {
        if !hdc_src.0.is_null() {
            let _ = DeleteDC(hdc_src);
        }
        if !hdc_dst.0.is_null() {
            let _ = DeleteDC(hdc_dst);
        }
        let _ = ReleaseDC(None, hdc_screen);
        return None;
    }

    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: dst_w,
            biHeight: -dst_h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0 as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let Ok(dib) = CreateDIBSection(Some(hdc_dst), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteDC(hdc_src);
        let _ = DeleteDC(hdc_dst);
        let _ = ReleaseDC(None, hdc_screen);
        return None;
    };

    let old_src = SelectObject(hdc_src, src_bmp.into());
    let old_dst = SelectObject(hdc_dst, dib.into());
    let _ = SetStretchBltMode(hdc_dst, HALFTONE);
    let _ = SetBrushOrgEx(hdc_dst, 0, 0, None);
    let ok = StretchBlt(
        hdc_dst,
        0,
        0,
        dst_w,
        dst_h,
        Some(hdc_src),
        src_x,
        src_y,
        src_w,
        src_h,
        SRCCOPY,
    );
    let _ = SelectObject(hdc_src, old_src);
    let _ = SelectObject(hdc_dst, old_dst);
    let _ = DeleteDC(hdc_src);
    let _ = DeleteDC(hdc_dst);
    let _ = ReleaseDC(None, hdc_screen);

    if !ok.as_bool() || bits.is_null() {
        let _ = DeleteObject(dib.into());
        return None;
    }

    let w_us = dst_w as usize;
    let h_us = dst_h as usize;
    let slice = std::slice::from_raw_parts_mut(bits as *mut u8, w_us * h_us * 4);
    let non_blank = is_non_blank_bgra(slice);
    let edge = sample_edge_color(slice, w_us, h_us);
    if blur_radius > 0 && blur_passes > 0 {
        box_blur_bgra(slice, w_us, h_us, blur_radius, blur_passes);
    }
    if let Some(factor) = darken {
        tint_bgra(slice, factor);
    }
    Some((dib, dst_w, dst_h, edge, non_blank))
}

unsafe fn build_blur_pyramid(
    src_bmp: HBITMAP,
    src_x: i32,
    src_y: i32,
    src_w: i32,
    src_h: i32,
) -> Option<(BlurPyramid, u32, bool)> {
    let sw = (src_w / 3).clamp(64, 320);
    let sh = (src_h / 3).clamp(64, 320);
    let mw = (src_w / 6).clamp(40, 200);
    let mh = (src_h / 6).clamp(40, 200);
    let dw = (src_w / 12).clamp(24, 110);
    let dh = (src_h / 12).clamp(24, 110);

    let (sbmp, _, _, edge, non_blank) =
        downscale_and_process(src_bmp, src_x, src_y, src_w, src_h, sw, sh, 1, 1, None)?;
    let Some((mbmp, _, _, _, _)) =
        downscale_and_process(src_bmp, src_x, src_y, src_w, src_h, mw, mh, 2, 2, None)
    else {
        let _ = DeleteObject(sbmp.into());
        return None;
    };
    let Some((dbmp, _, _, _, _)) =
        downscale_and_process(src_bmp, src_x, src_y, src_w, src_h, dw, dh, 3, 2, None)
    else {
        let _ = DeleteObject(sbmp.into());
        let _ = DeleteObject(mbmp.into());
        return None;
    };

    Some((
        BlurPyramid {
            soft: (sbmp, sw, sh),
            mid: (mbmp, mw, mh),
            deep: (dbmp, dw, dh),
        },
        edge,
        non_blank,
    ))
}

unsafe fn capture_target_raw_print(target: HWND) -> Option<(HBITMAP, i32, i32)> {
    let mut rect = RECT::default();
    if GetWindowRect(target, &mut rect).is_err() {
        return None;
    }
    let raw_w = rect.right - rect.left;
    let raw_h = rect.bottom - rect.top;
    if raw_w <= 1 || raw_h <= 1 {
        return None;
    }

    let hdc_screen = GetDC(None);
    if hdc_screen.0.is_null() {
        return None;
    }
    let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
    let bmp = CreateCompatibleBitmap(hdc_screen, raw_w, raw_h);
    let _ = ReleaseDC(None, hdc_screen);
    if hdc_mem.0.is_null() || bmp.0.is_null() {
        if !bmp.0.is_null() {
            let _ = DeleteObject(bmp.into());
        }
        if !hdc_mem.0.is_null() {
            let _ = DeleteDC(hdc_mem);
        }
        return None;
    }

    let old = SelectObject(hdc_mem, bmp.into());
    let ok = PrintWindow(target, hdc_mem, PW_RENDERFULLCONTENT);
    let _ = SelectObject(hdc_mem, old);
    let _ = DeleteDC(hdc_mem);

    if ok == 0 {
        let _ = DeleteObject(bmp.into());
        return None;
    }
    Some((bmp, raw_w, raw_h))
}

unsafe fn capture_target_pyramid(
    target: HWND,
    vis_w: i32,
    vis_h: i32,
    insets: FrameInsets,
) -> Option<BlurPyramid> {
    let (bmp, raw_w, raw_h) = capture_target_raw_print(target)?;

    let sx = insets.left.clamp(0, raw_w - 1);
    let sy = insets.top.clamp(0, raw_h - 1);
    let cw = vis_w.min(raw_w - sx).max(1);
    let ch = vis_h.min(raw_h - sy).max(1);

    let res = build_blur_pyramid(bmp, sx, sy, cw, ch);
    let _ = DeleteObject(bmp.into());
    let (pyr, _, non_blank) = res?;
    if !non_blank {
        pyr.free();
        return None;
    }
    Some(pyr)
}

unsafe fn capture_window_cropped_bitmap(target: HWND) -> Option<(HBITMAP, i32, i32)> {
    let (_, vis, insets) = measure_window_bounds(target)?;
    let (bmp, raw_w, raw_h) = capture_target_raw_print(target)?;
    let sx = insets.left.clamp(0, raw_w - 1);
    let sy = insets.top.clamp(0, raw_h - 1);
    let cw = vis.w.min(raw_w - sx).max(1);
    let ch = vis.h.min(raw_h - sy).max(1);
    let res = downscale_and_process(bmp, sx, sy, cw, ch, cw, ch, 0, 0, None);
    let _ = DeleteObject(bmp.into());
    let (dib, dw, dh, _, non_blank) = res?;
    if !non_blank {
        let _ = DeleteObject(dib.into());
        return None;
    }
    Some((dib, dw, dh))
}

unsafe fn resolve_large_icon(target: HWND) -> Option<(HICON, bool)> {
    for kind in [1usize, 2, 0] {
        let mut res = 0usize;
        let code = SendMessageTimeoutW(
            target,
            WM_GETICON,
            WPARAM(kind),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            35,
            Some(&mut res),
        );
        if code != LRESULT(0) && res != 0 {
            return Some((HICON(res as *mut _), false));
        }
    }
    for index in [GCLP_HICON, GCLP_HICONSM] {
        let bits = GetClassLongPtrW(target, index);
        if bits != 0 {
            return Some((HICON(bits as *mut _), false));
        }
    }
    let mut pid = 0u32;
    let _ = GetWindowThreadProcessId(target, Some(&mut pid));
    if pid != 0 {
        if let Some(path) = process_path(pid) {
            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let mut info = SHFILEINFOW::default();
            let got = SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if got != 0 && !info.hIcon.0.is_null() {
                return Some((info.hIcon, true));
            }
        }
    }
    None
}

unsafe fn stretch_bmp(hdc: HDC, mem_src: HDC, bmp: HBITMAP, bw: i32, bh: i32, dst_w: i32, dst_h: i32) {
    let old = SelectObject(mem_src, bmp.into());
    let _ = SetStretchBltMode(hdc, HALFTONE);
    let _ = SetBrushOrgEx(hdc, 0, 0, None);
    let _ = StretchBlt(hdc, 0, 0, dst_w, dst_h, Some(mem_src), 0, 0, bw, bh, SRCCOPY);
    let _ = SelectObject(mem_src, old);
}

unsafe fn blend_stretch_bmp(
    hdc: HDC,
    mem_src: HDC,
    bmp: HBITMAP,
    bw: i32,
    bh: i32,
    dst_w: i32,
    dst_h: i32,
    alpha: u8,
) {
    if alpha == 0 {
        return;
    }
    if alpha == 255 {
        stretch_bmp(hdc, mem_src, bmp, bw, bh, dst_w, dst_h);
        return;
    }
    let old = SelectObject(mem_src, bmp.into());
    let _ = SetStretchBltMode(hdc, HALFTONE);
    let _ = SetBrushOrgEx(hdc, 0, 0, None);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: 0,
    };
    let _ = GdiAlphaBlend(hdc, 0, 0, dst_w, dst_h, mem_src, 0, 0, bw, bh, blend);
    let _ = SelectObject(mem_src, old);
}

unsafe fn paint_pyramid_at_level(
    hdc: HDC,
    mem_src: HDC,
    dst_w: i32,
    dst_h: i32,
    raw_opt: Option<(HBITMAP, i32, i32)>,
    pyr: &BlurPyramid,
    level: f64,
) {
    let level = level.clamp(0.0, 1.0);
    if level <= 0.001 {
        if let Some((raw_bmp, rw, rh)) = raw_opt {
            let cw = rw.min(dst_w).max(1);
            let ch = rh.min(dst_h).max(1);
            let old = SelectObject(mem_src, raw_bmp.into());
            let _ = BitBlt(hdc, 0, 0, cw, ch, Some(mem_src), 0, 0, SRCCOPY);
            let _ = SelectObject(mem_src, old);
            return;
        }
    }

    if level <= 1.0 / 3.0 {
        stretch_bmp(hdc, mem_src, pyr.soft.0, pyr.soft.1, pyr.soft.2, dst_w, dst_h);
        if let Some((raw_bmp, rw, rh)) = raw_opt {
            let u = smoothstep(level * 3.0);
            let sharp_alpha = ((1.0 - u) * 255.0).round().clamp(0.0, 255.0) as u8;
            if sharp_alpha > 0 {
                let cw = rw.min(dst_w).max(1);
                let ch = rh.min(dst_h).max(1);
                let old = SelectObject(mem_src, raw_bmp.into());
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: sharp_alpha,
                    AlphaFormat: 0,
                };
                let _ = GdiAlphaBlend(hdc, 0, 0, cw, ch, mem_src, 0, 0, cw, ch, blend);
                let _ = SelectObject(mem_src, old);
            }
        }
    } else if level <= 2.0 / 3.0 {
        let u = smoothstep((level - 1.0 / 3.0) * 3.0);
        let alpha = (u * 255.0).round().clamp(0.0, 255.0) as u8;
        stretch_bmp(hdc, mem_src, pyr.soft.0, pyr.soft.1, pyr.soft.2, dst_w, dst_h);
        blend_stretch_bmp(hdc, mem_src, pyr.mid.0, pyr.mid.1, pyr.mid.2, dst_w, dst_h, alpha);
    } else {
        let u = smoothstep((level - 2.0 / 3.0) * 3.0);
        let alpha = (u * 255.0).round().clamp(0.0, 255.0) as u8;
        stretch_bmp(hdc, mem_src, pyr.mid.0, pyr.mid.1, pyr.mid.2, dst_w, dst_h);
        blend_stretch_bmp(hdc, mem_src, pyr.deep.0, pyr.deep.1, pyr.deep.2, dst_w, dst_h, alpha);
    }
}

unsafe fn paint_ghost(hdc: HDC, dst_w: i32, dst_h: i32, data: &PaintData) {
    let mem_src = CreateCompatibleDC(Some(hdc));
    if mem_src.0.is_null() {
        return;
    }

    match data.style {
        GhostStyle::Stretch => {
            let old = SelectObject(mem_src, data.raw_bmp.into());
            let _ = SetStretchBltMode(hdc, COLORONCOLOR);
            let _ = StretchBlt(
                hdc,
                0,
                0,
                dst_w,
                dst_h,
                Some(mem_src),
                0,
                0,
                data.raw_w,
                data.raw_h,
                SRCCOPY,
            );
            let _ = SelectObject(mem_src, old);
        }
        GhostStyle::Crop => {
            let brush = CreateSolidBrush(COLORREF(data.edge_color));
            let fill = RECT {
                left: 0,
                top: 0,
                right: dst_w,
                bottom: dst_h,
            };
            let _ = FillRect(hdc, &fill, brush);
            let _ = DeleteObject(brush.into());

            let copy_w = data.raw_w.min(dst_w).max(1);
            let copy_h = data.raw_h.min(dst_h).max(1);
            let old = SelectObject(mem_src, data.raw_bmp.into());
            let _ = BitBlt(hdc, 0, 0, copy_w, copy_h, Some(mem_src), 0, 0, SRCCOPY);
            let _ = SelectObject(mem_src, old);
        }
        GhostStyle::Blur => {
            if let (Some(to_pyr), true) = (data.to_pyramid.as_ref(), data.to_mix >= 0.99) {
                paint_pyramid_at_level(
                    hdc,
                    mem_src,
                    dst_w,
                    dst_h,
                    None,
                    to_pyr,
                    data.blur_level.max(1.0 / 3.0),
                );
            } else if let (Some(to_pyr), Some(from_pyr), true) = (
                data.to_pyramid.as_ref(),
                data.from_pyramid.as_ref(),
                data.to_mix > 0.01,
            ) {
                paint_pyramid_at_level(
                    hdc,
                    mem_src,
                    dst_w,
                    dst_h,
                    Some((data.raw_bmp, data.raw_w, data.raw_h)),
                    from_pyr,
                    data.blur_level,
                );
                let tmp_dc = CreateCompatibleDC(Some(hdc));
                let tmp_bmp = CreateCompatibleBitmap(hdc, dst_w, dst_h);
                if !tmp_dc.0.is_null() && !tmp_bmp.0.is_null() {
                    let old_tmp = SelectObject(tmp_dc, tmp_bmp.into());
                    paint_pyramid_at_level(
                        tmp_dc,
                        mem_src,
                        dst_w,
                        dst_h,
                        None,
                        to_pyr,
                        data.blur_level.max(1.0 / 3.0),
                    );
                    let mix_alpha = (smoothstep(data.to_mix) * 255.0).round().clamp(0.0, 255.0) as u8;
                    if mix_alpha > 0 {
                        let blend = BLENDFUNCTION {
                            BlendOp: AC_SRC_OVER as u8,
                            BlendFlags: 0,
                            SourceConstantAlpha: mix_alpha,
                            AlphaFormat: 0,
                        };
                        let _ = GdiAlphaBlend(
                            hdc,
                            0,
                            0,
                            dst_w,
                            dst_h,
                            tmp_dc,
                            0,
                            0,
                            dst_w,
                            dst_h,
                            blend,
                        );
                    }
                    let _ = SelectObject(tmp_dc, old_tmp);
                }
                if !tmp_bmp.0.is_null() {
                    let _ = DeleteObject(tmp_bmp.into());
                }
                if !tmp_dc.0.is_null() {
                    let _ = DeleteDC(tmp_dc);
                }
            } else if let Some(from_pyr) = data.from_pyramid.as_ref() {
                paint_pyramid_at_level(
                    hdc,
                    mem_src,
                    dst_w,
                    dst_h,
                    Some((data.raw_bmp, data.raw_w, data.raw_h)),
                    from_pyr,
                    data.blur_level,
                );
            } else {
                let old = SelectObject(mem_src, data.raw_bmp.into());
                let _ = SetStretchBltMode(hdc, COLORONCOLOR);
                let _ = StretchBlt(
                    hdc,
                    0,
                    0,
                    dst_w,
                    dst_h,
                    Some(mem_src),
                    0,
                    0,
                    data.raw_w,
                    data.raw_h,
                    SRCCOPY,
                );
                let _ = SelectObject(mem_src, old);
            }
        }
        GhostStyle::Glass => {
            if let Some((glass_bmp, bw, bh)) = data.glass_bmp {
                stretch_bmp(hdc, mem_src, glass_bmp, bw, bh, dst_w, dst_h);
            } else {
                let brush = CreateSolidBrush(COLORREF(data.edge_color));
                let fill = RECT {
                    left: 0,
                    top: 0,
                    right: dst_w,
                    bottom: dst_h,
                };
                let _ = FillRect(hdc, &fill, brush);
                let _ = DeleteObject(brush.into());
            }

            let pen = CreatePen(PS_SOLID, 1, COLORREF(0x004A4A4A));
            let old_pen = SelectObject(hdc, pen.into());
            let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            let _ = Rectangle(hdc, 0, 0, dst_w, dst_h);
            let _ = SelectObject(hdc, old_brush);
            let _ = SelectObject(hdc, old_pen);
            let _ = DeleteObject(pen.into());

            if let Some((hicon, _)) = data.icon {
                let sz = (dst_w.min(dst_h) / 6).clamp(40, 72);
                let ix = (dst_w - sz) / 2;
                let iy = (dst_h - sz) / 2;
                let _ = DrawIconEx(hdc, ix, iy, hicon, sz, sz, 0, None, DI_NORMAL);
            }

            if data.blur_level < 0.99 {
                let sharp_alpha = ((1.0 - data.blur_level) * 255.0).round().clamp(0.0, 255.0) as u8;
                if sharp_alpha > 0 {
                    let cw = data.raw_w.min(dst_w).max(1);
                    let ch = data.raw_h.min(dst_h).max(1);
                    let old = SelectObject(mem_src, data.raw_bmp.into());
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: sharp_alpha,
                        AlphaFormat: 0,
                    };
                    let _ = GdiAlphaBlend(hdc, 0, 0, cw, ch, mem_src, 0, 0, cw, ch, blend);
                    let _ = SelectObject(mem_src, old);
                }
            }
        }
    }

    let _ = DeleteDC(mem_src);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let mut client = RECT::default();
            let _ = unsafe { GetClientRect(hwnd, &mut client) };
            let dst_w = (client.right - client.left).max(1);
            let dst_h = (client.bottom - client.top).max(1);
            PAINT_DATA.with(|cell| {
                if let Some(data) = cell.borrow().as_ref() {
                    unsafe {
                        let back_dc = CreateCompatibleDC(Some(hdc));
                        let back_bmp = CreateCompatibleBitmap(hdc, dst_w, dst_h);
                        if !back_dc.0.is_null() && !back_bmp.0.is_null() {
                            let old = SelectObject(back_dc, back_bmp.into());
                            paint_ghost(back_dc, dst_w, dst_h, data);
                            let _ = BitBlt(hdc, 0, 0, dst_w, dst_h, Some(back_dc), 0, 0, SRCCOPY);
                            let _ = SelectObject(back_dc, old);
                            let _ = DeleteObject(back_bmp.into());
                            let _ = DeleteDC(back_dc);
                        } else {
                            if !back_bmp.0.is_null() {
                                let _ = DeleteObject(back_bmp.into());
                            }
                            if !back_dc.0.is_null() {
                                let _ = DeleteDC(back_dc);
                            }
                            paint_ghost(hdc, dst_w, dst_h, data);
                        }
                    }
                }
            });
            let _ = unsafe { EndPaint(hwnd, &ps) };
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn pump_messages() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn wait_vsync() {
    if unsafe { DwmFlush().is_err() } {
        thread::sleep(Duration::from_millis(8));
    }
}

fn capture_visible_ddb(rect: RectI) -> Option<(HBITMAP, i32, i32)> {
    if rect.w <= 0 || rect.h <= 0 {
        return None;
    }
    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.0.is_null() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.0.is_null() {
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }
        let bitmap = CreateCompatibleBitmap(hdc_screen, rect.w, rect.h);
        if bitmap.0.is_null() {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }
        let old = SelectObject(hdc_mem, bitmap.into());
        let ok = BitBlt(hdc_mem, 0, 0, rect.w, rect.h, Some(hdc_screen), rect.x, rect.y, SRCCOPY);
        let _ = SelectObject(hdc_mem, old);
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);
        if ok.is_err() {
            let _ = DeleteObject(bitmap.into());
            return None;
        }
        Some((bitmap, rect.w, rect.h))
    }
}

fn capture_ghost_assets(target: HWND, rect: RectI, style: GhostStyle, initial_blur: f64) -> Option<PaintData> {
    let (raw_bmp, raw_w, raw_h) = capture_visible_ddb(rect)?;
    let (from_pyramid, glass_bmp, edge_color) = unsafe {
        match style {
            GhostStyle::Blur => match build_blur_pyramid(raw_bmp, 0, 0, raw_w, raw_h) {
                Some((pyr, edge, _)) => (Some(pyr), None, edge),
                None => (None, None, 0x001E1E1E),
            },
            GhostStyle::Glass => {
                let bw = (raw_w / 14).clamp(24, 96);
                let bh = (raw_h / 14).clamp(24, 96);
                match downscale_and_process(raw_bmp, 0, 0, raw_w, raw_h, bw, bh, 4, 3, Some(0.76)) {
                    Some((bmp, w, h, edge, _)) => (None, Some((bmp, w, h)), edge),
                    None => (None, None, 0x001E1E1E),
                }
            }
            GhostStyle::Crop => {
                let bw = (raw_w / 12).clamp(24, 96);
                let bh = (raw_h / 12).clamp(24, 96);
                match downscale_and_process(raw_bmp, 0, 0, raw_w, raw_h, bw, bh, 0, 0, None) {
                    Some((bmp, _, _, edge, _)) => {
                        let _ = DeleteObject(bmp.into());
                        (None, None, edge)
                    }
                    None => (None, None, 0x001E1E1E),
                }
            }
            GhostStyle::Stretch => (None, None, 0x001E1E1E),
        }
    };
    let icon = if style == GhostStyle::Glass {
        unsafe { resolve_large_icon(target) }
    } else {
        None
    };
    Some(PaintData {
        raw_bmp,
        raw_w,
        raw_h,
        from_pyramid,
        to_pyramid: None,
        glass_bmp,
        edge_color,
        icon,
        style,
        blur_level: initial_blur.clamp(0.0, 1.0),
        to_mix: 0.0,
    })
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn cloak_target(hwnd: HWND) -> Option<isize> {
    if window_class(hwnd) == "ApplicationFrameWindow" {
        return None;
    }
    unsafe {
        let orig_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if (orig_ex & WS_EX_LAYERED.0 as isize) != 0 {
            return None;
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, orig_ex | WS_EX_LAYERED.0 as isize);
        if SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA).is_err() {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, orig_ex);
            return None;
        }
        Some(orig_ex)
    }
}

fn uncloak_target(hwnd: HWND, orig_ex: isize) {
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, orig_ex);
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

pub fn measure_window_bounds(hwnd: HWND) -> Option<(RectI, RectI, FrameInsets)> {
    let mut raw_rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut raw_rect).ok()? };
    let raw = RectI {
        x: raw_rect.left,
        y: raw_rect.top,
        w: (raw_rect.right - raw_rect.left).max(1),
        h: (raw_rect.bottom - raw_rect.top).max(1),
    };
    let mut ext_rect = RECT::default();
    let vis = unsafe {
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut ext_rect as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
            && ext_rect.right > ext_rect.left
            && ext_rect.bottom > ext_rect.top
        {
            RectI {
                x: ext_rect.left,
                y: ext_rect.top,
                w: ext_rect.right - ext_rect.left,
                h: ext_rect.bottom - ext_rect.top,
            }
        } else {
            raw
        }
    };
    let insets = FrameInsets {
        left: (vis.x - raw.x).clamp(0, 48),
        top: (vis.y - raw.y).clamp(0, 48),
        right: (raw.right() - vis.right()).clamp(0, 48),
        bottom: (raw.bottom() - vis.bottom()).clamp(0, 48),
    };
    Some((raw, vis, insets))
}

fn raw_from_target(hwnd: HWND, visible: RectI, fallback_insets: FrameInsets) -> RectI {
    let insets = measure_window_bounds(hwnd)
        .map(|(_, _, measured)| measured)
        .unwrap_or(fallback_insets);
    insets.to_raw(visible)
}

pub(crate) fn place_target_once(
    hwnd: HWND,
    to_visible: RectI,
    insets: FrameInsets,
    was_zoomed: bool,
) -> bool {
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        if was_zoomed {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let raw_to = if was_zoomed {
            raw_from_target(hwnd, to_visible, insets)
        } else {
            insets.to_raw(to_visible)
        };
        if SetWindowPos(
            hwnd,
            None,
            raw_to.x,
            raw_to.y,
            raw_to.w,
            raw_to.h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .is_err()
        {
            return false;
        }
        let refined = raw_from_target(hwnd, to_visible, insets);
        if refined != raw_to {
            let _ = SetWindowPos(
                hwnd,
                None,
                refined.x,
                refined.y,
                refined.w,
                refined.h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        true
    }
}

fn compute_blur_level(elapsed_ms: f64, blur_in_ms: u32, base_blur: f64) -> f64 {
    if blur_in_ms == 0 {
        return 1.0;
    }
    let raw_b = smoothstep((elapsed_ms / blur_in_ms as f64).clamp(0.0, 1.0));
    base_blur.max(raw_b).clamp(0.0, 1.0)
}

fn toast_start_rect(target: RectI, dir: i32) -> RectI {
    let w = ((target.w as f64) * 0.92).round().max(1.0) as i32;
    let h = ((target.h as f64) * 0.92).round().max(1.0) as i32;
    let offset = ((target.h as f64) * 0.055).round().clamp(28.0, 64.0) as i32;
    let x = target.x + (target.w - w) / 2;
    let y = target.y + (target.h - h) / 2 + if dir >= 0 { offset } else { -offset };
    RectI { x, y, w, h }
}

fn apply_cycle_zorder(demote: Option<(isize, isize)>, target: HWND) {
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
    super::focus_zone_window(target);
}

fn worker_loop(rx: Receiver<Cmd>) {
    let mut engine = Engine::new();
    let mut pending: Option<PendingJob> = None;

    loop {
        let job = match pending.take() {
            Some(job) => job,
            None => loop {
                while let Ok(cmd) = rx.try_recv() {
                    match cmd {
                        Cmd::Move(next) => pending = Some(PendingJob::Move(next)),
                        Cmd::Toast(next) => pending = Some(PendingJob::Toast(next)),
                        Cmd::Shutdown(ack) => {
                            engine.destroy();
                            let _ = ack.send(());
                            return;
                        }
                    }
                }
                if let Some(job) = pending.take() {
                    break job;
                }
                pump_messages();
                unsafe {
                    if let Some(&raw) = WAKE.get() {
                        let handles = [HANDLE(raw as *mut std::ffi::c_void)];
                        let _ = MsgWaitForMultipleObjects(
                            Some(&handles),
                            false,
                            0xFFFF_FFFF,
                            QS_ALLINPUT,
                        );
                    } else {
                        thread::sleep(Duration::from_millis(16));
                    }
                }
            },
        };

        let shutdown_ack = match job {
            PendingJob::Move(req) => run_move(&mut engine, req, &rx, &mut pending),
            PendingJob::Toast(req) => run_toast(&mut engine, req, &rx, &mut pending),
        };
        if let Some(ack) = shutdown_ack {
            engine.destroy();
            let _ = ack.send(());
            return;
        }
    }
}

fn run_move(
    engine: &mut Engine,
    mut req: MoveRequest,
    rx: &Receiver<Cmd>,
    pending: &mut Option<PendingJob>,
) -> Option<Sender<()>> {
    let same_size = (req.from_visible.w - req.to_visible.w).abs() <= 2
        && (req.from_visible.h - req.to_visible.h).abs() <= 2
        && !req.was_zoomed;

    if req.prefs.mode == "instant" {
        engine.cleanup();
        let target = HWND(req.hwnd as *mut _);
        let _ = place_target_once(target, req.to_visible, req.insets, req.was_zoomed);
        return None;
    }

    if req.prefs.mode == "live" || (req.prefs.mode == "ghost" && same_size) {
        engine.cleanup();
        return run_live(engine, req, rx, pending);
    }

    // Ghost mode (scaling or restoring from maximized).
    loop {
        let target = HWND(req.hwnd as *mut _);
        if !unsafe { IsWindow(Some(target)).as_bool() } {
            engine.cleanup();
            return None;
        }

        let style = GhostStyle::from_str(&req.prefs.ghost_style);
        let initial_blur = if req.prefs.blur_in_ms == 0 { 1.0 } else { 0.0 };
        let Some(assets) = capture_ghost_assets(target, req.from_visible, style, initial_blur)
        else {
            engine.cleanup();
            let _ = place_target_once(target, req.to_visible, req.insets, req.was_zoomed);
            return None;
        };
        set_paint_data(assets);

        let Ok(ghost_hwnd) = engine.ensure_ghost_window() else {
            engine.cleanup();
            let _ = place_target_once(target, req.to_visible, req.insets, req.was_zoomed);
            return None;
        };

        unsafe {
            let _ = SetLayeredWindowAttributes(ghost_hwnd, COLORREF(0), 255, LWA_ALPHA);
            set_ghost_corners(ghost_hwnd, req.prefs.seamless);
            let _ = SetWindowPos(
                ghost_hwnd,
                Some(HWND_TOPMOST),
                req.from_visible.x,
                req.from_visible.y,
                req.from_visible.w.max(1),
                req.from_visible.h.max(1),
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS,
            );
            let _ = InvalidateRect(Some(ghost_hwnd), None, false);
            let _ = UpdateWindow(ghost_hwnd);
        }

        engine.uncloak_current();
        engine.cloaked = cloak_target(target).map(|orig| (target, orig));

        if engine.cloaked.is_some() {
            if !place_target_once(target, req.to_visible, req.insets, req.was_zoomed) {
                engine.cleanup();
                return None;
            }
        }

        let mut from = req.from_visible;
        let mut to = req.to_visible;
        let mut insets = req.insets;
        let mut prefs = req.prefs.clone();
        let mut cur = from;
        let mut start = Instant::now();
        let mut blur_start = start;
        let mut base_blur = initial_blur;
        let mut cur_blur = initial_blur;
        let mut aborted = false;

        loop {
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Cmd::Shutdown(ack) => return Some(ack),
                    Cmd::Move(next) => {
                        if next.hwnd == req.hwnd
                            && next.prefs.mode == "ghost"
                            && GhostStyle::from_str(&next.prefs.ghost_style)
                                == GhostStyle::from_str(&prefs.ghost_style)
                        {
                            from = cur;
                            to = next.to_visible;
                            insets = next.insets;
                            prefs = next.prefs;
                            start = Instant::now();
                            blur_start = start;
                            base_blur = cur_blur;
                            set_active_zone(next.hwnd, next.target_zone);
                            if engine.cloaked.is_some() {
                                let _ = place_target_once(target, to, insets, false);
                            }
                        } else {
                            *pending = Some(PendingJob::Move(next));
                            aborted = true;
                            break;
                        }
                    }
                    Cmd::Toast(next) => {
                        *pending = Some(PendingJob::Toast(next));
                        aborted = true;
                        break;
                    }
                }
            }
            if aborted {
                break;
            }
            if !unsafe { IsWindow(Some(target)).as_bool() } {
                engine.cleanup();
                return None;
            }

            let dur = (prefs.duration_ms as f64).max(1.0);
            let t = (start.elapsed().as_secs_f64() * 1000.0 / dur).clamp(0.0, 1.0);
            let factor = ease(&prefs.easing, t);
            cur = lerp_rect(from, to, factor);

            let active_style = GhostStyle::from_str(&prefs.ghost_style);
            cur_blur = if matches!(active_style, GhostStyle::Blur | GhostStyle::Glass) {
                compute_blur_level(
                    blur_start.elapsed().as_secs_f64() * 1000.0,
                    prefs.blur_in_ms,
                    base_blur,
                )
            } else {
                1.0
            };
            update_paint_blur(cur_blur, 0.0, Some(active_style));

            unsafe {
                let _ = SetWindowPos(
                    ghost_hwnd,
                    Some(HWND_TOPMOST),
                    cur.x,
                    cur.y,
                    cur.w.max(1),
                    cur.h.max(1),
                    SWP_NOACTIVATE | SWP_NOCOPYBITS,
                );
                let _ = InvalidateRect(Some(ghost_hwnd), None, false);
                let _ = UpdateWindow(ghost_hwnd);
            }
            pump_messages();

            if t >= 1.0 {
                break;
            }
            wait_vsync();
        }

        if aborted {
            engine.cleanup();
            if let Some(PendingJob::Move(next)) = pending.take() {
                req = next;
                set_active_zone(req.hwnd, req.target_zone);
                if req.prefs.mode != "ghost" {
                    *pending = Some(PendingJob::Move(req));
                    return None;
                }
                continue;
            }
            return None;
        }

        // Landing: reveal sharp real window beneath ghost.
        if let Some((cloaked_hwnd, orig_ex)) = engine.cloaked.take() {
            uncloak_target(cloaked_hwnd, orig_ex);
            let _ = place_target_once(cloaked_hwnd, to, insets, false);
            super::seamless::reapply_if_seamless(cloaked_hwnd, prefs.seamless);
        } else {
            let _ = place_target_once(target, to, insets, req.was_zoomed);
            super::seamless::reapply_if_seamless(target, prefs.seamless);
        }

        let landed_style = GhostStyle::from_str(&prefs.ghost_style);
        let end_ms = match landed_style {
            GhostStyle::Blur | GhostStyle::Glass => prefs.unblur_ms,
            GhostStyle::Crop | GhostStyle::Stretch => prefs.fade_ms,
        };

        if end_ms > 0 {
            let landed_insets = measure_window_bounds(target)
                .map(|(_, _, measured)| measured)
                .unwrap_or(insets);
            let to_pyr = if landed_style == GhostStyle::Blur {
                unsafe { capture_target_pyramid(target, to.w, to.h, landed_insets) }
            } else {
                None
            };
            let has_to = to_pyr.is_some();
            set_paint_to_pyramid(to_pyr);

            let peak_blur = cur_blur.max(0.35);
            let fade_start = Instant::now();
            let fade_dur = end_ms as f64;
            let mut soft_fade_painted = false;

            loop {
                let mut interrupt = false;
                while let Ok(cmd) = rx.try_recv() {
                    match cmd {
                        Cmd::Shutdown(ack) => return Some(ack),
                        Cmd::Move(next) => {
                            *pending = Some(PendingJob::Move(next));
                            interrupt = true;
                            break;
                        }
                        Cmd::Toast(next) => {
                            *pending = Some(PendingJob::Toast(next));
                            interrupt = true;
                            break;
                        }
                    }
                }
                if interrupt {
                    engine.hide_ghost();
                    if let Some(PendingJob::Move(next)) = pending.take() {
                        set_active_zone(next.hwnd, next.target_zone);
                        if next.prefs.mode == "ghost" {
                            wait_vsync();
                            let refreshed_from = measure_window_bounds(HWND(next.hwnd as *mut _))
                                .map(|(_, vis, _)| vis)
                                .unwrap_or(next.from_visible);
                            req = MoveRequest {
                                from_visible: refreshed_from,
                                ..next
                            };
                            break;
                        } else {
                            *pending = Some(PendingJob::Move(next));
                            return None;
                        }
                    }
                    return None;
                }

                let u = (fade_start.elapsed().as_secs_f64() * 1000.0 / fade_dur).clamp(0.0, 1.0);
                if landed_style == GhostStyle::Blur && has_to {
                    let to_mix = (u / 0.24).clamp(0.0, 1.0);
                    let level = peak_blur * (1.0 - smoothstep(u));
                    if level >= 1.0 / 3.0 {
                        update_paint_blur(level, to_mix, None);
                        unsafe {
                            let _ = SetLayeredWindowAttributes(ghost_hwnd, COLORREF(0), 255, LWA_ALPHA);
                            let _ = InvalidateRect(Some(ghost_hwnd), None, false);
                            let _ = UpdateWindow(ghost_hwnd);
                        }
                    } else {
                        if !soft_fade_painted {
                            update_paint_blur(1.0 / 3.0, 1.0, None);
                            unsafe {
                                let _ = InvalidateRect(Some(ghost_hwnd), None, false);
                                let _ = UpdateWindow(ghost_hwnd);
                            }
                            soft_fade_painted = true;
                        }
                        let alpha = (smoothstep(level * 3.0) * 255.0).round().clamp(0.0, 255.0) as u8;
                        unsafe {
                            let _ = SetLayeredWindowAttributes(ghost_hwnd, COLORREF(0), alpha, LWA_ALPHA);
                        }
                    }
                } else {
                    let alpha = ((1.0 - smoothstep(u)) * 255.0).round().clamp(0.0, 255.0) as u8;
                    unsafe {
                        let _ = SetLayeredWindowAttributes(ghost_hwnd, COLORREF(0), alpha, LWA_ALPHA);
                    }
                }

                pump_messages();
                if u >= 1.0 {
                    engine.cleanup();
                    return None;
                }
                wait_vsync();
            }
            continue;
        }

        engine.cleanup();
        return None;
    }
}

fn run_live(
    engine: &mut Engine,
    req: MoveRequest,
    rx: &Receiver<Cmd>,
    pending: &mut Option<PendingJob>,
) -> Option<Sender<()>> {
    let target = HWND(req.hwnd as *mut _);
    if !unsafe { IsWindow(Some(target)).as_bool() } {
        clear_active_zone();
        return None;
    }

    if req.was_zoomed {
        unsafe {
            let _ = ShowWindow(target, SW_RESTORE);
        }
    }

    let mut from = req.from_visible;
    let mut to = req.to_visible;
    let mut insets = if req.was_zoomed {
        measure_window_bounds(target)
            .map(|(_, _, measured)| measured)
            .unwrap_or(req.insets)
    } else {
        req.insets
    };
    let mut prefs = req.prefs;
    let mut cur = from;
    let mut start = Instant::now();
    set_active_zone(req.hwnd, req.target_zone);

    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::Shutdown(ack) => return Some(ack),
                Cmd::Move(next) => {
                    let next_same_size = (cur.w - next.to_visible.w).abs() <= 2
                        && (cur.h - next.to_visible.h).abs() <= 2;
                    if next.hwnd == req.hwnd
                        && (next.prefs.mode == "live"
                            || (next.prefs.mode == "ghost" && next_same_size))
                    {
                        from = cur;
                        to = next.to_visible;
                        insets = next.insets;
                        prefs = next.prefs;
                        start = Instant::now();
                        set_active_zone(next.hwnd, next.target_zone);
                    } else {
                        *pending = Some(PendingJob::Move(MoveRequest {
                            from_visible: cur,
                            ..next
                        }));
                        engine.cleanup();
                        return None;
                    }
                }
                Cmd::Toast(next) => {
                    *pending = Some(PendingJob::Toast(next));
                    engine.cleanup();
                    return None;
                }
            }
        }

        if !unsafe { IsWindow(Some(target)).as_bool() } {
            clear_active_zone();
            return None;
        }

        let dur = (prefs.duration_ms as f64).max(1.0);
        let t = (start.elapsed().as_secs_f64() * 1000.0 / dur).clamp(0.0, 1.0);
        let factor = ease(&prefs.easing, t);
        cur = lerp_rect(from, to, factor);
        let raw = insets.to_raw(cur);
        let nosize = (from.w - to.w).abs() <= 2 && (from.h - to.h).abs() <= 2;
        let flags = if nosize {
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE
        } else {
            SWP_NOZORDER | SWP_NOACTIVATE
        };

        let res = unsafe { SetWindowPos(target, None, raw.x, raw.y, raw.w, raw.h, flags) };
        if res.is_err() {
            clear_active_zone();
            return None;
        }
        pump_messages();

        if t >= 1.0 {
            let _ = place_target_once(target, to, insets, false);
            super::seamless::reapply_if_seamless(target, prefs.seamless);
            clear_active_zone();
            return None;
        }
        wait_vsync();
    }
}

fn run_toast(
    engine: &mut Engine,
    req: ToastRequest,
    rx: &Receiver<Cmd>,
    pending: &mut Option<PendingJob>,
) -> Option<Sender<()>> {
    engine.cleanup();

    let target = HWND(req.hwnd as *mut _);
    if !unsafe { IsWindow(Some(target)).as_bool() } {
        return None;
    }

    let captured = unsafe { capture_window_cropped_bitmap(target) };
    let Some((raw_bmp, raw_w, raw_h)) = captured else {
        apply_cycle_zorder(req.demote, target);
        return None;
    };

    let Ok(ghost_hwnd) = engine.ensure_ghost_window() else {
        unsafe {
            let _ = DeleteObject(raw_bmp.into());
        }
        apply_cycle_zorder(req.demote, target);
        return None;
    };

    engine.cloaked = cloak_target(target).map(|orig| (target, orig));
    let mut focused = false;
    if engine.cloaked.is_some() {
        apply_cycle_zorder(req.demote, target);
        focused = true;
    }

    set_paint_data(PaintData {
        raw_bmp,
        raw_w,
        raw_h,
        from_pyramid: None,
        to_pyramid: None,
        glass_bmp: None,
        edge_color: 0x001E1E1E,
        icon: None,
        style: GhostStyle::Stretch,
        blur_level: 0.0,
        to_mix: 0.0,
    });

    let from = toast_start_rect(req.target_visible, req.dir);
    let to = req.target_visible;
    let dur = ((req.prefs.duration_ms as f64) * 0.85).clamp(140.0, 260.0);
    let start = Instant::now();

    unsafe {
        set_ghost_corners(ghost_hwnd, req.prefs.seamless);
        let _ = SetLayeredWindowAttributes(ghost_hwnd, COLORREF(0), 30, LWA_ALPHA);
        let _ = SetWindowPos(
            ghost_hwnd,
            Some(HWND_TOPMOST),
            from.x,
            from.y,
            from.w.max(1),
            from.h.max(1),
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS,
        );
        let _ = InvalidateRect(Some(ghost_hwnd), None, false);
        let _ = UpdateWindow(ghost_hwnd);
    }

    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::Shutdown(ack) => {
                    if !focused {
                        apply_cycle_zorder(req.demote, target);
                    }
                    return Some(ack);
                }
                Cmd::Move(next) => {
                    if !focused {
                        apply_cycle_zorder(req.demote, target);
                    }
                    *pending = Some(PendingJob::Move(next));
                    engine.cleanup();
                    return None;
                }
                Cmd::Toast(next) => {
                    if !focused {
                        apply_cycle_zorder(req.demote, target);
                    }
                    *pending = Some(PendingJob::Toast(next));
                    engine.cleanup();
                    return None;
                }
            }
        }

        if !unsafe { IsWindow(Some(target)).as_bool() } {
            engine.cleanup();
            return None;
        }

        let t = (start.elapsed().as_secs_f64() * 1000.0 / dur).clamp(0.0, 1.0);
        let k = ease(&req.prefs.easing, t);
        let cur = lerp_rect(from, to, k);
        let alpha = (30.0 + 225.0 * smoothstep((t * 1.45).clamp(0.0, 1.0)))
            .round()
            .clamp(0.0, 255.0) as u8;

        unsafe {
            let _ = SetLayeredWindowAttributes(ghost_hwnd, COLORREF(0), alpha, LWA_ALPHA);
            let _ = SetWindowPos(
                ghost_hwnd,
                Some(HWND_TOPMOST),
                cur.x,
                cur.y,
                cur.w.max(1),
                cur.h.max(1),
                SWP_NOACTIVATE | SWP_NOCOPYBITS,
            );
            let _ = InvalidateRect(Some(ghost_hwnd), None, false);
            let _ = UpdateWindow(ghost_hwnd);
        }
        pump_messages();

        if t >= 1.0 {
            if !focused {
                apply_cycle_zorder(req.demote, target);
            }
            engine.uncloak_current();
            wait_vsync();
            engine.hide_ghost();
            return None;
        }
        wait_vsync();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        box_blur_bgra, compute_blur_level, is_non_blank_bgra, sample_edge_color, smoothstep,
        tint_bgra, toast_start_rect,
    };
    use crate::features::zones::layout::RectI;

    #[test]
    fn box_blur_preserves_uniform_color_and_diffuses_impulse() {
        let mut uniform = vec![42u8, 84, 126, 255].repeat(16);
        box_blur_bgra(&mut uniform, 4, 4, 1, 2);
        assert_eq!(&uniform[0..4], &[42, 84, 126, 255]);

        let mut impulse = vec![0u8; 5 * 5 * 4];
        let center = (2 * 5 + 2) * 4;
        impulse[center] = 200;
        impulse[center + 1] = 200;
        impulse[center + 2] = 200;
        impulse[center + 3] = 255;
        box_blur_bgra(&mut impulse, 5, 5, 1, 1);
        assert!(impulse[center] < 200);
        assert!(impulse[(2 * 5 + 1) * 4] > 0);
        assert_eq!(impulse.len(), 5 * 5 * 4);
    }

    #[test]
    fn edge_color_and_tint_work_on_bgra() {
        let mut buf = vec![0u8; 4 * 4 * 4];
        for px in buf.chunks_exact_mut(4) {
            px[0] = 10;
            px[1] = 20;
            px[2] = 30;
            px[3] = 255;
        }
        assert_eq!(sample_edge_color(&buf, 4, 4), 30 | (20 << 8) | (10 << 16));
        tint_bgra(&mut buf, 0.5);
        assert_eq!(&buf[0..3], &[5, 10, 15]);
    }

    #[test]
    fn smoothstep_non_blank_and_blur_ramp_behave_smoothly() {
        assert_eq!(smoothstep(0.0), 0.0);
        assert_eq!(smoothstep(0.5), 0.5);
        assert_eq!(smoothstep(1.0), 1.0);
        assert!(smoothstep(0.25) < 0.25);
        assert!(smoothstep(0.75) > 0.75);

        let blank = vec![0u8; 32];
        assert!(!is_non_blank_bgra(&blank));
        let mut lit = vec![0u8; 32];
        lit[0] = 20;
        assert!(is_non_blank_bgra(&lit));

        assert_eq!(compute_blur_level(0.0, 0, 0.0), 1.0);
        assert_eq!(compute_blur_level(0.0, 120, 0.0), 0.0);
        assert!(compute_blur_level(60.0, 120, 0.0) > 0.4);
        assert_eq!(compute_blur_level(20.0, 120, 0.7), 0.7);
        assert_eq!(compute_blur_level(200.0, 120, 0.0), 1.0);
    }

    #[test]
    fn toast_start_rect_scales_and_offsets_by_direction() {
        let target = RectI {
            x: 100,
            y: 50,
            w: 1000,
            h: 800,
        };
        let forward = toast_start_rect(target, 1);
        let backward = toast_start_rect(target, -1);
        assert_eq!(forward.w, 920);
        assert_eq!(forward.h, 736);
        assert_eq!(forward.x, 140);
        assert!(forward.y > target.y + (target.h - forward.h) / 2);
        assert!(backward.y < target.y + (target.h - backward.h) / 2);
    }
}
