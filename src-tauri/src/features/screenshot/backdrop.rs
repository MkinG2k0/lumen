use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, SetDIBitsToDevice, UpdateWindow, BITMAPINFO,
    BITMAPINFOHEADER, DIB_RGB_COLORS, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, IsWindow, RegisterClassExW, SetWindowPos, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WM_ERASEBKGND,
    WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

#[derive(Clone)]
struct BackdropFrame {
    width: u32,
    height: u32,
    bgra: Arc<Vec<u8>>,
}

static CLASS_READY: AtomicBool = AtomicBool::new(false);
static BACKDROP_HWND: AtomicIsize = AtomicIsize::new(0);
static BACKDROP_FRAME: Mutex<Option<BackdropFrame>> = Mutex::new(None);

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_invalid() {
                let frame = BACKDROP_FRAME.lock().ok().and_then(|slot| slot.clone());
                if let Some(frame) = frame {
                    let expected = (frame.width as usize)
                        .saturating_mul(frame.height as usize)
                        .saturating_mul(4);
                    if frame.width > 0 && frame.height > 0 && frame.bgra.len() >= expected {
                        let bmi = BITMAPINFO {
                            bmiHeader: BITMAPINFOHEADER {
                                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                                biWidth: frame.width as i32,
                                biHeight: -(frame.height as i32),
                                biPlanes: 1,
                                biBitCount: 32,
                                biCompression: 0,
                                biSizeImage: expected as u32,
                                ..Default::default()
                            },
                            ..Default::default()
                        };
                        let _ = SetDIBitsToDevice(
                            hdc,
                            0,
                            0,
                            frame.width,
                            frame.height,
                            0,
                            0,
                            0,
                            frame.height,
                            frame.bgra.as_ptr().cast(),
                            &bmi,
                            DIB_RGB_COLORS,
                        );
                    }
                }
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn ensure_hwnd_on_main() -> Option<HWND> {
    let raw = BACKDROP_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        let existing = HWND(raw as *mut std::ffi::c_void);
        if unsafe { IsWindow(Some(existing)).as_bool() } {
            return Some(existing);
        }
        BACKDROP_HWND.store(0, Ordering::SeqCst);
    }

    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class_name = w!("LumenScreenshotBackdrop");
        if !CLASS_READY.swap(true, Ordering::SeqCst) {
            let _ = RegisterClassExW(&WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: HINSTANCE(instance.0),
                lpszClassName: class_name,
                ..Default::default()
            });
        }
        let hwnd = CreateWindowExW(
            WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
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
        BACKDROP_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
        Some(hwnd)
    }
}

pub fn hwnd_raw() -> Option<isize> {
    let raw = BACKDROP_HWND.load(Ordering::SeqCst);
    (raw != 0).then_some(raw)
}

pub fn set_frame(width: u32, height: u32, bgra: Arc<Vec<u8>>) {
    if let Ok(mut slot) = BACKDROP_FRAME.lock() {
        *slot = Some(BackdropFrame {
            width,
            height,
            bgra,
        });
    }
}

pub fn prepare_on_main(geom: (i32, i32, u32, u32)) {
    let Some(hwnd) = ensure_hwnd_on_main() else {
        return;
    };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            geom.0,
            geom.1,
            geom.2 as i32,
            geom.3 as i32,
            SWP_NOACTIVATE,
        );
    }
}

pub fn show_on_main(geom: (i32, i32, u32, u32)) -> bool {
    let Some(hwnd) = ensure_hwnd_on_main() else {
        return false;
    };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            geom.0,
            geom.1,
            geom.2 as i32,
            geom.3 as i32,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = InvalidateRect(Some(hwnd), None, false);
        let _ = UpdateWindow(hwnd);
    }
    true
}

pub fn frame_bytes() -> usize {
    BACKDROP_FRAME
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|f| f.bgra.len()))
        .unwrap_or(0)
}

pub fn hide_on_main() {
    let raw = BACKDROP_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        let hwnd = HWND(raw as *mut std::ffi::c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
    if let Ok(mut slot) = BACKDROP_FRAME.lock() {
        *slot = None;
    }
}
