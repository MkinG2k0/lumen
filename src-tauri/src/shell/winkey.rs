//! Клавиша Win не открывает меню «Пуск», пока Lumen запущен.
//! Окно может быть спрятано в трей: хук висит на процессе, не на видимости.
//!
//! Оболочка открывает меню на реальном нажатии Win. Его съедаем и сразу
//! шлём своё: Win вниз и пустую клавишу. Сочетания Win+клавиша живут,
//! одиночный тап меню не открывает. Перед SendInput хук снимается,
//! иначе поток ждёт сам себя и встаёт навсегда.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN, VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
    LLKHF_LOWER_IL_INJECTED, LLKHF_UP, MSG, PM_NOREMOVE, PM_REMOVE, QS_ALLINPUT, WH_KEYBOARD_LL,
};

/// Неназначенная клавиша. Пока Win удерживается, оболочка видит аккорд, а не тап.
const DUMMY_VK: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Pass,
    Swallow,
    Press(Side),
    Release(Side),
}

struct Slot {
    hook: isize,
    block: bool,
    lwin: bool,
    rwin: bool,
}

static SLOT: Mutex<Slot> = Mutex::new(Slot {
    hook: 0,
    block: false,
    lwin: false,
    rwin: false,
});

static TX: OnceLock<Sender<Cmd>> = OnceLock::new();
static WAKE: OnceLock<isize> = OnceLock::new();
static START: Mutex<()> = Mutex::new(());

enum Cmd {
    Set {
        blocked: bool,
        ack: Sender<Result<(), String>>,
    },
    Stop {
        ack: Sender<()>,
    },
}

fn lock() -> std::sync::MutexGuard<'static, Slot> {
    SLOT.lock().unwrap_or_else(|err| err.into_inner())
}

fn decide(vk: u32, up: bool, injected: bool, lwin: bool, rwin: bool) -> Action {
    if injected {
        return Action::Pass;
    }
    let side = if vk == u32::from(VK_LWIN.0) {
        Side::Left
    } else if vk == u32::from(VK_RWIN.0) {
        Side::Right
    } else {
        return Action::Pass;
    };
    let held = match side {
        Side::Left => lwin,
        Side::Right => rwin,
    };
    if up {
        if held {
            Action::Release(side)
        } else {
            Action::Pass
        }
    } else if held {
        Action::Swallow
    } else {
        Action::Press(side)
    }
}

fn remember(slot: &mut Slot, action: Action) {
    match action {
        Action::Press(Side::Left) => slot.lwin = true,
        Action::Press(Side::Right) => slot.rwin = true,
        Action::Release(Side::Left) => slot.lwin = false,
        Action::Release(Side::Right) => slot.rwin = false,
        Action::Pass | Action::Swallow => {}
    }
}

fn clear_side(side: Side) {
    let mut slot = lock();
    match side {
        Side::Left => slot.lwin = false,
        Side::Right => slot.rwin = false,
    }
}

pub fn set_blocked(blocked: bool) -> Result<(), String> {
    let tx = ensure()?;
    let (ack_tx, ack_rx) = mpsc::channel();
    tx.send(Cmd::Set {
        blocked,
        ack: ack_tx,
    })
    .map_err(|_| "Поток клавиши Win остановился".to_string())?;
    wake();
    ack_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "Хук клавиши Win не ответил".to_string())?
}

pub fn shutdown() {
    let Some(tx) = TX.get() else {
        return;
    };
    let (ack_tx, ack_rx) = mpsc::channel();
    if tx.send(Cmd::Stop { ack: ack_tx }).is_err() {
        return;
    }
    wake();
    let _ = ack_rx.recv_timeout(Duration::from_millis(500));
}

fn ensure() -> Result<Sender<Cmd>, String> {
    let _guard = START.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(tx) = TX.get() {
        return Ok(tx.clone());
    }
    let (tx, rx) = mpsc::channel();
    let event = unsafe {
        CreateEventW(None, false, false, PCWSTR::null())
            .map_err(|err| format!("Событие Win: {err}"))?
    };
    let _ = WAKE.set(event.0 as isize);
    thread::Builder::new()
        .name("lumen-winkey".into())
        .spawn(move || pump(rx))
        .map_err(|err| format!("Поток клавиши Win не запустился: {err}"))?;
    let _ = TX.set(tx.clone());
    Ok(tx)
}

fn wake() {
    let Some(raw) = WAKE.get().copied() else {
        return;
    };
    unsafe {
        let _ = SetEvent(HANDLE(raw as *mut std::ffi::c_void));
    }
}

fn pump(rx: Receiver<Cmd>) {
    unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
    }
    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::Set { blocked, ack } => {
                    let _ = ack.send(apply_on_thread(blocked));
                }
                Cmd::Stop { ack } => {
                    let _ = apply_on_thread(false);
                    let _ = ack.send(());
                    return;
                }
            }
        }
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if let Some(raw) = WAKE.get().copied() {
                let handles = [HANDLE(raw as *mut std::ffi::c_void)];
                let _ = MsgWaitForMultipleObjects(Some(&handles), false, 0xFFFF_FFFF, QS_ALLINPUT);
            }
        }
    }
}

fn apply_on_thread(blocked: bool) -> Result<(), String> {
    let (raw, lwin, rwin) = {
        let mut slot = lock();
        if blocked && slot.hook != 0 {
            slot.block = true;
            return Ok(());
        }
        slot.block = blocked;
        if blocked {
            (0, false, false)
        } else {
            let raw = slot.hook;
            let lwin = slot.lwin;
            let rwin = slot.rwin;
            slot.hook = 0;
            slot.lwin = false;
            slot.rwin = false;
            (raw, lwin, rwin)
        }
    };
    if raw != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(raw as *mut std::ffi::c_void));
        }
    }
    if lwin {
        let _ = send(&[key(VK_LWIN, true)]);
    }
    if rwin {
        let _ = send(&[key(VK_RWIN, true)]);
    }
    if !blocked {
        return Ok(());
    }
    let hook = match install() {
        Ok(hook) => hook,
        Err(err) => {
            lock().block = false;
            return Err(err);
        }
    };
    let mut slot = lock();
    if slot.block {
        slot.hook = hook.0 as isize;
    } else {
        drop(slot);
        unsafe {
            let _ = UnhookWindowsHookEx(hook);
        }
    }
    Ok(())
}

fn install() -> Result<HHOOK, String> {
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|err| err.to_string())?;
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), Some(HINSTANCE(instance.0)), 0)
            .map_err(|err| format!("Хук клавиши Win не встал: {err}"))
    }
}

unsafe extern "system" fn proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 || lparam.0 == 0 {
        return next(code, wparam, lparam);
    }
    let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
    let up = info.flags.contains(LLKHF_UP);
    let injected =
        info.flags.contains(LLKHF_INJECTED) || info.flags.contains(LLKHF_LOWER_IL_INJECTED);
    let action = {
        let mut slot = lock();
        if !slot.block {
            Action::Pass
        } else {
            let action = decide(info.vkCode, up, injected, slot.lwin, slot.rwin);
            remember(&mut slot, action);
            action
        }
    };
    match action {
        Action::Pass => next(code, wparam, lparam),
        Action::Swallow => LRESULT(1),
        Action::Press(side) => {
            press(side);
            LRESULT(1)
        }
        Action::Release(side) => {
            release(side);
            LRESULT(1)
        }
    }
}

fn next(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn press(side: Side) {
    pause_hook();
    let vk = side_vk(side);
    let ok = send(&[
        key(vk, false),
        key_plain(DUMMY_VK, false),
        key_plain(DUMMY_VK, true),
    ]) == 3;
    if !ok {
        let _ = send(&[key(vk, true)]);
        clear_side(side);
        crate::core::debug::note("error", "клавиша Win: подмена не ушла");
    }
    if let Err(err) = resume_hook() {
        if ok {
            let _ = send(&[key(vk, true)]);
            clear_side(side);
        }
        crate::core::debug::note("error", format!("клавиша Win: {err}"));
    }
}

fn release(side: Side) {
    pause_hook();
    let _ = send(&[key(side_vk(side), true)]);
    let _ = resume_hook();
}

fn pause_hook() {
    let raw = {
        let mut slot = lock();
        let raw = slot.hook;
        slot.hook = 0;
        raw
    };
    if raw != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(raw as *mut std::ffi::c_void));
        }
    }
}

fn resume_hook() -> Result<(), String> {
    if !lock().block {
        return Ok(());
    }
    let hook = install()?;
    let mut slot = lock();
    if slot.block {
        slot.hook = hook.0 as isize;
        Ok(())
    } else {
        drop(slot);
        unsafe {
            let _ = UnhookWindowsHookEx(hook);
        }
        Ok(())
    }
}

fn side_vk(side: Side) -> VIRTUAL_KEY {
    match side {
        Side::Left => VK_LWIN,
        Side::Right => VK_RWIN,
    }
}

fn send(inputs: &[INPUT]) -> u32 {
    unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let flags = if up {
        KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
    } else {
        KEYEVENTF_EXTENDEDKEY
    };
    input(vk, flags)
}

fn key_plain(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let flags = if up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS::default()
    };
    input(vk, flags)
}

fn input(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{decide, Action, Side};

    #[test]
    fn tap_is_press_then_release() {
        assert_eq!(
            decide(0x5B, false, false, false, false),
            Action::Press(Side::Left)
        );
        assert_eq!(
            decide(0x5B, true, false, true, false),
            Action::Release(Side::Left)
        );
    }

    #[test]
    fn repeat_is_swallowed() {
        assert_eq!(decide(0x5B, false, false, true, false), Action::Swallow);
    }

    #[test]
    fn other_key_passes_while_win_is_held() {
        assert_eq!(decide(0x45, false, false, true, false), Action::Pass);
    }

    #[test]
    fn injected_win_is_left_alone() {
        assert_eq!(decide(0x5B, false, true, false, false), Action::Pass);
        assert_eq!(decide(0x5C, true, true, false, true), Action::Pass);
    }

    #[test]
    fn right_key_is_independent() {
        assert_eq!(
            decide(0x5C, false, false, true, false),
            Action::Press(Side::Right)
        );
        assert_eq!(
            decide(0x5C, true, false, true, true),
            Action::Release(Side::Right)
        );
    }

    #[test]
    fn stray_keyup_is_passed() {
        assert_eq!(decide(0x5B, true, false, false, false), Action::Pass);
    }
}
