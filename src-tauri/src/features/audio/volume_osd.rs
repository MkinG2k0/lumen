//! Замена системной полоски громкости Windows 11 на оверлей в стиле Lumen.
//!
//! Активна только при включённой настройке `audio_volume_osd` (по умолчанию выкл).
//! Перехватывает VK_VOLUME_UP / VK_VOLUME_DOWN / VK_VOLUME_MUTE через WH_KEYBOARD_LL
//! (и WM_APPCOMMAND на главном окне Lumen), меняет громкость напрямую через WASAPI
//! и показывает интерактивное окно `volume-osd` внизу по центру основного монитора.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, VK_VOLUME_DOWN, VK_VOLUME_MUTE,
    VK_VOLUME_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, LLKHF_UP,
    MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WM_APPCOMMAND, WM_HOTKEY, WM_KEYUP, WM_QUIT, WM_SYSKEYUP,
};

use super::{wasapi, with_audio};
mod native;

const VOLUME_STEP: i8 = 2;
const MAIN_APPCOMMAND_SUBCLASS: usize = 0x4C55_4D56;

const APPCOMMAND_VOLUME_MUTE: u16 = 8;
const APPCOMMAND_VOLUME_DOWN: u16 = 9;
const APPCOMMAND_VOLUME_UP: u16 = 10;

const HOTKEY_VOL_UP: i32 = 0x5601;
const HOTKEY_VOL_DOWN: i32 = 0x5602;
const HOTKEY_VOL_MUTE: i32 = 0x5603;

#[derive(Debug, Clone, Copy)]
enum VolumeAction {
    Up,
    Down,
    ToggleMute,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static HOOK_TID: AtomicU32 = AtomicU32::new(0);
static MAIN_SUBCLASSED: AtomicBool = AtomicBool::new(false);
static LIFECYCLE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static ACTION_TX: OnceLock<Mutex<Option<Sender<VolumeAction>>>> = OnceLock::new();
static HOOK_DONE: OnceLock<Mutex<Option<Receiver<()>>>> = OnceLock::new();

fn lifecycle_lock() -> &'static Mutex<()> {
    LIFECYCLE_LOCK.get_or_init(|| Mutex::new(()))
}

fn action_slot() -> &'static Mutex<Option<Sender<VolumeAction>>> {
    ACTION_TX.get_or_init(|| Mutex::new(None))
}

fn hook_done_slot() -> &'static Mutex<Option<Receiver<()>>> {
    HOOK_DONE.get_or_init(|| Mutex::new(None))
}

fn stop_hook_and_worker() {
    let tid = HOOK_TID.swap(0, Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    let done_rx = hook_done_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(rx) = done_rx {
        let _ = rx.recv_timeout(Duration::from_millis(300));
    }
    if let Ok(mut slot) = action_slot().lock() {
        *slot = None;
    }
}

pub fn restore_on_exit() {
    let _guard = lifecycle_lock().lock().unwrap_or_else(|e| e.into_inner());
    ENABLED.store(false, Ordering::SeqCst);
    stop_hook_and_worker();
}

pub fn shutdown(app: &AppHandle) {
    restore_on_exit();
    hide_immediate(app);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn trigger_up() {
    send_action(VolumeAction::Up);
}

pub fn trigger_down() {
    send_action(VolumeAction::Down);
}

pub fn trigger_mute() {
    send_action(VolumeAction::ToggleMute);
}

fn send_action(action: VolumeAction) {
    if let Ok(slot) = action_slot().try_lock() {
        if let Some(ref tx) = *slot {
            let _ = tx.send(action);
        }
    }
}

pub fn set_enabled(app: &AppHandle, enabled: bool) {
    let _guard = lifecycle_lock().lock().unwrap_or_else(|e| e.into_inner());
    ENABLED.store(enabled, Ordering::SeqCst);

    if enabled {
        ensure_main_appcommand_subclass(app);
        if HOOK_TID.load(Ordering::SeqCst) == 0 {
            start_hook_and_worker(app.clone());
        }
    } else {
        stop_hook_and_worker();
        hide_immediate(app);
    }
}

pub fn hide_immediate(app: &AppHandle) {
    native::dismiss(app);
}

fn ensure_main_appcommand_subclass(app: &AppHandle) {
    if MAIN_SUBCLASSED.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    crate::shell::post_to_main(app, move || {
        let Some(main_win) = handle.get_webview_window("main") else {
            MAIN_SUBCLASSED.store(false, Ordering::SeqCst);
            return;
        };
        let Ok(foreign) = main_win.hwnd() else {
            MAIN_SUBCLASSED.store(false, Ordering::SeqCst);
            return;
        };
        unsafe {
            let _ = SetWindowSubclass(
                HWND(foreign.0),
                Some(main_appcommand_proc),
                MAIN_APPCOMMAND_SUBCLASS,
                0,
            );
        }
    });
}

unsafe extern "system" fn main_appcommand_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_APPCOMMAND && ENABLED.load(Ordering::Relaxed) {
        let cmd = (((lparam.0 as usize) >> 16) & 0x0FFF) as u16;
        let action = match cmd {
            APPCOMMAND_VOLUME_UP => Some(VolumeAction::Up),
            APPCOMMAND_VOLUME_DOWN => Some(VolumeAction::Down),
            APPCOMMAND_VOLUME_MUTE => Some(VolumeAction::ToggleMute),
            _ => None,
        };
        if let Some(action) = action {
            send_action(action);
            return LRESULT(1);
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

fn start_hook_and_worker(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<VolumeAction>();
    if let Ok(mut slot) = action_slot().lock() {
        *slot = Some(tx);
    }

    let worker_app = app.clone();
    std::thread::spawn(move || {
        while let Ok(action) = rx.recv() {
            if !ENABLED.load(Ordering::Relaxed) {
                break;
            }
            let result = with_audio(|| match action {
                VolumeAction::Up => wasapi::step_master(VOLUME_STEP),
                VolumeAction::Down => wasapi::step_master(-VOLUME_STEP),
                VolumeAction::ToggleMute => wasapi::toggle_master_mute(),
            });
            if let Ok((volume, muted)) = result {
                present(&worker_app, volume, muted);
                let _ = worker_app.emit("audio-changed", ());
                super::popup::refresh_if_open(&worker_app);
            }
        }
    });

    let (ready_tx, ready_rx) = mpsc::channel::<u32>();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    if let Ok(mut slot) = hook_done_slot().lock() {
        *slot = Some(done_rx);
    }

    std::thread::spawn(move || {
        let _done_signal = done_tx;
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let tid = GetCurrentThreadId();
            HOOK_TID.store(tid, Ordering::SeqCst);
            let _ = ready_tx.send(tid);

            let hmod = GetModuleHandleW(None).ok().map(Into::into);
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), hmod, 0).ok();
            let hk_up = RegisterHotKey(
                None,
                HOTKEY_VOL_UP,
                HOT_KEY_MODIFIERS(0),
                VK_VOLUME_UP.0 as u32,
            )
            .is_ok();
            let hk_down = RegisterHotKey(
                None,
                HOTKEY_VOL_DOWN,
                HOT_KEY_MODIFIERS(0),
                VK_VOLUME_DOWN.0 as u32,
            )
            .is_ok();
            let hk_mute = RegisterHotKey(
                None,
                HOTKEY_VOL_MUTE,
                HOT_KEY_MODIFIERS(0),
                VK_VOLUME_MUTE.0 as u32,
            )
            .is_ok();

            if hook.is_none() && !hk_up && !hk_down && !hk_mute {
                HOOK_TID
                    .compare_exchange(tid, 0, Ordering::SeqCst, Ordering::SeqCst)
                    .ok();
                return;
            }

            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_HOTKEY && ENABLED.load(Ordering::Relaxed) {
                    match msg.wParam.0 as i32 {
                        HOTKEY_VOL_UP => send_action(VolumeAction::Up),
                        HOTKEY_VOL_DOWN => send_action(VolumeAction::Down),
                        HOTKEY_VOL_MUTE => send_action(VolumeAction::ToggleMute),
                        _ => {}
                    }
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if hk_up {
                let _ = UnregisterHotKey(None, HOTKEY_VOL_UP);
            }
            if hk_down {
                let _ = UnregisterHotKey(None, HOTKEY_VOL_DOWN);
            }
            if hk_mute {
                let _ = UnregisterHotKey(None, HOTKEY_VOL_MUTE);
            }
            if let Some(h) = hook {
                let _ = UnhookWindowsHookEx(h);
            }
            HOOK_TID
                .compare_exchange(tid, 0, Ordering::SeqCst, Ordering::SeqCst)
                .ok();
        }
    });

    let _ = ready_rx.recv_timeout(Duration::from_millis(500));
}

unsafe extern "system" fn hook_proc(code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    if code == 0 && ENABLED.load(Ordering::Relaxed) {
        let info = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
        let vk = info.vkCode;
        let is_volume_key = vk == VK_VOLUME_UP.0 as u32
            || vk == VK_VOLUME_DOWN.0 as u32
            || vk == VK_VOLUME_MUTE.0 as u32;

        if is_volume_key {
            let msg = w_param.0 as u32;
            let is_up = (info.flags.0 & LLKHF_UP.0) != 0 || msg == WM_KEYUP || msg == WM_SYSKEYUP;
            if !is_up {
                let action = if vk == VK_VOLUME_UP.0 as u32 {
                    VolumeAction::Up
                } else if vk == VK_VOLUME_DOWN.0 as u32 {
                    VolumeAction::Down
                } else {
                    VolumeAction::ToggleMute
                };
                send_action(action);
            }
            return LRESULT(1);
        }
    }
    CallNextHookEx(Some(HHOOK::default()), code, w_param, l_param)
}

fn present(app: &AppHandle, volume: u8, muted: bool) {
    if is_enabled() {
        native::present(app, volume, muted, false);
    }
}

pub fn preview(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        let (volume, muted) = with_audio(|| -> Result<(u8, bool), String> {
            let dev = wasapi::default_render()?;
            Ok(wasapi::master_level(&dev))
        })
        .unwrap_or((50, false));
        present(&handle, volume, muted);
    });
}

pub fn present_mic(app: &AppHandle, volume: u8, muted: bool) {
    native::present(app, volume, muted, true);
}
