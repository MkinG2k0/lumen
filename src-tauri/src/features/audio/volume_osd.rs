//! Замена системной полоски громкости Windows 11 на оверлей в стиле Lumen.
//!
//! Активна только при включённой настройке `audio_volume_osd` (по умолчанию выкл).
//! Перехватывает VK_VOLUME_UP / VK_VOLUME_DOWN / VK_VOLUME_MUTE через WH_KEYBOARD_LL
//! (и WM_APPCOMMAND на главном окне Lumen), меняет громкость напрямую через WASAPI
//! и показывает интерактивное окно `volume-osd` внизу по центру основного монитора.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalSize, Manager};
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
    CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW, SetWindowPos,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, HWND_TOPMOST,
    KBDLLHOOKSTRUCT, LLKHF_UP, MSG, PM_NOREMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    WH_KEYBOARD_LL, WM_APPCOMMAND, WM_HOTKEY, WM_KEYUP, WM_QUIT, WM_SYSKEYUP,
};

use super::{wasapi, with_audio};
use crate::core::models::{normalize_audio_volume_osd_side, normalize_audio_volume_osd_style};
use crate::core::state::{guard, AppState};
use crate::shell::window::{hide_popup_window, place_overlay, show_overlay_window, webview_power};

pub const VOLUME_OSD_WINDOW_LABEL: &str = "volume-osd";
pub const VOLUME_OSD_EVENT: &str = "volume-osd-show";
pub const VOLUME_OSD_HIDE_EVENT: &str = "volume-osd-hide";
pub const VOLUME_OSD_W: f64 = 256.0;
pub const VOLUME_OSD_H: f64 = 56.0;
pub const NOTCH_OSD_W: f64 = 44.0;
pub const NOTCH_OSD_H: f64 = 220.0;

const VOLUME_STEP: i8 = 2;
const HIDE_DELAY_MS: u32 = 1800;
const BOTTOM_MARGIN: u32 = 14;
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeOsdPayload {
    id: u64,
    volume: u8,
    muted: bool,
    fresh: bool,
    kind: String,
    label: String,
    style: String,
    side: String,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static HOOK_TID: AtomicU32 = AtomicU32::new(0);
static OSD_GEN: AtomicU64 = AtomicU64::new(0);
static OSD_IDLE_GEN: AtomicU64 = AtomicU64::new(0);
static OSD_OPEN_GEN: AtomicU64 = AtomicU64::new(0);
static OSD_WANT_SHOW: AtomicBool = AtomicBool::new(false);
static OSD_LOADED: AtomicBool = AtomicBool::new(false);
static OSD_HOVERED: AtomicBool = AtomicBool::new(false);

const OSD_IDLE_SLEEP: Duration = Duration::from_secs(5);
static MAIN_SUBCLASSED: AtomicBool = AtomicBool::new(false);
static LIFECYCLE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static ACTION_TX: OnceLock<Mutex<Option<Sender<VolumeAction>>>> = OnceLock::new();
static HOOK_DONE: OnceLock<Mutex<Option<Receiver<()>>>> = OnceLock::new();
static LAST_LAYOUT: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();
static LAST_PAYLOAD: OnceLock<Mutex<Option<VolumeOsdPayload>>> = OnceLock::new();

fn last_layout() -> &'static Mutex<Option<(String, String)>> {
    LAST_LAYOUT.get_or_init(|| Mutex::new(None))
}

fn last_payload() -> &'static Mutex<Option<VolumeOsdPayload>> {
    LAST_PAYLOAD.get_or_init(|| Mutex::new(None))
}

fn ensure_volume_osd_window(app: &AppHandle) -> Option<(tauri::WebviewWindow, bool)> {
    if let Some(existing) = app.get_webview_window(VOLUME_OSD_WINDOW_LABEL) {
        return Some((existing, false));
    }
    OSD_LOADED.store(false, Ordering::SeqCst);
    let built = tauri::WebviewWindowBuilder::new(
        app,
        VOLUME_OSD_WINDOW_LABEL,
        tauri::WebviewUrl::App("index.html?volume-osd=1".into()),
    )
    .title("Громкость")
    .inner_size(256.0, 56.0)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .always_on_top(true)
    .skip_taskbar(true)
    .focusable(false)
    .visible(false)
    .shadow(false)
    .disable_drag_drop_handler()
    .build()
    .ok()?;
    let _ = built.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
    let handle = app.clone();
    built.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_immediate(&handle);
        }
        tauri::WindowEvent::Destroyed => {
            OSD_LOADED.store(false, Ordering::SeqCst);
            OSD_WANT_SHOW.store(false, Ordering::SeqCst);
        }
        _ => {}
    });
    Some((built, true))
}

fn schedule_idle_destroy(app: &AppHandle, delay_ms: u64) {
    let gen = OSD_IDLE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(delay_ms));
        if OSD_IDLE_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        let target = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if OSD_IDLE_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            destroy_if_idle(&target);
        });
    });
}

pub fn on_volume_osd_ready(app: &AppHandle) {
    OSD_LOADED.store(true, Ordering::SeqCst);
    reveal_volume_osd_on_main(app, OSD_OPEN_GEN.load(Ordering::SeqCst));
}

fn reveal_volume_osd_on_main(app: &AppHandle, expected_gen: u64) {
    if !OSD_WANT_SHOW.load(Ordering::SeqCst) || OSD_OPEN_GEN.load(Ordering::SeqCst) != expected_gen {
        return;
    }
    let Some(window) = app.get_webview_window(VOLUME_OSD_WINDOW_LABEL) else {
        OSD_WANT_SHOW.store(false, Ordering::SeqCst);
        return;
    };
    OSD_WANT_SHOW.store(false, Ordering::SeqCst);
    let (style, side) = osd_appearance(app);
    let (width, height, position, margin) = osd_layout(&style, &side);
    show_overlay_window(&window);
    place_overlay(&window, width, height, position, "primary", margin);
}

pub fn destroy_if_idle(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(VOLUME_OSD_WINDOW_LABEL) {
        if !win.is_visible().unwrap_or(false) {
            OSD_LOADED.store(false, Ordering::SeqCst);
            OSD_WANT_SHOW.store(false, Ordering::SeqCst);
            OSD_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
            OSD_IDLE_GEN.fetch_add(1, Ordering::SeqCst);
            let _ = win.destroy();
        }
    }
}

#[tauri::command]
pub fn volume_osd_snapshot() -> Option<VolumeOsdPayload> {
    last_payload()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

fn osd_appearance(app: &AppHandle) -> (String, String) {
    if let Some(state) = app.try_state::<AppState>() {
        let prefs = guard(&state.prefs);
        return (
            normalize_audio_volume_osd_style(&prefs.audio_volume_osd_style),
            normalize_audio_volume_osd_side(&prefs.audio_volume_osd_side),
        );
    }
    ("bar".into(), "left".into())
}

fn osd_layout(style: &str, side: &str) -> (f64, f64, &'static str, u32) {
    if style == "notch" {
        match side {
            "right" => (NOTCH_OSD_W, NOTCH_OSD_H, "center-right", 0),
            "top" => (NOTCH_OSD_H, NOTCH_OSD_W, "top-center", 0),
            "bottom" => (NOTCH_OSD_H, NOTCH_OSD_W, "bottom-center", 0),
            _ => (NOTCH_OSD_W, NOTCH_OSD_H, "center-left", 0),
        }
    } else {
        (VOLUME_OSD_W, VOLUME_OSD_H, "bottom-center", BOTTOM_MARGIN)
    }
}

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
        schedule_idle_destroy(app, 80);
    }
}

pub fn hide_immediate(app: &AppHandle) {
    OSD_GEN.fetch_add(1, Ordering::SeqCst);
    OSD_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
    OSD_WANT_SHOW.store(false, Ordering::SeqCst);
    OSD_HOVERED.store(false, Ordering::SeqCst);
    let handle = app.clone();
    crate::shell::post_to_main(app, move || {
        hide_popup_window(&handle, VOLUME_OSD_WINDOW_LABEL);
    });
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
    present_kind(app, volume, muted, "volume", "");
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
    present_kind(app, volume, muted, "mic", "Микрофон");
}

fn present_kind(app: &AppHandle, volume: u8, muted: bool, kind: &str, label: &str) {
    let gen = OSD_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let (style, side) = osd_appearance(app);
    let handle = app.clone();
    let kind = kind.to_string();
    let label = label.to_string();
    crate::shell::post_to_main(app, move || {
        webview_power::cancel_idle_sleep(&OSD_IDLE_GEN);
        let Some((window, created)) = ensure_volume_osd_window(&handle) else {
            return;
        };
        webview_power::wake(&window);
        let warm = !created && OSD_LOADED.load(Ordering::SeqCst);
        let already_visible = window.is_visible().unwrap_or(false);
        let layout_changed = {
            let mut slot = last_layout()
                .lock()
                .unwrap_or_else(|err| err.into_inner());
            let next = Some((style.clone(), side.clone()));
            let changed = *slot != next;
            *slot = next;
            changed
        };
        let (width, height, position, margin) = osd_layout(&style, &side);
        let payload = VolumeOsdPayload {
            id: gen,
            volume,
            muted,
            fresh: !already_visible || layout_changed,
            kind,
            label,
            style,
            side,
        };
        *last_payload()
            .lock()
            .unwrap_or_else(|err| err.into_inner()) = Some(payload.clone());
        let _ = handle.emit_to(VOLUME_OSD_WINDOW_LABEL, VOLUME_OSD_EVENT, &payload);
        if !already_visible || layout_changed {
            OSD_HOVERED.store(false, Ordering::SeqCst);
            let _ = window.set_size(LogicalSize::new(width, height));
            place_overlay(&window, width, height, position, "primary", margin);
            if warm || already_visible {
                OSD_WANT_SHOW.store(false, Ordering::SeqCst);
                OSD_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
                if !already_visible {
                    show_overlay_window(&window);
                }
                place_overlay(&window, width, height, position, "primary", margin);
            } else {
                let open_gen = OSD_OPEN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                OSD_WANT_SHOW.store(true, Ordering::SeqCst);
                let fb_handle = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(400));
                    if OSD_OPEN_GEN.load(Ordering::SeqCst) != open_gen
                        || !OSD_WANT_SHOW.load(Ordering::SeqCst)
                    {
                        return;
                    }
                    let target = fb_handle.clone();
                    let _ = fb_handle.run_on_main_thread(move || {
                        reveal_volume_osd_on_main(&target, open_gen);
                    });
                });
            }
        } else if let Ok(foreign) = window.hwnd() {
            unsafe {
                let _ = SetWindowPos(
                    HWND(foreign.0),
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    });

    schedule_hide(app.clone(), gen);
}

fn schedule_hide(handle: AppHandle, gen: u64) {
    std::thread::spawn(move || {
        let tick = Duration::from_millis(50);
        'outer: loop {
            let mut elapsed = 0u32;
            while elapsed < HIDE_DELAY_MS {
                std::thread::sleep(tick);
                if OSD_GEN.load(Ordering::SeqCst) != gen {
                    return;
                }
                if !OSD_HOVERED.load(Ordering::SeqCst) {
                    elapsed = elapsed.saturating_add(50);
                }
            }
            if OSD_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            if osd_appearance(&handle).0 == "notch" {
                let _ = handle.emit_to(VOLUME_OSD_WINDOW_LABEL, VOLUME_OSD_HIDE_EVENT, gen);
                let retract_tick = Duration::from_millis(20);
                for _ in 0..10 {
                    std::thread::sleep(retract_tick);
                    if OSD_GEN.load(Ordering::SeqCst) != gen {
                        return;
                    }
                    if OSD_HOVERED.load(Ordering::SeqCst) {
                        continue 'outer;
                    }
                }
            }
            break;
        }
        let target = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if OSD_GEN.load(Ordering::SeqCst) == gen && !OSD_HOVERED.load(Ordering::SeqCst) {
                OSD_WANT_SHOW.store(false, Ordering::SeqCst);
                OSD_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
                hide_popup_window(&target, VOLUME_OSD_WINDOW_LABEL);
                if let Some(win) = target.get_webview_window(VOLUME_OSD_WINDOW_LABEL) {
                    webview_power::set_low_memory(&win, true);
                }
                webview_power::schedule_idle_sleep(
                    &target,
                    VOLUME_OSD_WINDOW_LABEL,
                    &OSD_IDLE_GEN,
                    OSD_IDLE_SLEEP,
                );
            }
        });
    });
}

#[tauri::command]
pub fn volume_osd_hover(hovered: bool) {
    OSD_HOVERED.store(hovered, Ordering::SeqCst);
}

#[tauri::command]
pub async fn volume_osd_set_level(
    app: AppHandle,
    level: u8,
    kind: Option<String>,
) -> Result<(), String> {
    let clamped = level.min(100);
    let is_mic = kind.as_deref() == Some("mic");
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if is_mic {
            with_audio(|| wasapi::write_mic_level(None, clamped))?;
        } else {
            with_audio(|| wasapi::write_level("master", clamped))?;
        }
        let gen = OSD_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let (style, side) = osd_appearance(&handle);
        let payload = VolumeOsdPayload {
            id: gen,
            volume: clamped,
            muted: false,
            fresh: false,
            kind: if is_mic { "mic".into() } else { "volume".into() },
            label: if is_mic { "Микрофон".into() } else { String::new() },
            style,
            side,
        };
        let _ = handle.emit_to(VOLUME_OSD_WINDOW_LABEL, VOLUME_OSD_EVENT, &payload);
        let _ = handle.emit("audio-changed", ());
        schedule_hide(handle, gen);
        Ok::<(), String>(())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn volume_osd_toggle_mute(
    app: AppHandle,
    kind: Option<String>,
) -> Result<(), String> {
    let is_mic = kind.as_deref() == Some("mic");
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (volume, muted) = if is_mic {
            with_audio(wasapi::toggle_default_mic_mute)?
        } else {
            with_audio(wasapi::toggle_master_mute)?
        };
        let gen = OSD_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let (style, side) = osd_appearance(&handle);
        let payload = VolumeOsdPayload {
            id: gen,
            volume,
            muted,
            fresh: false,
            kind: if is_mic { "mic".into() } else { "volume".into() },
            label: if is_mic { "Микрофон".into() } else { String::new() },
            style,
            side,
        };
        let _ = handle.emit_to(VOLUME_OSD_WINDOW_LABEL, VOLUME_OSD_EVENT, &payload);
        let _ = handle.emit("audio-changed", ());
        schedule_hide(handle, gen);
        Ok::<(), String>(())
    })
    .await
    .map_err(|err| err.to_string())?
}
