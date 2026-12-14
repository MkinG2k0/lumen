use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Mutex};

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN,
    VK_RIGHT, VK_RWIN, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, IsWindowVisible, MsgWaitForMultipleObjects, PeekMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, MSG, PM_REMOVE, QS_ALLINPUT, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
}

impl NavKey {
    fn bit(self) -> u8 {
        match self {
            NavKey::Up => 1 << 0,
            NavKey::Down => 1 << 1,
            NavKey::Left => 1 << 2,
            NavKey::Right => 1 << 3,
            NavKey::Enter => 1 << 4,
            NavKey::Escape => 1 << 5,
        }
    }

    fn event_name(self) -> Option<&'static str> {
        match self {
            NavKey::Up => Some("up"),
            NavKey::Down => Some("down"),
            NavKey::Left => Some("left"),
            NavKey::Right => Some("right"),
            NavKey::Enter => Some("enter"),
            NavKey::Escape => None,
        }
    }
}

static NAV_GEN: AtomicU64 = AtomicU64::new(0);
static NAV_ACTIVE: AtomicBool = AtomicBool::new(false);
static SWALLOWED_MASK: AtomicU8 = AtomicU8::new(0);
static NAV_TX: Mutex<Option<mpsc::Sender<NavKey>>> = Mutex::new(None);

fn classify_vk(vk: u32) -> Option<NavKey> {
    if vk == u32::from(VK_UP.0) {
        Some(NavKey::Up)
    } else if vk == u32::from(VK_DOWN.0) {
        Some(NavKey::Down)
    } else if vk == u32::from(VK_LEFT.0) {
        Some(NavKey::Left)
    } else if vk == u32::from(VK_RIGHT.0) {
        Some(NavKey::Right)
    } else if vk == u32::from(VK_RETURN.0) {
        Some(NavKey::Enter)
    } else if vk == u32::from(VK_ESCAPE.0) {
        Some(NavKey::Escape)
    } else {
        None
    }
}

fn modifiers_held() -> bool {
    unsafe {
        GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0
            || GetAsyncKeyState(i32::from(VK_MENU.0)) < 0
            || GetAsyncKeyState(i32::from(VK_SHIFT.0)) < 0
            || GetAsyncKeyState(i32::from(VK_LWIN.0)) < 0
            || GetAsyncKeyState(i32::from(VK_RWIN.0)) < 0
    }
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 || !NAV_ACTIVE.load(Ordering::Acquire) {
        return CallNextHookEx(None, code, wparam, lparam);
    }

    let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    if (info.flags.0 & LLKHF_INJECTED.0) != 0 {
        return CallNextHookEx(None, code, wparam, lparam);
    }

    let Some(key) = classify_vk(info.vkCode) else {
        return CallNextHookEx(None, code, wparam, lparam);
    };

    let msg = wparam.0 as u32;
    let bit = key.bit();

    if msg == WM_KEYUP || msg == WM_SYSKEYUP {
        if (SWALLOWED_MASK.fetch_and(!bit, Ordering::AcqRel) & bit) != 0 {
            return LRESULT(1);
        }
        return CallNextHookEx(None, code, wparam, lparam);
    }

    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        if modifiers_held() {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        if key == NavKey::Escape && crate::shell::start_guard::is_suppressing_escape() {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        SWALLOWED_MASK.fetch_or(bit, Ordering::AcqRel);
        if let Ok(slot) = NAV_TX.try_lock() {
            if let Some(tx) = slot.as_ref() {
                let _ = tx.send(key);
            }
        }
        return LRESULT(1);
    }

    CallNextHookEx(None, code, wparam, lparam)
}

pub fn stop() {
    NAV_ACTIVE.store(false, Ordering::Release);
    NAV_GEN.fetch_add(1, Ordering::SeqCst);
    SWALLOWED_MASK.store(0, Ordering::Release);
    if let Ok(mut slot) = NAV_TX.lock() {
        *slot = None;
    }
}

pub fn start(app: AppHandle) {
    let hwnd_raw = app
        .get_webview_window("clipboard")
        .and_then(|window| window.hwnd().ok())
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or(0);
    if hwnd_raw == 0 {
        return;
    }

    let gen = NAV_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let (tx, rx) = mpsc::channel::<NavKey>();
    if let Ok(mut slot) = NAV_TX.lock() {
        *slot = Some(tx);
    }
    SWALLOWED_MASK.store(0, Ordering::Release);
    NAV_ACTIVE.store(true, Ordering::Release);

    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_raw as *mut _);
        let hook: Option<HHOOK> = unsafe {
            GetModuleHandleW(None).ok().and_then(|instance| {
                SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(keyboard_hook),
                    Some(HINSTANCE(instance.0)),
                    0,
                )
                .ok()
            })
        };
        let Some(hook) = hook else {
            if NAV_GEN.load(Ordering::SeqCst) == gen {
                NAV_ACTIVE.store(false, Ordering::Release);
            }
            return;
        };

        let mut msg = MSG::default();
        while NAV_GEN.load(Ordering::SeqCst) == gen {
            unsafe {
                let _ = MsgWaitForMultipleObjects(None, false, 20, QS_ALLINPUT);
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if !unsafe { IsWindowVisible(hwnd).as_bool() } {
                break;
            }
            while let Ok(key) = rx.try_recv() {
                if key == NavKey::Escape {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || super::lifecycle::hide_clipboard(&handle));
                    break;
                }
                if let Some(dir) = key.event_name() {
                    let _ = app.emit_to("clipboard", "clipboard-nav", dir);
                }
            }
        }

        unsafe {
            let _ = UnhookWindowsHookEx(hook);
        }
        if NAV_GEN.load(Ordering::SeqCst) == gen {
            NAV_ACTIVE.store(false, Ordering::Release);
            SWALLOWED_MASK.store(0, Ordering::Release);
            if let Ok(mut slot) = NAV_TX.lock() {
                *slot = None;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_navigation_and_dismiss_keys() {
        assert_eq!(classify_vk(u32::from(VK_UP.0)), Some(NavKey::Up));
        assert_eq!(classify_vk(u32::from(VK_DOWN.0)), Some(NavKey::Down));
        assert_eq!(classify_vk(u32::from(VK_LEFT.0)), Some(NavKey::Left));
        assert_eq!(classify_vk(u32::from(VK_RIGHT.0)), Some(NavKey::Right));
        assert_eq!(classify_vk(u32::from(VK_RETURN.0)), Some(NavKey::Enter));
        assert_eq!(classify_vk(u32::from(VK_ESCAPE.0)), Some(NavKey::Escape));
        assert_eq!(classify_vk(u32::from(VK_CONTROL.0)), None);
    }

    #[test]
    fn event_names_cover_navigation_and_exclude_escape() {
        assert_eq!(NavKey::Up.event_name(), Some("up"));
        assert_eq!(NavKey::Down.event_name(), Some("down"));
        assert_eq!(NavKey::Left.event_name(), Some("left"));
        assert_eq!(NavKey::Right.event_name(), Some("right"));
        assert_eq!(NavKey::Enter.event_name(), Some("enter"));
        assert_eq!(NavKey::Escape.event_name(), None);
    }
}
