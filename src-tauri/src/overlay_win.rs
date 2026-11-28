use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use image::{Rgba, RgbaImage};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    MsgWaitForMultipleObjects, PeekMessageW, RegisterClassExW, SetWindowPos, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, HHOOK,
    HWND_TOPMOST, MSG, PM_REMOVE, QS_ALLINPUT, SWP_NOACTIVATE, SWP_SHOWWINDOW, ULW_ALPHA,
    WH_MOUSE_LL, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_XBUTTONDOWN, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::screen_ocr::RectI;

struct OverlayState {
    hwnd: Option<HWND>,
    hook: Option<HHOOK>,
    bitmap: Option<HBITMAP>,
    closes_at: Instant,
    loading: bool,
    generation: u64,
}

unsafe impl Send for OverlayState {}

fn overlay_slot() -> &'static Mutex<OverlayState> {
    static SLOT: OnceLock<Mutex<OverlayState>> = OnceLock::new();
    SLOT.get_or_init(|| {
        Mutex::new(OverlayState {
            hwnd: None,
            hook: None,
            bitmap: None,
            closes_at: Instant::now(),
            loading: false,
            generation: 0,
        })
    })
}

static CLASS_READY: Mutex<bool> = Mutex::new(false);

enum Job {
    Present {
        area: RectI,
        image: RgbaImage,
        seconds: u32,
        loading: bool,
        reply: Sender<Result<(), String>>,
    },
    Bits {
        area: RectI,
        image: RgbaImage,
    },
    Hide {
        reply: Sender<()>,
    },
}

static UI_THREAD: OnceLock<ThreadId> = OnceLock::new();
static WAKE: OnceLock<isize> = OnceLock::new();
static JOBS: OnceLock<Sender<Job>> = OnceLock::new();

fn is_ui_thread() -> bool {
    UI_THREAD
        .get()
        .is_some_and(|id| *id == thread::current().id())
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

fn jobs() -> &'static Sender<Job> {
    JOBS.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let wake_handle = unsafe {
            CreateEventW(None, false, false, windows::core::PCWSTR::null()).expect("overlay wake")
        };
        let _ = WAKE.set(wake_handle.0 as isize);
        thread::Builder::new()
            .name("lumen-overlay".into())
            .spawn(move || overlay_loop(rx))
            .expect("overlay thread");
        tx
    })
}

fn overlay_loop(rx: Receiver<Job>) {
    let _ = UI_THREAD.set(thread::current().id());
    loop {
        while let Ok(job) = rx.try_recv() {
            dispatch(job);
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
            }
        }
    }
}

fn dispatch(job: Job) {
    match job {
        Job::Present {
            area,
            image,
            seconds,
            loading,
            reply,
        } => {
            let _ = reply.send(present_on_ui(area, &image, seconds, loading));
        }
        Job::Bits { area, image } => {
            let _ = bits_on_ui(area, &image);
        }
        Job::Hide { reply } => {
            hide_on_ui();
            let _ = reply.send(());
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let message = wparam.0 as u32;
        if matches!(
            message,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        ) {
            let loading = overlay_slot().lock().ok().is_some_and(|slot| slot.loading);
            if !loading {
                hide();
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn ensure_class() -> Result<(), String> {
    let mut ready = CLASS_READY.lock().map_err(|e| e.to_string())?;
    if *ready {
        return Ok(());
    }
    unsafe {
        let class_name = windows::core::w!("LumenScreenOverlay");
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let _ = RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: class_name,
            ..Default::default()
        });
    }
    *ready = true;
    Ok(())
}

fn to_bgra(image: &RgbaImage) -> Vec<u8> {
    // AC_SRC_ALPHA ждёт предумноженную альфу и молча отклоняет кадр,
    // если любой канал цвета больше альфы. Из-за этого рамка загрузки не появлялась.
    let mut out = Vec::with_capacity((image.width() * image.height() * 4) as usize);
    for px in image.pixels() {
        let alpha = u16::from(px[3]);
        out.push(((u16::from(px[2]) * alpha) / 255) as u8);
        out.push(((u16::from(px[1]) * alpha) / 255) as u8);
        out.push(((u16::from(px[0]) * alpha) / 255) as u8);
        out.push(px[3]);
    }
    out
}

fn loading_frame(width: u32, height: u32, level: f32) -> RgbaImage {
    let level = level.clamp(0.0, 1.0);
    let alpha = (28.0 + level * 52.0).round() as u8;
    RgbaImage::from_pixel(width.max(1), height.max(1), Rgba([118, 168, 236, alpha]))
}

fn present(area: RectI, image: &RgbaImage, seconds: u32, loading: bool) -> Result<(), String> {
    if is_ui_thread() {
        return present_on_ui(area, image, seconds, loading);
    }
    let (reply_tx, reply_rx) = mpsc::channel();
    jobs()
        .send(Job::Present {
            area,
            image: image.clone(),
            seconds,
            loading,
            reply: reply_tx,
        })
        .map_err(|_| "Поток оверлея остановился".to_string())?;
    wake();
    reply_rx
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| "Оверлей не ответил".to_string())?
}

fn present_on_ui(
    area: RectI,
    image: &RgbaImage,
    seconds: u32,
    loading: bool,
) -> Result<(), String> {
    hide_on_ui();
    ensure_class()?;
    let width = image.width();
    let height = image.height();
    if width == 0 || height == 0 {
        return Err("Пустой оверлей".into());
    }
    let bgra = to_bgra(image);

    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class_name = windows::core::w!("LumenScreenOverlay");
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            class_name,
            PCWSTR::null(),
            WS_POPUP,
            area.x,
            area.y,
            area.w,
            area.h,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            None,
        )
        .map_err(|e| e.to_string())?;

        let hdc_screen = GetDC(None);
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0 as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(hdc_mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| e.to_string())?;
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
        }
        let old = SelectObject(hdc_mem, bitmap.into());
        let size = windows::Win32::Foundation::SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let src = POINT { x: 0, y: 0 };
        let dst = POINT {
            x: area.x,
            y: area.y,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            hwnd,
            Some(hdc_screen),
            Some(&dst),
            Some(&size),
            Some(hdc_mem),
            Some(&src),
            windows::Win32::Foundation::COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
        .map_err(|e| e.to_string())?;
        let _ = SelectObject(hdc_mem, old);
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            area.x,
            area.y,
            area.w,
            area.h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );

        let hook = if loading {
            None
        } else {
            SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(mouse_hook),
                Some(HINSTANCE(instance.0)),
                0,
            )
            .ok()
        };

        let generation = {
            let mut slot = overlay_slot().lock().map_err(|e| e.to_string())?;
            slot.hwnd = Some(hwnd);
            slot.hook = hook;
            slot.bitmap = Some(bitmap);
            slot.loading = loading;
            slot.generation = slot.generation.wrapping_add(1);
            slot.closes_at = Instant::now() + Duration::from_secs(u64::from(seconds.max(1)));
            slot.generation
        };

        if loading {
            let pulse_area = area;
            thread::spawn(move || {
                let started = Instant::now();
                loop {
                    thread::sleep(Duration::from_millis(40));
                    let alive = {
                        let Ok(slot) = overlay_slot().lock() else {
                            break;
                        };
                        slot.loading && slot.generation == generation && slot.hwnd.is_some()
                    };
                    if !alive {
                        break;
                    }
                    let wave =
                        (started.elapsed().as_secs_f32() * std::f32::consts::TAU / 1.6).sin();
                    let level = wave.mul_add(0.5, 0.5);
                    let frame = loading_frame(
                        pulse_area.w.max(1) as u32,
                        pulse_area.h.max(1) as u32,
                        level,
                    );
                    let _ = present_bits(pulse_area, &frame);
                }
            });
        } else {
            thread::spawn(move || loop {
                thread::sleep(Duration::from_millis(200));
                let due = {
                    let Ok(slot) = overlay_slot().lock() else {
                        break;
                    };
                    if slot.hwnd.is_none() || slot.generation != generation {
                        break;
                    }
                    Instant::now() >= slot.closes_at
                };
                if due {
                    hide();
                    break;
                }
            });
        }
    }
    Ok(())
}

fn present_bits(area: RectI, image: &RgbaImage) -> Result<(), String> {
    if is_ui_thread() {
        return bits_on_ui(area, image);
    }
    jobs()
        .send(Job::Bits {
            area,
            image: image.clone(),
        })
        .map_err(|_| "Поток оверлея остановился".to_string())?;
    wake();
    Ok(())
}

fn bits_on_ui(area: RectI, image: &RgbaImage) -> Result<(), String> {
    let width = image.width();
    let height = image.height();
    if width == 0 || height == 0 {
        return Ok(());
    }
    let bgra = to_bgra(image);
    let mut slot = overlay_slot().lock().map_err(|e| e.to_string())?;
    if !slot.loading {
        return Ok(());
    }
    let Some(hwnd) = slot.hwnd else {
        return Ok(());
    };
    unsafe {
        let hdc_screen = GetDC(None);
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0 as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(hdc_mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| e.to_string())?;
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
        }
        let old = SelectObject(hdc_mem, bitmap.into());
        let size = windows::Win32::Foundation::SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let src = POINT { x: 0, y: 0 };
        let dst = POINT {
            x: area.x,
            y: area.y,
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
            Some(&size),
            Some(hdc_mem),
            Some(&src),
            windows::Win32::Foundation::COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        let _ = SelectObject(hdc_mem, old);
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);
        if let Some(previous) = slot.bitmap.replace(bitmap) {
            let _ = DeleteObject(previous.into());
        }
        updated.map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn show(area: RectI, image: &RgbaImage, seconds: u32) -> Result<(), String> {
    present(area, image, seconds, false)
}

pub fn show_loading(area: RectI) -> Result<(), String> {
    let width = area.w.max(1) as u32;
    let height = area.h.max(1) as u32;
    let frame = loading_frame(width, height, 0.35);
    present(area, &frame, 600, true)
}

pub fn hide() {
    if is_ui_thread() {
        hide_on_ui();
        return;
    }
    let Some(tx) = JOBS.get() else {
        return;
    };
    let (reply_tx, reply_rx) = mpsc::channel();
    if tx.send(Job::Hide { reply: reply_tx }).is_err() {
        return;
    }
    wake();
    let _ = reply_rx.recv_timeout(Duration::from_secs(2));
}

fn hide_on_ui() {
    let (hook, hwnd, bitmap) = {
        let mut slot = match overlay_slot().lock() {
            Ok(slot) => slot,
            Err(_) => return,
        };
        slot.loading = false;
        slot.generation = slot.generation.wrapping_add(1);
        (slot.hook.take(), slot.hwnd.take(), slot.bitmap.take())
    };
    unsafe {
        if let Some(hook) = hook {
            let _ = UnhookWindowsHookEx(hook);
        }
        if let Some(hwnd) = hwnd {
            let _ = DestroyWindow(hwnd);
        }
        if let Some(bitmap) = bitmap {
            let _ = DeleteObject(bitmap.into());
        }
    }
}

pub fn visible() -> bool {
    overlay_slot()
        .lock()
        .ok()
        .and_then(|slot| slot.hwnd)
        .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layered_pixels_stay_premultiplied() {
        let mut image = RgbaImage::new(1, 1);
        image.put_pixel(0, 0, Rgba([240, 244, 248, 180]));
        let bgra = to_bgra(&image);
        assert!(bgra[0] <= bgra[3] && bgra[1] <= bgra[3] && bgra[2] <= bgra[3]);
        assert!(bgra[2] < 240);
        assert_eq!(bgra[3], 180);
    }

    #[test]
    fn loading_zone_pulses_without_a_border() {
        let bright = loading_frame(96, 48, 1.0);
        let dim = loading_frame(96, 48, 0.0);
        let edge = bright.get_pixel(0, 0);
        let middle = bright.get_pixel(48, 24);
        assert_eq!(edge.0, middle.0);
        assert!(edge[2] > edge[0], "wash should be blue");
        assert!(edge[3] > 40 && edge[3] < 120);
        assert!(edge[3] > dim.get_pixel(48, 24)[3]);
        let mid = loading_frame(8, 8, 0.5).get_pixel(0, 0)[3];
        assert!(mid > dim.get_pixel(0, 0)[3] && mid < edge[3]);
        for px in to_bgra(&bright).chunks(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }
}
