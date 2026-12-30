//! Глобальный low-level хук для режима «удерживай Alt+Space, чтобы диктовать».
//!
//! Хук ставится только когда фича `dictation` активна и сочетание задано.
//! При выключении фичи, очистке хоткея или выходе из Lumen хук гарантированно снимается.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use tauri::AppHandle;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, LLKHF_INJECTED, LLKHF_LOWER_IL_INJECTED, LLKHF_UP, MSG, PM_NOREMOVE,
    WH_KEYBOARD_LL, WM_APP, WM_KEYUP, WM_SYSKEYUP,
};

const WM_WAKE: u32 = WM_APP + 1;
const DUMMY_VK: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
pub(super) const SELF_TAG: usize = 0x4C55_4D44; // "LUMD"
const TAP_MAX_HOLD_MS: u64 = 380;
const DOUBLE_TAP_GAP_MS: u64 = 450;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldBinding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ModState {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HoldDecision {
    Pass,
    Swallow,
    Start {
        locked: bool,
        suppress_alt_menu: bool,
    },
    End {
        swallow: bool,
        suppress_alt_menu: bool,
    },
    Cancel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum HoldMode {
    #[default]
    Idle,
    Held {
        started_ms: u64,
    },
    Locked,
}

#[derive(Clone, Copy, Debug, Default)]
struct HoldChordMachine {
    mode: HoldMode,
    swallowed_vk: Option<u32>,
    last_tap_end_ms: Option<u64>,
}

impl HoldChordMachine {
    fn reset(&mut self) {
        self.mode = HoldMode::Idle;
        self.swallowed_vk = None;
        self.last_tap_end_ms = None;
    }

    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        binding: Option<HoldBinding>,
        vk: u32,
        is_up: bool,
        injected: bool,
        mods: ModState,
        double_tap_lock: bool,
        now_ms: u64,
    ) -> HoldDecision {
        if injected {
            return HoldDecision::Pass;
        }
        let Some(b) = binding else {
            self.reset();
            return HoldDecision::Pass;
        };

        let matched = vk == b.vk
            && mods.ctrl == b.ctrl
            && mods.alt == b.alt
            && mods.shift == b.shift
            && mods.win == b.win;

        match self.mode {
            HoldMode::Idle => {
                if is_up {
                    if self.swallowed_vk == Some(vk) {
                        self.swallowed_vk = None;
                        if self.last_tap_end_ms.is_some() {
                            self.last_tap_end_ms = Some(now_ms);
                        }
                        return HoldDecision::Swallow;
                    }
                    return HoldDecision::Pass;
                }
                if self.swallowed_vk == Some(vk) {
                    return HoldDecision::Swallow;
                }
                if matched {
                    let is_double_tap = double_tap_lock
                        && self
                            .last_tap_end_ms
                            .is_some_and(|t| now_ms.saturating_sub(t) <= DOUBLE_TAP_GAP_MS);
                    self.swallowed_vk = Some(vk);
                    self.last_tap_end_ms = None;
                    if is_double_tap {
                        self.mode = HoldMode::Locked;
                        return HoldDecision::Start {
                            locked: true,
                            suppress_alt_menu: b.alt,
                        };
                    }
                    self.mode = HoldMode::Held { started_ms: now_ms };
                    return HoldDecision::Start {
                        locked: false,
                        suppress_alt_menu: b.alt,
                    };
                }
                HoldDecision::Pass
            }
            HoldMode::Held { started_ms } => {
                if !is_up && vk == u32::from(VK_ESCAPE.0) {
                    self.mode = HoldMode::Idle;
                    self.last_tap_end_ms = None;
                    return HoldDecision::Cancel;
                }
                if !is_up && vk == b.vk {
                    return HoldDecision::Swallow;
                }
                if is_up && vk == b.vk {
                    self.mode = HoldMode::Idle;
                    self.swallowed_vk = None;
                    self.last_tap_end_ms = (double_tap_lock
                        && now_ms.saturating_sub(started_ms) <= TAP_MAX_HOLD_MS)
                        .then_some(now_ms);
                    return HoldDecision::End {
                        swallow: true,
                        suppress_alt_menu: false,
                    };
                }
                if is_up && required_modifier_released(b, vk, mods) {
                    // Keep swallowed_vk so trailing trigger auto-repeat or key-up does not emit a character.
                    self.mode = HoldMode::Idle;
                    self.last_tap_end_ms = (double_tap_lock
                        && now_ms.saturating_sub(started_ms) <= TAP_MAX_HOLD_MS)
                        .then_some(now_ms);
                    return HoldDecision::End {
                        swallow: false,
                        suppress_alt_menu: false,
                    };
                }
                HoldDecision::Pass
            }
            HoldMode::Locked => {
                if !is_up && vk == u32::from(VK_ESCAPE.0) {
                    self.mode = HoldMode::Idle;
                    self.last_tap_end_ms = None;
                    return HoldDecision::Cancel;
                }
                if self.swallowed_vk == Some(vk) {
                    if is_up {
                        self.swallowed_vk = None;
                    }
                    return HoldDecision::Swallow;
                }
                if !is_up && matched {
                    self.mode = HoldMode::Idle;
                    self.swallowed_vk = Some(vk);
                    self.last_tap_end_ms = None;
                    return HoldDecision::End {
                        swallow: true,
                        suppress_alt_menu: b.alt,
                    };
                }
                HoldDecision::Pass
            }
        }
    }
}

fn required_modifier_released(b: HoldBinding, vk: u32, mods: ModState) -> bool {
    if b.alt && is_alt_vk(vk) && !mods.alt {
        return true;
    }
    if b.ctrl && is_ctrl_vk(vk) && !mods.ctrl {
        return true;
    }
    if b.shift && is_shift_vk(vk) && !mods.shift {
        return true;
    }
    if b.win && is_win_vk(vk) && !mods.win {
        return true;
    }
    false
}

fn is_alt_vk(vk: u32) -> bool {
    vk == u32::from(VK_LMENU.0) || vk == u32::from(VK_RMENU.0) || vk == u32::from(VK_MENU.0)
}

fn is_ctrl_vk(vk: u32) -> bool {
    vk == u32::from(VK_LCONTROL.0)
        || vk == u32::from(VK_RCONTROL.0)
        || vk == u32::from(VK_CONTROL.0)
}

fn is_shift_vk(vk: u32) -> bool {
    vk == u32::from(VK_LSHIFT.0) || vk == u32::from(VK_RSHIFT.0) || vk == u32::from(VK_SHIFT.0)
}

fn is_win_vk(vk: u32) -> bool {
    vk == u32::from(VK_LWIN.0) || vk == u32::from(VK_RWIN.0)
}

enum Cmd {
    Sync { ack: Sender<Result<(), String>> },
    Stop { ack: Sender<()> },
}

enum EventMsg {
    Start {
        locked: bool,
        suppress_alt_menu: bool,
    },
    End {
        suppress_alt_menu: bool,
    },
    Cancel,
}

static HAS_BINDING: AtomicBool = AtomicBool::new(false);
static HOLD_ACTIVE: AtomicBool = AtomicBool::new(false);
static INJECTING: AtomicBool = AtomicBool::new(false);
static DOUBLE_TAP_LOCK: AtomicBool = AtomicBool::new(true);
static RESET_SEQ: AtomicU64 = AtomicU64::new(0);
static HOOK: AtomicIsize = AtomicIsize::new(0);
static HOOK_TID: AtomicU32 = AtomicU32::new(0);
static CLOCK_ORIGIN: OnceLock<Instant> = OnceLock::new();
static BINDING: Mutex<Option<HoldBinding>> = Mutex::new(None);
static APP_HANDLE: Mutex<Option<AppHandle>> = Mutex::new(None);
static TX: OnceLock<Sender<Cmd>> = OnceLock::new();
static EV_TX: OnceLock<Sender<EventMsg>> = OnceLock::new();
static START_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    static LOCAL_BINDING: Cell<Option<HoldBinding>> = const { Cell::new(None) };
    static LOCAL_RESET_SEQ: Cell<u64> = const { Cell::new(0) };
    static MACHINE: RefCell<HoldChordMachine> = RefCell::new(HoldChordMachine::default());
}

fn monotonic_ms() -> u64 {
    let origin = CLOCK_ORIGIN.get_or_init(Instant::now);
    origin.elapsed().as_millis() as u64
}

pub fn set_double_tap_lock(enabled: bool) {
    DOUBLE_TAP_LOCK.store(enabled, Ordering::Release);
}

pub(super) fn reset_state() {
    HOLD_ACTIVE.store(false, Ordering::Release);
    RESET_SEQ.fetch_add(1, Ordering::AcqRel);
}

pub(super) fn set_injecting(active: bool) {
    INJECTING.store(active, Ordering::Release);
}

/// Проверяет, что сессия удержания всё ещё активна.
///
/// ВАЖНО: нельзя вызывать `GetAsyncKeyState(binding.vk)` для основной клавиши (например `Space`),
/// потому что наш `WH_KEYBOARD_LL` хук глотает её `WM_KEYDOWN` (`LRESULT(1)`), и Windows не
/// обновляет таблицу состояния для поглощённой клавиши (`GetAsyncKeyState` всегда возвращает 0).
/// Проверяем атомарный флаг хука + состояние непоглощённых модификаторов (`Alt`/`Ctrl`/`Shift`).
pub(super) fn is_hold_still_active(binding: HoldBinding) -> bool {
    if INJECTING.load(Ordering::Acquire) {
        return true;
    }
    if !HOLD_ACTIVE.load(Ordering::Acquire) {
        return false;
    }
    unsafe {
        if binding.alt
            && GetAsyncKeyState(i32::from(VK_MENU.0)) >= 0
            && GetAsyncKeyState(i32::from(VK_LMENU.0)) >= 0
            && GetAsyncKeyState(i32::from(VK_RMENU.0)) >= 0
        {
            return false;
        }
        if binding.ctrl
            && GetAsyncKeyState(i32::from(VK_CONTROL.0)) >= 0
            && GetAsyncKeyState(i32::from(VK_LCONTROL.0)) >= 0
            && GetAsyncKeyState(i32::from(VK_RCONTROL.0)) >= 0
        {
            return false;
        }
        if binding.shift
            && GetAsyncKeyState(i32::from(VK_SHIFT.0)) >= 0
            && GetAsyncKeyState(i32::from(VK_LSHIFT.0)) >= 0
            && GetAsyncKeyState(i32::from(VK_RSHIFT.0)) >= 0
        {
            return false;
        }
        true
    }
}

pub fn sync(app: &AppHandle, binding: Option<HoldBinding>) -> Result<(), String> {
    {
        *APP_HANDLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(app.clone());
        *BINDING.lock().unwrap_or_else(|e| e.into_inner()) = binding;
    }
    let need = binding.is_some();
    HAS_BINDING.store(need, Ordering::SeqCst);
    if !need && TX.get().is_none() {
        return Ok(());
    }
    let tx = ensure_threads()?;
    let (ack_tx, ack_rx) = mpsc::channel();
    tx.send(Cmd::Sync { ack: ack_tx })
        .map_err(|_| "Поток хоткея диктовки остановился".to_string())?;
    wake();
    let res = ack_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "Хук диктовки не ответил".to_string())?;
    if need && res.is_ok() {
        crate::shell::guardian::install_exit_handlers();
    }
    res
}

pub fn restore_on_exit() {
    HAS_BINDING.store(false, Ordering::SeqCst);
    HOLD_ACTIVE.store(false, Ordering::Release);
    *BINDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let raw = HOOK.swap(0, Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(raw as *mut std::ffi::c_void));
        }
    }
}

pub fn shutdown() {
    restore_on_exit();
    let Some(tx) = TX.get() else {
        return;
    };
    let (ack_tx, ack_rx) = mpsc::channel();
    if tx.send(Cmd::Stop { ack: ack_tx }).is_ok() {
        wake();
        let _ = ack_rx.recv_timeout(Duration::from_millis(250));
    }
}

fn ensure_threads() -> Result<Sender<Cmd>, String> {
    let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tx) = TX.get() {
        return Ok(tx.clone());
    }
    let (ev_tx, ev_rx) = mpsc::channel();
    thread::Builder::new()
        .name("lumen-dictation-hk-ev".into())
        .spawn(move || dispatch_loop(ev_rx))
        .map_err(|e| format!("Поток событий диктовки не запустился: {e}"))?;
    let _ = EV_TX.set(ev_tx);

    let (tx, rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    thread::Builder::new()
        .name("lumen-dictation-hk".into())
        .spawn(move || hook_pump(rx, ready_tx))
        .map_err(|e| format!("Поток хука диктовки не запустился: {e}"))?;
    let tid = ready_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "Поток хука диктовки не инициализировался".to_string())?;
    HOOK_TID.store(tid, Ordering::Release);
    let _ = TX.set(tx.clone());
    Ok(tx)
}

fn dispatch_loop(rx: Receiver<EventMsg>) {
    while let Ok(ev) = rx.recv() {
        match ev {
            EventMsg::Start {
                locked,
                suppress_alt_menu,
            } => {
                if suppress_alt_menu {
                    suppress_menu_key();
                }
                if let Some(app) = APP_HANDLE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                {
                    super::on_hold_start(&app, locked);
                }
            }
            EventMsg::End { suppress_alt_menu } => {
                if suppress_alt_menu {
                    suppress_menu_key();
                }
                if let Some(app) = APP_HANDLE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                {
                    super::on_hold_end(&app);
                }
            }
            EventMsg::Cancel => {
                if let Some(app) = APP_HANDLE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                {
                    super::on_hold_cancel(&app);
                }
            }
        }
    }
}

fn suppress_menu_key() {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: DUMMY_VK,
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS::default(),
                    time: 0,
                    dwExtraInfo: SELF_TAG,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: DUMMY_VK,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: SELF_TAG,
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn wake() {
    let tid = HOOK_TID.load(Ordering::Acquire);
    if tid == 0 {
        return;
    }
    unsafe {
        let _ = PostThreadMessageW(tid, WM_WAKE, WPARAM(0), LPARAM(0));
    }
}

fn hook_pump(rx: Receiver<Cmd>, ready_tx: Sender<u32>) {
    let tid = unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    HOOK_TID.store(tid, Ordering::Release);
    let _ = ready_tx.send(tid);
    if drain_cmds(&rx) {
        HOOK_TID.store(0, Ordering::Release);
        return;
    }
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_WAKE {
                if drain_cmds(&rx) {
                    break;
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    HOOK_TID.store(0, Ordering::Release);
}

fn drain_cmds(rx: &Receiver<Cmd>) -> bool {
    while let Ok(cmd) = rx.try_recv() {
        match cmd {
            Cmd::Sync { ack } => {
                let _ = ack.send(apply_on_thread());
            }
            Cmd::Stop { ack } => {
                LOCAL_BINDING.with(|c| c.set(None));
                MACHINE.with(|m| m.borrow_mut().reset());
                unhook_only();
                let _ = ack.send(());
                return true;
            }
        }
    }
    false
}

fn unhook_only() {
    HOLD_ACTIVE.store(false, Ordering::Release);
    let raw = HOOK.swap(0, Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(raw as *mut std::ffi::c_void));
        }
    }
}

fn apply_on_thread() -> Result<(), String> {
    let binding = *BINDING.lock().unwrap_or_else(|e| e.into_inner());
    LOCAL_BINDING.with(|c| c.set(binding));
    MACHINE.with(|m| m.borrow_mut().reset());
    HOLD_ACTIVE.store(false, Ordering::Release);
    if binding.is_some() {
        if HOOK.load(Ordering::SeqCst) != 0 {
            return Ok(());
        }
        let instance = unsafe { GetModuleHandleW(None).map_err(|e| e.to_string())? };
        let hook = unsafe {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(instance.into()), 0)
                .map_err(|e| format!("Хук диктовки не встал: {e}"))?
        };
        if HAS_BINDING.load(Ordering::SeqCst) {
            HOOK.store(hook.0 as isize, Ordering::SeqCst);
        } else {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
        return Ok(());
    }
    unhook_only();
    Ok(())
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 || lparam.0 == 0 || !HAS_BINDING.load(Ordering::Acquire) {
        return CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam);
    }
    let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    if info.dwExtraInfo == SELF_TAG {
        return CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam);
    }
    let binding = LOCAL_BINDING.with(Cell::get);
    let Some(b) = binding else {
        return CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam);
    };

    let seq = RESET_SEQ.load(Ordering::Acquire);
    LOCAL_RESET_SEQ.with(|local| {
        if local.get() != seq {
            local.set(seq);
            MACHINE.with(|m| m.borrow_mut().reset());
        }
    });

    let vk = info.vkCode;
    let is_up = matches!(wparam.0 as u32, WM_KEYUP | WM_SYSKEYUP) || info.flags.contains(LLKHF_UP);
    let injected =
        info.flags.contains(LLKHF_INJECTED) || info.flags.contains(LLKHF_LOWER_IL_INJECTED);

    let mode = MACHINE.with(|m| m.borrow().mode);
    let active = mode != HoldMode::Idle;
    let swallowed = MACHINE.with(|m| m.borrow().swallowed_vk == Some(vk));
    let relevant = vk == b.vk
        || (active && vk == u32::from(VK_ESCAPE.0))
        || swallowed
        || (matches!(mode, HoldMode::Held { .. })
            && (is_alt_vk(vk) || is_ctrl_vk(vk) || is_shift_vk(vk) || is_win_vk(vk)));
    if !relevant {
        return CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam);
    }

    let alt_down = info.flags.contains(LLKHF_ALTDOWN) || GetAsyncKeyState(i32::from(VK_MENU.0)) < 0;
    let ctrl_down = GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0;
    let shift_down = GetAsyncKeyState(i32::from(VK_SHIFT.0)) < 0;
    let win_down = GetAsyncKeyState(i32::from(VK_LWIN.0)) < 0
        || GetAsyncKeyState(i32::from(VK_RWIN.0)) < 0;
    let mods = ModState {
        ctrl: if is_up && is_ctrl_vk(vk) {
            let l = vk != u32::from(VK_LCONTROL.0) && GetAsyncKeyState(i32::from(VK_LCONTROL.0)) < 0;
            let r = vk != u32::from(VK_RCONTROL.0) && GetAsyncKeyState(i32::from(VK_RCONTROL.0)) < 0;
            l || r
        } else {
            ctrl_down
        },
        alt: if is_up && is_alt_vk(vk) {
            let l = vk != u32::from(VK_LMENU.0) && GetAsyncKeyState(i32::from(VK_LMENU.0)) < 0;
            let r = vk != u32::from(VK_RMENU.0) && GetAsyncKeyState(i32::from(VK_RMENU.0)) < 0;
            l || r
        } else {
            alt_down
        },
        shift: if is_up && is_shift_vk(vk) {
            let l = vk != u32::from(VK_LSHIFT.0) && GetAsyncKeyState(i32::from(VK_LSHIFT.0)) < 0;
            let r = vk != u32::from(VK_RSHIFT.0) && GetAsyncKeyState(i32::from(VK_RSHIFT.0)) < 0;
            l || r
        } else {
            shift_down
        },
        win: if is_up && is_win_vk(vk) {
            let l = vk != u32::from(VK_LWIN.0) && GetAsyncKeyState(i32::from(VK_LWIN.0)) < 0;
            let r = vk != u32::from(VK_RWIN.0) && GetAsyncKeyState(i32::from(VK_RWIN.0)) < 0;
            l || r
        } else {
            win_down
        },
    };

    let double_tap = DOUBLE_TAP_LOCK.load(Ordering::Acquire);
    let now_ms = monotonic_ms();
    let decision =
        MACHINE.with(|m| m.borrow_mut().step(Some(b), vk, is_up, injected, mods, double_tap, now_ms));
    match decision {
        HoldDecision::Pass => CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam),
        HoldDecision::Swallow => LRESULT(1),
        HoldDecision::Start {
            locked,
            suppress_alt_menu,
        } => {
            HOLD_ACTIVE.store(true, Ordering::Release);
            if let Some(tx) = EV_TX.get() {
                let _ = tx.send(EventMsg::Start {
                    locked,
                    suppress_alt_menu,
                });
            }
            LRESULT(1)
        }
        HoldDecision::End {
            swallow,
            suppress_alt_menu,
        } => {
            HOLD_ACTIVE.store(false, Ordering::Release);
            if let Some(tx) = EV_TX.get() {
                let _ = tx.send(EventMsg::End { suppress_alt_menu });
            }
            if swallow {
                LRESULT(1)
            } else {
                CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam)
            }
        }
        HoldDecision::Cancel => {
            HOLD_ACTIVE.store(false, Ordering::Release);
            if let Some(tx) = EV_TX.get() {
                let _ = tx.send(EventMsg::Cancel);
            }
            LRESULT(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alt_space() -> HoldBinding {
        HoldBinding {
            ctrl: false,
            alt: true,
            shift: false,
            win: false,
            vk: 0x20,
        }
    }

    #[test]
    fn start_repeat_and_release_space_first() {
        let b = Some(alt_space());
        let mut m = HoldChordMachine::default();
        let alt = ModState {
            alt: true,
            ..ModState::default()
        };

        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 100),
            HoldDecision::Start {
                locked: false,
                suppress_alt_menu: true
            }
        );
        // OS auto-repeat while held is swallowed.
        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 250),
            HoldDecision::Swallow
        );
        // Release Space -> End, swallowed so no stray space is typed.
        assert_eq!(
            m.step(b, 0x20, true, false, alt, true, 800),
            HoldDecision::End {
                swallow: true,
                suppress_alt_menu: false
            }
        );
        // Subsequent plain Space passes through.
        assert_eq!(
            m.step(b, 0x20, false, false, ModState::default(), true, 900),
            HoldDecision::Pass
        );
    }

    #[test]
    fn release_alt_before_space_never_swallows_alt_and_blocks_trailing_space() {
        let b = Some(alt_space());
        let mut m = HoldChordMachine::default();
        let alt = ModState {
            alt: true,
            ..ModState::default()
        };
        let none = ModState::default();

        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 100),
            HoldDecision::Start {
                locked: false,
                suppress_alt_menu: true
            }
        );
        // Releasing Alt stops dictation but lets WM_KEYUP(VK_LMENU) pass through.
        assert_eq!(
            m.step(b, u32::from(VK_LMENU.0), true, false, none, true, 800),
            HoldDecision::End {
                swallow: false,
                suppress_alt_menu: false
            }
        );
        // Trailing Space auto-repeat and key-up are swallowed until Space lifts.
        assert_eq!(
            m.step(b, 0x20, false, false, none, true, 820),
            HoldDecision::Swallow
        );
        assert_eq!(
            m.step(b, 0x20, true, false, none, true, 850),
            HoldDecision::Swallow
        );
        // Next plain Space works normally.
        assert_eq!(
            m.step(b, 0x20, false, false, none, true, 900),
            HoldDecision::Pass
        );
    }

    #[test]
    fn escape_cancels_active_hold_and_swallows_remaining_trigger() {
        let b = Some(alt_space());
        let mut m = HoldChordMachine::default();
        let alt = ModState {
            alt: true,
            ..ModState::default()
        };

        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 100),
            HoldDecision::Start {
                locked: false,
                suppress_alt_menu: true
            }
        );
        assert_eq!(
            m.step(b, u32::from(VK_ESCAPE.0), false, false, alt, true, 200),
            HoldDecision::Cancel
        );
        assert_eq!(
            m.step(b, 0x20, true, false, alt, true, 260),
            HoldDecision::Swallow
        );
    }

    #[test]
    fn injected_and_mismatched_modifiers_pass_through() {
        let b = Some(alt_space());
        let mut m = HoldChordMachine::default();
        let alt = ModState {
            alt: true,
            ..ModState::default()
        };
        let ctrl_alt = ModState {
            ctrl: true,
            alt: true,
            ..ModState::default()
        };
        assert_eq!(
            m.step(b, 0x20, false, true, alt, true, 100),
            HoldDecision::Pass
        );
        assert_eq!(
            m.step(b, 0x20, false, false, ctrl_alt, true, 100),
            HoldDecision::Pass
        );
        assert_eq!(
            m.step(b, 0x20, false, false, ModState::default(), true, 100),
            HoldDecision::Pass
        );
        assert_eq!(
            m.step(None, 0x20, false, false, alt, true, 100),
            HoldDecision::Pass
        );
    }

    #[test]
    fn double_tap_locks_and_third_press_finishes() {
        let b = Some(alt_space());
        let mut m = HoldChordMachine::default();
        let alt = ModState {
            alt: true,
            ..ModState::default()
        };
        let none = ModState::default();

        // Tap 1: quick press + release (100ms).
        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 1000),
            HoldDecision::Start {
                locked: false,
                suppress_alt_menu: true
            }
        );
        assert_eq!(
            m.step(b, 0x20, true, false, alt, true, 1100),
            HoldDecision::End {
                swallow: true,
                suppress_alt_menu: false
            }
        );

        // Tap 2 within 450ms -> locks hands-free!
        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 1280),
            HoldDecision::Start {
                locked: true,
                suppress_alt_menu: true
            }
        );
        // Auto-repeat and release of tap 2 keys stay locked without ending.
        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 1320),
            HoldDecision::Swallow
        );
        assert_eq!(
            m.step(b, 0x20, true, false, alt, true, 1360),
            HoldDecision::Swallow
        );
        assert_eq!(
            m.step(b, u32::from(VK_LMENU.0), true, false, none, true, 1400),
            HoldDecision::Pass
        );
        // Plain space while locked passes through.
        assert_eq!(
            m.step(b, 0x20, false, false, none, true, 2000),
            HoldDecision::Pass
        );

        // Press Alt+Space again -> ends locked dictation and suppresses Alt menu!
        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 5000),
            HoldDecision::End {
                swallow: true,
                suppress_alt_menu: true
            }
        );
        // Release of stop press is swallowed and does NOT count as tap 1.
        assert_eq!(
            m.step(b, 0x20, true, false, alt, true, 5080),
            HoldDecision::Swallow
        );
        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 5200),
            HoldDecision::Start {
                locked: false,
                suppress_alt_menu: true
            }
        );
    }

    #[test]
    fn double_tap_respects_setting_and_long_holds_do_not_lock() {
        let b = Some(alt_space());
        let mut m = HoldChordMachine::default();
        let alt = ModState {
            alt: true,
            ..ModState::default()
        };

        // Disabled double_tap_lock: quick double tap stays normal hold.
        assert_eq!(
            m.step(b, 0x20, false, false, alt, false, 1000),
            HoldDecision::Start {
                locked: false,
                suppress_alt_menu: true
            }
        );
        assert_eq!(
            m.step(b, 0x20, true, false, alt, false, 1080),
            HoldDecision::End {
                swallow: true,
                suppress_alt_menu: false
            }
        );
        assert_eq!(
            m.step(b, 0x20, false, false, alt, false, 1200),
            HoldDecision::Start {
                locked: false,
                suppress_alt_menu: true
            }
        );
        assert_eq!(
            m.step(b, 0x20, true, false, alt, false, 2000),
            HoldDecision::End {
                swallow: true,
                suppress_alt_menu: false
            }
        );

        // Enabled double_tap_lock, but previous press was a long hold (800ms > 380ms):
        // pressing again right after does NOT lock.
        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 3000),
            HoldDecision::Start {
                locked: false,
                suppress_alt_menu: true
            }
        );
        assert_eq!(
            m.step(b, 0x20, true, false, alt, true, 3900),
            HoldDecision::End {
                swallow: true,
                suppress_alt_menu: false
            }
        );
        assert_eq!(
            m.step(b, 0x20, false, false, alt, true, 4050),
            HoldDecision::Start {
                locked: false,
                suppress_alt_menu: true
            }
        );
    }
}
