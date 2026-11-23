use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use image::RgbaImage;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, AC_SRC_ALPHA,
    AC_SRC_OVER,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW,
    SetWindowsHookExW, SetWindowPos, UnhookWindowsHookEx, UpdateLayeredWindow, CS_HREDRAW,
    CS_VREDRAW, HHOOK, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, ULW_ALPHA, WH_MOUSE_LL,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_XBUTTONDOWN, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::screen_ocr::RectI;

struct OverlayState {
    hwnd: Option<HWND>,
    hook: Option<HHOOK>,
    bitmap: Option<HBITMAP>,
    closes_at: Instant,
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
        })
    })
}

static CLASS_READY: Mutex<bool> = Mutex::new(false);

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let message = wparam.0 as u32;
        if matches!(
            message,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        ) {
            hide();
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
    let mut out = Vec::with_capacity((image.width() * image.height() * 4) as usize);
    for px in image.pixels() {
        out.push(px[2]);
        out.push(px[1]);
        out.push(px[0]);
        out.push(px[3]);
    }
    out
}

pub fn show(area: RectI, image: &RgbaImage, seconds: u32) -> Result<(), String> {
    hide();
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
        let dst = POINT { x: area.x, y: area.y };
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

        let hook = SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(mouse_hook),
            Some(HINSTANCE(instance.0)),
            0,
        )
        .ok();

        {
            let mut slot = overlay_slot().lock().map_err(|e| e.to_string())?;
            slot.hwnd = Some(hwnd);
            slot.hook = hook;
            slot.bitmap = Some(bitmap);
            slot.closes_at = Instant::now() + Duration::from_secs(u64::from(seconds.max(1)));
        }

        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(200));
            let due = {
                let Ok(slot) = overlay_slot().lock() else {
                    break;
                };
                if slot.hwnd.is_none() {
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
    Ok(())
}

pub fn hide() {
    let mut slot = match overlay_slot().lock() {
        Ok(slot) => slot,
        Err(_) => return,
    };
    unsafe {
        if let Some(hook) = slot.hook.take() {
            let _ = UnhookWindowsHookEx(hook);
        }
        if let Some(hwnd) = slot.hwnd.take() {
            let _ = DestroyWindow(hwnd);
        }
        if let Some(bitmap) = slot.bitmap.take() {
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
