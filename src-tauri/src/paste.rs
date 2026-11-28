use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect,
    GetWindowThreadProcessId, SetForegroundWindow, ShowWindow, GUITHREADINFO, SW_RESTORE,
};

use crate::state::{guard, AppState};

pub fn input_anchor() -> Option<RECT> {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    let thread = unsafe { GetWindowThreadProcessId(foreground, Some(&mut pid)) };
    if pid == std::process::id() {
        return None;
    }
    if let Some(rect) = focused_element_rect() {
        if looks_like_field(&rect) {
            return Some(rect);
        }
    }
    if let Some(rect) = caret_rect(thread) {
        return Some(rect);
    }
    focus_window_rect(thread).filter(looks_like_field)
}

pub fn remember_paste_target(app: &AppHandle) {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() {
        return;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(foreground, Some(&mut pid));
    }
    if pid == std::process::id() {
        return;
    }
    if let Some(state) = app.try_state::<AppState>() {
        *guard(&state.paste_hwnd) = foreground.0 as isize;
    }
}

pub fn paste_into(hwnd_value: isize) -> Result<(), String> {
    if hwnd_value == 0 {
        return Err("Нет поля, куда вставить. Откройте его и нажмите Alt+V.".into());
    }
    let target = HWND(hwnd_value as *mut _);
    thread::sleep(Duration::from_millis(40));
    focus(target)?;
    thread::sleep(Duration::from_millis(70));
    send_ctrl_v()
}

fn focus(target: HWND) -> Result<(), String> {
    unsafe {
        let current = GetCurrentThreadId();
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, None);
        let target_thread = GetWindowThreadProcessId(target, None);
        let _ = AttachThreadInput(current, target_thread, true);
        let _ = AttachThreadInput(foreground_thread, target_thread, true);
        let alt_down = key(VK_MENU, false);
        let _ = SendInput(&[alt_down], std::mem::size_of::<INPUT>() as i32);
        let _ = ShowWindow(target, SW_RESTORE);
        let _ = BringWindowToTop(target);
        let focused = SetForegroundWindow(target).as_bool();
        let alt_up = key(VK_MENU, true);
        let _ = SendInput(&[alt_up], std::mem::size_of::<INPUT>() as i32);
        if !focused {
            return Err("Не удалось вернуть фокус в поле ввода".into());
        }
        let _ = AttachThreadInput(current, target_thread, false);
        let _ = AttachThreadInput(foreground_thread, target_thread, false);
    }
    Ok(())
}

fn focused_element_rect() -> Option<RECT> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let element = automation.GetFocusedElement().ok()?;
        let rect = element.CurrentBoundingRectangle().ok()?;
        (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
    }
}

fn caret_rect(thread: u32) -> Option<RECT> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..GUITHREADINFO::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info).ok()? };
    if info.hwndCaret.0.is_null() {
        return None;
    }
    let mut origin = POINT {
        x: info.rcCaret.left,
        y: info.rcCaret.top,
    };
    let mut end = POINT {
        x: info.rcCaret.right.max(info.rcCaret.left + 2),
        y: info.rcCaret.bottom.max(info.rcCaret.top + 18),
    };
    unsafe {
        if !ClientToScreen(info.hwndCaret, &mut origin).as_bool()
            || !ClientToScreen(info.hwndCaret, &mut end).as_bool()
        {
            return None;
        }
    }
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: end.x,
        bottom: end.y,
    })
}

fn focus_window_rect(thread: u32) -> Option<RECT> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..GUITHREADINFO::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info).ok()? };
    if info.hwndFocus.0.is_null() {
        return None;
    }
    let mut rect = RECT::default();
    unsafe { GetWindowRect(info.hwndFocus, &mut rect).ok()? };
    Some(rect)
}

fn looks_like_field(rect: &RECT) -> bool {
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    width >= 24 && height >= 16 && height <= 320 && width <= 1600
}

fn send_ctrl_v() -> Result<(), String> {
    let inputs = [
        key(VK_CONTROL, false),
        key(VK_V, false),
        key(VK_V, true),
        key(VK_CONTROL, true),
    ];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent == 0 {
        Err("Вставка не отправилась".into())
    } else {
        Ok(())
    }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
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
