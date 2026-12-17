//! Клавиша Win не открывает стандартное меню «Пуск», пока включено кастомное,
//! а также перехватывает сочетания Win+клавиша для зон (потому что Win+стрелки
//! зарезервированы Windows Explorer и не регистрируются через RegisterHotKey).
//!
//! Хук висит на процессе, когда включено кастомное меню «Пуск» или активны
//! Win-хоткеи зон.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU,
    VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_LOWER_IL_INJECTED, LLKHF_UP, MSG, PM_NOREMOVE,
    WH_KEYBOARD_LL, WM_APP, WM_KEYUP, WM_SYSKEYUP,
};

/// Неназначенная клавиша. Гасит одиночный тап после отменённого аккорда (например, Win+Shift или Win+Arrow).
const DUMMY_VK: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
const WM_WAKE: u32 = WM_APP + 1;
pub(crate) const SELF_TAG: usize = 0x4C55_4D57;

const WIN_RELEASE_BOUNCE_MS: u64 = 15;
const WIN_BOUNCE_UP_MS: u64 = 40;
const STALE_PENDING_MS: u64 = 1200;
const VK_Q: u32 = 0x51;
const VK_S: u32 = 0x53;

fn is_blocked_search_chord(block: bool, vk: u32, ctrl: bool, alt: bool, shift: bool) -> bool {
    block && !ctrl && !alt && !shift && (vk == VK_S || vk == VK_Q)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChordBinding {
    pub win: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub vk: u32,
    pub action: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WinState {
    Up,
    Pending,
    Forwarded,
    Held,
    Consumed,
    ConsumedFromWin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyState {
    lwin: WinState,
    rwin: WinState,
    consumed_vk: Option<u32>,
    forwarded_vk: Option<u32>,
    consumed_ctrl_esc: bool,
    inj_lwin: WinState,
    inj_rwin: WinState,
    inj_consumed_vk: Option<u32>,
    inj_chord_used: bool,
}

impl KeyState {
    const fn new() -> Self {
        Self {
            lwin: WinState::Up,
            rwin: WinState::Up,
            consumed_vk: None,
            forwarded_vk: None,
            consumed_ctrl_esc: false,
            inj_lwin: WinState::Up,
            inj_rwin: WinState::Up,
            inj_consumed_vk: None,
            inj_chord_used: false,
        }
    }

    const fn any_win_active(self) -> bool {
        !matches!(self.lwin, WinState::Up)
            || !matches!(self.rwin, WinState::Up)
            || self.consumed_vk.is_some()
            || self.forwarded_vk.is_some()
            || self.consumed_ctrl_esc
            || !matches!(self.inj_lwin, WinState::Up)
            || !matches!(self.inj_rwin, WinState::Up)
            || self.inj_consumed_vk.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyTiming {
    lwin_pending_ms: u64,
    rwin_pending_ms: u64,
    lwin_last_up_ms: u64,
    rwin_last_up_ms: u64,
}

impl KeyTiming {
    const fn new() -> Self {
        Self {
            lwin_pending_ms: 0,
            rwin_pending_ms: 0,
            lwin_last_up_ms: 0,
            rwin_last_up_ms: 0,
        }
    }
}

fn is_ghost_vk(vk: u32) -> bool {
    matches!(
        vk,
        0x00 | 0x07
            | 0x0E..=0x0F
            | 0x3A..=0x40
            | 0x88..=0x8F
            | 0x97..=0x9F
            | 0xB8..=0xB9
            | 0xC1..=0xD7
            | 0xE8
            | 0xFC..=0xFF
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum HookDecision {
    Pass,
    Swallow,
    Tap,
    Chord {
        action: String,
        suppress_start: bool,
    },
    StartChord {
        lwin: bool,
        rwin: bool,
        vk: u32,
        scan: u32,
        extended: bool,
    },
    ReleaseKey {
        vk: u32,
        scan: u32,
        extended: bool,
    },
    ReleaseWin(Side),
}

#[derive(Clone, Copy)]
struct TraceEvent {
    vk: u32,
    show_vk: bool,
    up: bool,
    injected: bool,
    flags: u32,
    extra: usize,
    block: bool,
    tag: &'static str,
}

enum SendOp {
    Tap,
    Chord {
        action: String,
        suppress_start: bool,
    },
    StartChord {
        seq: u64,
        lwin: bool,
        rwin: bool,
        vk: u32,
        scan: u32,
        extended: bool,
    },
    ReleaseKey {
        vk: u32,
        scan: u32,
        extended: bool,
    },
    ReleaseWin(Side),
    Trace(TraceEvent),
}

static BLOCK: AtomicBool = AtomicBool::new(false);
static HAS_CHORDS: AtomicBool = AtomicBool::new(false);
static HOOK: AtomicIsize = AtomicIsize::new(0);
static FORWARDED: AtomicU8 = AtomicU8::new(0);
static HOOK_TID: AtomicU32 = AtomicU32::new(0);
static EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_HANDLED_MS: AtomicU64 = AtomicU64::new(0);
static START_CHORD_QUEUED: AtomicU64 = AtomicU64::new(0);
static START_CHORD_SENT: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static KEYS: Cell<KeyState> = const { Cell::new(KeyState::new()) };
    static TIMING: Cell<KeyTiming> = const { Cell::new(KeyTiming::new()) };
    static LOCAL_CHORDS: RefCell<Vec<ChordBinding>> = const { RefCell::new(Vec::new()) };
}

static TX: OnceLock<Sender<Cmd>> = OnceLock::new();
static SEND_TX: OnceLock<Sender<SendOp>> = OnceLock::new();
static START: Mutex<()> = Mutex::new(());
static ON_TAP: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static ON_CHORD: OnceLock<Box<dyn Fn(&str) + Send + Sync>> = OnceLock::new();
static CHORDS: Mutex<Vec<ChordBinding>> = Mutex::new(Vec::new());

pub(crate) fn monotonic_ms() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

pub(crate) fn last_handled_ms() -> u64 {
    LAST_HANDLED_MS.load(Ordering::Acquire)
}

pub(crate) fn note_handled() {
    LAST_HANDLED_MS.store(monotonic_ms(), Ordering::Release);
}

fn sync_forwarded(keys: KeyState) {
    let bits = u8::from(keys.lwin == WinState::Forwarded)
        | (u8::from(keys.rwin == WinState::Forwarded) << 1);
    FORWARDED.store(bits, Ordering::Release);
}

fn clear_for_exit(
    block: &AtomicBool,
    has_chords: &AtomicBool,
    hook: &AtomicIsize,
    forwarded: &AtomicU8,
) -> (isize, bool, bool) {
    block.store(false, Ordering::SeqCst);
    has_chords.store(false, Ordering::SeqCst);
    let raw = hook.swap(0, Ordering::SeqCst);
    let bits = forwarded.swap(0, Ordering::SeqCst);
    (raw, (bits & 1) != 0, (bits & 2) != 0)
}

pub fn set_on_tap<F>(cb: F)
where
    F: Fn() + Send + Sync + 'static,
{
    let _ = ON_TAP.set(Box::new(cb));
}

pub fn set_on_chord<F>(cb: F)
where
    F: Fn(&str) + Send + Sync + 'static,
{
    let _ = ON_CHORD.set(Box::new(cb));
}

enum Cmd {
    Sync {
        ack: Sender<Result<(), String>>,
    },
    Reinstall,
    Stop {
        ack: Sender<()>,
    },
}

#[allow(clippy::too_many_arguments)]
fn handle_injected(
    keys: &mut KeyState,
    block: bool,
    chords: &[ChordBinding],
    vk: u32,
    side: Option<Side>,
    up: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> HookDecision {
    if !block && chords.is_empty() {
        return HookDecision::Pass;
    }

    if let Some(side) = side {
        if up {
            keys.inj_consumed_vk = None;
            let prev = match side {
                Side::Left => {
                    let prev = keys.inj_lwin;
                    keys.inj_lwin = WinState::Up;
                    prev
                }
                Side::Right => {
                    let prev = keys.inj_rwin;
                    keys.inj_rwin = WinState::Up;
                    prev
                }
            };
            let chord_used = keys.inj_chord_used;
            if keys.inj_lwin == WinState::Up && keys.inj_rwin == WinState::Up {
                keys.inj_chord_used = false;
            }
            return match prev {
                WinState::ConsumedFromWin => HookDecision::ReleaseWin(side),
                WinState::Held if block && !chord_used => HookDecision::ReleaseWin(side),
                WinState::Up if block => HookDecision::Swallow,
                _ => HookDecision::Pass,
            };
        }
        if keys.inj_lwin == WinState::Up && keys.inj_rwin == WinState::Up {
            keys.inj_chord_used = false;
        }
        let state = match side {
            Side::Left => &mut keys.inj_lwin,
            Side::Right => &mut keys.inj_rwin,
        };
        if *state == WinState::Up {
            *state = WinState::Held;
        }
        return HookDecision::Pass;
    }

    if up {
        if keys.inj_consumed_vk == Some(vk) {
            keys.inj_consumed_vk = None;
            return HookDecision::Swallow;
        }
        return HookDecision::Pass;
    }

    if is_ghost_vk(vk) {
        return HookDecision::Pass;
    }

    if keys.inj_consumed_vk == Some(vk) {
        return HookDecision::Swallow;
    }

    let win_active = matches!(keys.inj_lwin, WinState::Held | WinState::ConsumedFromWin)
        || matches!(keys.inj_rwin, WinState::Held | WinState::ConsumedFromWin);
    if win_active {
        if let Some(binding) = chords
            .iter()
            .find(|b| b.win && b.vk == vk && b.ctrl == ctrl && b.alt == alt && b.shift == shift)
        {
            keys.inj_consumed_vk = Some(vk);
            for state in [&mut keys.inj_lwin, &mut keys.inj_rwin] {
                if *state == WinState::Held {
                    *state = WinState::ConsumedFromWin;
                }
            }
            return HookDecision::Chord {
                action: binding.action.clone(),
                suppress_start: false,
            };
        }
        keys.inj_chord_used = true;
        if is_blocked_search_chord(block, vk, ctrl, alt, shift) {
            keys.inj_consumed_vk = Some(vk);
            for state in [&mut keys.inj_lwin, &mut keys.inj_rwin] {
                if *state == WinState::Held {
                    *state = WinState::ConsumedFromWin;
                }
            }
            return HookDecision::Swallow;
        }
    } else if let Some(binding) = chords
        .iter()
        .find(|b| !b.win && b.vk == vk && b.ctrl == ctrl && b.alt == alt && b.shift == shift)
    {
        keys.inj_consumed_vk = Some(vk);
        return HookDecision::Chord {
            action: binding.action.clone(),
            suppress_start: false,
        };
    }

    HookDecision::Pass
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn handle_key_at(
    keys: &mut KeyState,
    timing: &mut KeyTiming,
    block: bool,
    chords: &[ChordBinding],
    vk: u32,
    scan: u32,
    up: bool,
    extended: bool,
    injected: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
    now_ms: u64,
) -> HookDecision {
    handle_key_with_flight(
        keys, timing, block, chords, vk, scan, up, extended, injected, ctrl, alt, shift, now_ms,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn handle_key_with_flight(
    keys: &mut KeyState,
    timing: &mut KeyTiming,
    block: bool,
    chords: &[ChordBinding],
    vk: u32,
    scan: u32,
    up: bool,
    extended: bool,
    injected: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
    now_ms: u64,
    start_in_flight: bool,
) -> HookDecision {
    if !block && chords.is_empty() {
        return HookDecision::Pass;
    }

    let side = if vk == u32::from(VK_LWIN.0) {
        Some(Side::Left)
    } else if vk == u32::from(VK_RWIN.0) {
        Some(Side::Right)
    } else {
        None
    };

    if injected {
        return handle_injected(keys, block, chords, vk, side, up, ctrl, alt, shift);
    }

    if let Some(side) = side {
        let (state, pending_ms, last_up_ms) = match side {
            Side::Left => (
                &mut keys.lwin,
                &mut timing.lwin_pending_ms,
                &mut timing.lwin_last_up_ms,
            ),
            Side::Right => (
                &mut keys.rwin,
                &mut timing.rwin_pending_ms,
                &mut timing.rwin_last_up_ms,
            ),
        };
        if up {
            keys.consumed_vk = None;
            let prev_up = *last_up_ms;
            *last_up_ms = now_ms;
            *pending_ms = 0;
            let decision = match *state {
                WinState::Up => {
                    if block {
                        if prev_up > 0 && now_ms.saturating_sub(prev_up) <= WIN_BOUNCE_UP_MS {
                            HookDecision::Swallow
                        } else {
                            HookDecision::ReleaseWin(side)
                        }
                    } else {
                        HookDecision::Pass
                    }
                }
                WinState::Pending => {
                    *state = WinState::Up;
                    if keys.lwin == WinState::Up && keys.rwin == WinState::Up {
                        HookDecision::Tap
                    } else {
                        HookDecision::Swallow
                    }
                }
                WinState::Forwarded => {
                    *state = WinState::Up;
                    HookDecision::ReleaseWin(side)
                }
                WinState::Consumed => {
                    *state = WinState::Up;
                    HookDecision::Swallow
                }
                WinState::Held | WinState::ConsumedFromWin => {
                    *state = WinState::Up;
                    HookDecision::Pass
                }
            };
            if !start_in_flight && keys.lwin == WinState::Up && keys.rwin == WinState::Up {
                keys.forwarded_vk = None;
            }
            return decision;
        }
        if block {
            if *state == WinState::Up {
                if *last_up_ms > 0 && now_ms.saturating_sub(*last_up_ms) <= WIN_RELEASE_BOUNCE_MS {
                    return HookDecision::Swallow;
                }
                *state = WinState::Pending;
                *pending_ms = now_ms;
            } else if *state == WinState::Pending {
                *pending_ms = now_ms;
            }
            return HookDecision::Swallow;
        }
        if *state == WinState::Up {
            *state = WinState::Held;
        }
        return HookDecision::Pass;
    }

    if !up && !is_ghost_vk(vk) {
        if keys.lwin == WinState::Pending
            && timing.lwin_pending_ms > 0
            && now_ms.saturating_sub(timing.lwin_pending_ms) > STALE_PENDING_MS
        {
            keys.lwin = WinState::Up;
            timing.lwin_pending_ms = 0;
        }
        if keys.rwin == WinState::Pending
            && timing.rwin_pending_ms > 0
            && now_ms.saturating_sub(timing.rwin_pending_ms) > STALE_PENDING_MS
        {
            keys.rwin = WinState::Up;
            timing.rwin_pending_ms = 0;
        }
    }

    if vk == u32::from(VK_ESCAPE.0) {
        if up {
            if keys.consumed_ctrl_esc {
                keys.consumed_ctrl_esc = false;
                return HookDecision::Tap;
            }
        } else if keys.consumed_ctrl_esc {
            return HookDecision::Swallow;
        } else if block
            && ctrl
            && !alt
            && !shift
            && keys.lwin == WinState::Up
            && keys.rwin == WinState::Up
        {
            keys.consumed_ctrl_esc = true;
            return HookDecision::Swallow;
        }
    }

    if up {
        if keys.consumed_vk == Some(vk) {
            keys.consumed_vk = None;
            return HookDecision::Swallow;
        }
        if keys.forwarded_vk == Some(vk) {
            keys.forwarded_vk = None;
            if start_in_flight {
                return HookDecision::ReleaseKey { vk, scan, extended };
            }
        }
        return HookDecision::Pass;
    }

    if is_ghost_vk(vk) {
        return HookDecision::Pass;
    }

    if keys.consumed_vk == Some(vk) {
        return HookDecision::Swallow;
    }

    let win_active = !matches!(keys.lwin, WinState::Up | WinState::Forwarded)
        || !matches!(keys.rwin, WinState::Up | WinState::Forwarded);

    if win_active {
        if let Some(binding) = chords
            .iter()
            .find(|b| b.win && b.vk == vk && b.ctrl == ctrl && b.alt == alt && b.shift == shift)
        {
            keys.consumed_vk = Some(vk);
            let mut suppress_start = false;
            for state in [&mut keys.lwin, &mut keys.rwin] {
                match *state {
                    WinState::Pending => *state = WinState::Consumed,
                    WinState::Held => {
                        *state = WinState::ConsumedFromWin;
                        suppress_start = true;
                    }
                    _ => {}
                }
            }
            return HookDecision::Chord {
                action: binding.action.clone(),
                suppress_start,
            };
        }
        if is_blocked_search_chord(block, vk, ctrl, alt, shift) {
            keys.consumed_vk = Some(vk);
            if keys.lwin == WinState::Pending {
                keys.lwin = WinState::Consumed;
                timing.lwin_pending_ms = 0;
            } else if keys.lwin == WinState::Held {
                keys.lwin = WinState::ConsumedFromWin;
            }
            if keys.rwin == WinState::Pending {
                keys.rwin = WinState::Consumed;
                timing.rwin_pending_ms = 0;
            } else if keys.rwin == WinState::Held {
                keys.rwin = WinState::ConsumedFromWin;
            }
            return HookDecision::Swallow;
        }
    }

    if block && (keys.lwin == WinState::Pending || keys.rwin == WinState::Pending) {
        let lwin = keys.lwin == WinState::Pending;
        let rwin = keys.rwin == WinState::Pending;
        if lwin {
            keys.lwin = WinState::Forwarded;
            timing.lwin_pending_ms = 0;
        }
        if rwin {
            keys.rwin = WinState::Forwarded;
            timing.rwin_pending_ms = 0;
        }
        keys.forwarded_vk = Some(vk);
        return HookDecision::StartChord {
            lwin,
            rwin,
            vk,
            scan,
            extended,
        };
    }

    if !win_active && keys.lwin == WinState::Up && keys.rwin == WinState::Up {
        if let Some(binding) = chords
            .iter()
            .find(|b| !b.win && b.vk == vk && b.ctrl == ctrl && b.alt == alt && b.shift == shift)
        {
            keys.consumed_vk = Some(vk);
            return HookDecision::Chord {
                action: binding.action.clone(),
                suppress_start: false,
            };
        }
    }

    HookDecision::Pass
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn handle_key(
    keys: &mut KeyState,
    block: bool,
    chords: &[ChordBinding],
    vk: u32,
    scan: u32,
    up: bool,
    extended: bool,
    injected: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> HookDecision {
    let mut timing = KeyTiming::new();
    handle_key_at(
        keys, &mut timing, block, chords, vk, scan, up, extended, injected, ctrl, alt, shift,
        1_000,
    )
}

pub fn set_blocked(blocked: bool) -> Result<(), String> {
    BLOCK.store(blocked, Ordering::SeqCst);
    crate::shell::start_guard::set_enabled(blocked);
    sync_hook()
}

pub fn set_chords(chords: Vec<ChordBinding>) -> Result<(), String> {
    let has = !chords.is_empty();
    {
        let mut slot = CHORDS.lock().unwrap_or_else(|e| e.into_inner());
        *slot = chords;
    }
    HAS_CHORDS.store(has, Ordering::SeqCst);
    sync_hook()
}

pub(crate) fn reinstall_hook() {
    if !BLOCK.load(Ordering::Acquire) && !HAS_CHORDS.load(Ordering::Acquire) {
        return;
    }
    let Some(tx) = TX.get() else {
        return;
    };
    if tx.send(Cmd::Reinstall).is_ok() {
        wake();
    }
}

fn sync_hook() -> Result<(), String> {
    let need = BLOCK.load(Ordering::SeqCst) || HAS_CHORDS.load(Ordering::SeqCst);
    if !need && TX.get().is_none() {
        return Ok(());
    }
    let tx = ensure()?;
    let (ack_tx, ack_rx) = mpsc::channel();
    tx.send(Cmd::Sync { ack: ack_tx })
        .map_err(|_| "Поток клавиши Win остановился".to_string())?;
    wake();
    let res = ack_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "Хук клавиши Win не ответил".to_string())?;
    if need && res.is_ok() {
        crate::shell::guardian::install_exit_handlers();
    }
    res
}

fn unhook_only() {
    let raw = HOOK.swap(0, Ordering::SeqCst);
    let bits = FORWARDED.swap(0, Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(raw as *mut std::ffi::c_void));
        }
    }
    if (bits & 1) != 0 {
        let _ = send(&[key(VK_LWIN, true)]);
    }
    if (bits & 2) != 0 {
        let _ = send(&[key(VK_RWIN, true)]);
    }
}

pub fn restore_on_exit() {
    crate::shell::start_guard::restore_on_exit();
    let (raw, release_lwin, release_rwin) =
        clear_for_exit(&BLOCK, &HAS_CHORDS, &HOOK, &FORWARDED);
    if raw != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(raw as *mut std::ffi::c_void));
        }
    }
    if release_lwin {
        let _ = send(&[key(VK_LWIN, true)]);
    }
    if release_rwin {
        let _ = send(&[key(VK_RWIN, true)]);
    }
}

pub fn shutdown() {
    restore_on_exit();
    crate::shell::start_guard::shutdown();
    let Some(tx) = TX.get() else {
        return;
    };
    let (ack_tx, ack_rx) = mpsc::channel();
    if tx.send(Cmd::Stop { ack: ack_tx }).is_err() {
        return;
    }
    wake();
    let _ = ack_rx.recv_timeout(Duration::from_millis(200));
}

fn ensure() -> Result<Sender<Cmd>, String> {
    let _guard = START.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(tx) = TX.get() {
        return Ok(tx.clone());
    }
    let (send_tx, send_rx) = mpsc::channel();
    thread::Builder::new()
        .name("lumen-winkey-send".into())
        .spawn(move || sender_loop(send_rx))
        .map_err(|err| format!("Поток отправки Win не запустился: {err}"))?;
    let _ = SEND_TX.set(send_tx);

    let (tx, rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    thread::Builder::new()
        .name("lumen-winkey".into())
        .spawn(move || pump(rx, ready_tx))
        .map_err(|err| format!("Поток клавиши Win не запустился: {err}"))?;
    let tid = ready_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "Поток клавиши Win не инициализировался".to_string())?;
    HOOK_TID.store(tid, Ordering::Release);
    let _ = TX.set(tx.clone());
    Ok(tx)
}

fn sender_loop(rx: Receiver<SendOp>) {
    while let Ok(op) = rx.recv() {
        match op {
            SendOp::Tap => {
                if let Some(cb) = ON_TAP.get() {
                    cb();
                }
            }
            SendOp::Chord {
                action,
                suppress_start,
            } => {
                if suppress_start {
                    let _ = send(&[key_plain(DUMMY_VK, false), key_plain(DUMMY_VK, true)]);
                }
                if let Some(cb) = ON_CHORD.get() {
                    cb(&action);
                }
            }
            SendOp::StartChord {
                seq,
                lwin,
                rwin,
                vk,
                scan,
                extended,
            } => {
                let mut inputs = Vec::with_capacity(3);
                if lwin {
                    inputs.push(key(VK_LWIN, false));
                }
                if rwin {
                    inputs.push(key(VK_RWIN, false));
                }
                let flags = if extended {
                    KEYEVENTF_EXTENDEDKEY
                } else {
                    KEYBD_EVENT_FLAGS::default()
                };
                inputs.push(input_scan(VIRTUAL_KEY(vk as u16), scan as u16, flags));
                let _ = send(&inputs);
                START_CHORD_SENT.store(seq, Ordering::Release);
            }
            SendOp::ReleaseKey { vk, scan, extended } => {
                let flags = if extended {
                    KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_KEYUP
                };
                let _ = send(&[input_scan(VIRTUAL_KEY(vk as u16), scan as u16, flags)]);
            }
            SendOp::ReleaseWin(side) => {
                let _ = send(&[
                    key_plain(DUMMY_VK, false),
                    key_plain(DUMMY_VK, true),
                    key(side_vk(side), true),
                ]);
            }
            SendOp::Trace(ev) => {
                let line = if ev.show_vk {
                    format!(
                        "winkey vk=0x{:02X} up={} inj={} flags=0x{:02X} extra=0x{:X} block={} -> {}",
                        ev.vk, ev.up, ev.injected, ev.flags, ev.extra, ev.block, ev.tag
                    )
                } else {
                    format!(
                        "winkey vk=- up={} inj={} flags=0x{:02X} extra=0x{:X} block={} -> {}",
                        ev.up, ev.injected, ev.flags, ev.extra, ev.block, ev.tag
                    )
                };
                crate::core::debug::note("debug", line);
            }
        }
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

fn refresh_local_chords() {
    let next = if HAS_CHORDS.load(Ordering::Acquire) {
        CHORDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
    } else {
        Vec::new()
    };
    LOCAL_CHORDS.with(|cell| {
        *cell.borrow_mut() = next;
    });
}

fn drain_cmds(rx: &Receiver<Cmd>) -> bool {
    while let Ok(cmd) = rx.try_recv() {
        match cmd {
            Cmd::Sync { ack } => {
                let _ = ack.send(apply_on_thread());
            }
            Cmd::Reinstall => {
                if BLOCK.load(Ordering::SeqCst) || HAS_CHORDS.load(Ordering::SeqCst) {
                    KEYS.with(|cell| cell.set(KeyState::new()));
                    TIMING.with(|cell| cell.set(KeyTiming::new()));
                    unhook_only();
                    refresh_local_chords();
                    if let Ok(hook) = install() {
                        if BLOCK.load(Ordering::SeqCst) || HAS_CHORDS.load(Ordering::SeqCst) {
                            HOOK.store(hook.0 as isize, Ordering::SeqCst);
                            crate::core::debug::note("debug", "winkey hook reinstalled");
                        } else {
                            unsafe {
                                let _ = UnhookWindowsHookEx(hook);
                            }
                        }
                    }
                }
            }
            Cmd::Stop { ack } => {
                KEYS.with(|cell| cell.set(KeyState::new()));
                TIMING.with(|cell| cell.set(KeyTiming::new()));
                LOCAL_CHORDS.with(|cell| cell.borrow_mut().clear());
                unhook_only();
                let _ = ack.send(());
                return true;
            }
        }
    }
    false
}

fn pump(rx: Receiver<Cmd>, ready_tx: Sender<u32>) {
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

fn apply_on_thread() -> Result<(), String> {
    let need = BLOCK.load(Ordering::SeqCst) || HAS_CHORDS.load(Ordering::SeqCst);
    if need {
        refresh_local_chords();
        if HOOK.load(Ordering::SeqCst) != 0 {
            return Ok(());
        }
        KEYS.with(|cell| cell.set(KeyState::new()));
        TIMING.with(|cell| cell.set(KeyTiming::new()));
        FORWARDED.store(0, Ordering::SeqCst);
        let hook = install()?;
        let still_needed = BLOCK.load(Ordering::SeqCst) || HAS_CHORDS.load(Ordering::SeqCst);
        if still_needed {
            HOOK.store(hook.0 as isize, Ordering::SeqCst);
        } else {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
        return Ok(());
    }

    KEYS.with(|cell| cell.set(KeyState::new()));
    TIMING.with(|cell| cell.set(KeyTiming::new()));
    LOCAL_CHORDS.with(|cell| cell.borrow_mut().clear());
    unhook_only();
    Ok(())
}

fn install() -> Result<HHOOK, String> {
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|err| err.to_string())?;
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), Some(instance.into()), 0)
            .map_err(|err| format!("Хук клавиши Win не встал: {err}"))
    }
}

fn should_enter_hook(
    block: bool,
    has_chords: bool,
    chords: &[ChordBinding],
    vk: u32,
    any_active: bool,
) -> bool {
    let is_win = vk == u32::from(VK_LWIN.0) || vk == u32::from(VK_RWIN.0);
    let maybe_ctrl_esc = block && vk == u32::from(VK_ESCAPE.0);
    let maybe_standalone = has_chords && chords.iter().any(|b| !b.win && b.vk == vk);
    is_win || any_active || maybe_ctrl_esc || maybe_standalone
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn clear_stale_state(
    keys: &mut KeyState,
    timing: &mut KeyTiming,
    is_win: bool,
    up: bool,
    vk: u32,
    lwin_down: bool,
    rwin_down: bool,
    current_vk_down: bool,
    esc_down: bool,
) {
    clear_stale_state_with_flight(
        keys,
        timing,
        is_win,
        up,
        vk,
        lwin_down,
        rwin_down,
        current_vk_down,
        esc_down,
        false,
    );
}

/// Если WM_KEYUP потерялся (модалка, UAC, переключение на elevated окно),
/// сбрасываем залипшее состояние по реальному аппаратному GetAsyncKeyState.
#[allow(clippy::too_many_arguments)]
fn clear_stale_state_with_flight(
    keys: &mut KeyState,
    timing: &mut KeyTiming,
    is_win: bool,
    up: bool,
    vk: u32,
    lwin_down: bool,
    rwin_down: bool,
    current_vk_down: bool,
    esc_down: bool,
    start_in_flight: bool,
) {
    if is_win || up {
        return;
    }
    if matches!(keys.lwin, WinState::Held | WinState::ConsumedFromWin) && !lwin_down {
        keys.lwin = WinState::Up;
        timing.lwin_pending_ms = 0;
    }
    if matches!(keys.rwin, WinState::Held | WinState::ConsumedFromWin) && !rwin_down {
        keys.rwin = WinState::Up;
        timing.rwin_pending_ms = 0;
    }
    if keys.inj_lwin != WinState::Up && !lwin_down {
        keys.inj_lwin = WinState::Up;
    }
    if keys.inj_rwin != WinState::Up && !rwin_down {
        keys.inj_rwin = WinState::Up;
    }
    if keys.lwin == WinState::Up
        && keys.rwin == WinState::Up
        && keys.consumed_vk.is_some_and(|prev| prev != vk || !current_vk_down)
    {
        keys.consumed_vk = None;
    }
    if !start_in_flight
        && keys.lwin == WinState::Up
        && keys.rwin == WinState::Up
        && keys
            .forwarded_vk
            .is_some_and(|prev| prev != vk || !current_vk_down)
    {
        keys.forwarded_vk = None;
    }
    if keys.inj_lwin == WinState::Up
        && keys.inj_rwin == WinState::Up
        && keys
            .inj_consumed_vk
            .is_some_and(|prev| prev != vk || !current_vk_down)
    {
        keys.inj_consumed_vk = None;
    }
    if keys.consumed_ctrl_esc && !esc_down {
        keys.consumed_ctrl_esc = false;
    }
}

unsafe extern "system" fn proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let block = BLOCK.load(Ordering::Acquire);
    let has_chords = HAS_CHORDS.load(Ordering::Acquire);
    if code < 0 || lparam.0 == 0 || (!block && !has_chords) {
        return next(code, wparam, lparam);
    }
    let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
    if info.dwExtraInfo == SELF_TAG {
        return next(code, wparam, lparam);
    }
    let is_win = info.vkCode == u32::from(VK_LWIN.0) || info.vkCode == u32::from(VK_RWIN.0);
    let any_active = KEYS.with(|cell| cell.get().any_win_active());
    let enter = if is_win || any_active || (block && info.vkCode == u32::from(VK_ESCAPE.0)) {
        true
    } else if has_chords {
        LOCAL_CHORDS.with(|cell| {
            should_enter_hook(block, has_chords, cell.borrow().as_slice(), info.vkCode, any_active)
        })
    } else {
        false
    };
    if !enter {
        return next(code, wparam, lparam);
    }
    let up = matches!(wparam.0 as u32, WM_KEYUP | WM_SYSKEYUP) || info.flags.contains(LLKHF_UP);
    let extended = info.flags.contains(LLKHF_EXTENDED);
    let injected =
        info.flags.contains(LLKHF_INJECTED) || info.flags.contains(LLKHF_LOWER_IL_INJECTED);
    let ctrl = unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) } < 0;
    let alt = unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) } < 0;
    let shift = unsafe { GetAsyncKeyState(i32::from(VK_SHIFT.0)) } < 0;
    let lwin_down = unsafe { GetAsyncKeyState(i32::from(VK_LWIN.0)) } < 0;
    let rwin_down = unsafe { GetAsyncKeyState(i32::from(VK_RWIN.0)) } < 0;
    let current_vk_down = if !up && !is_win {
        unsafe { GetAsyncKeyState(info.vkCode as i32) < 0 }
    } else {
        true
    };
    let esc_down = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;

    let now_ms = monotonic_ms();
    let start_in_flight =
        START_CHORD_SENT.load(Ordering::Acquire) < START_CHORD_QUEUED.load(Ordering::Acquire);
    let decision = LOCAL_CHORDS.with(|chords_cell| {
        let chords = chords_cell.borrow();
        KEYS.with(|cell| {
            TIMING.with(|timing_cell| {
                let mut keys = cell.get();
                let mut timing = timing_cell.get();
                clear_stale_state_with_flight(
                    &mut keys,
                    &mut timing,
                    is_win,
                    up,
                    info.vkCode,
                    lwin_down,
                    rwin_down,
                    current_vk_down,
                    esc_down,
                    start_in_flight,
                );
                let decision = handle_key_with_flight(
                    &mut keys,
                    &mut timing,
                    block,
                    chords.as_slice(),
                    info.vkCode,
                    info.scanCode,
                    up,
                    extended,
                    injected,
                    ctrl,
                    alt,
                    shift,
                    now_ms,
                    start_in_flight,
                );
                cell.set(keys);
                timing_cell.set(timing);
                sync_forwarded(keys);
                decision
            })
        })
    });

    let trace_search = block && any_active && (info.vkCode == VK_S || info.vkCode == VK_Q);

    if matches!(
        decision,
        HookDecision::Tap
            | HookDecision::Chord { .. }
            | HookDecision::StartChord { .. }
            | HookDecision::ReleaseWin(_)
    ) || (matches!(decision, HookDecision::Swallow) && trace_search && !up)
    {
        note_handled();
    }

    if let Some(tx) = SEND_TX.get() {
        let trace_decision = match &decision {
            HookDecision::Pass => is_win.then_some("Pass"),
            HookDecision::Swallow => (is_win || trace_search).then_some("Swallow"),
            HookDecision::Tap => Some("Tap"),
            HookDecision::Chord { .. } => Some("Chord"),
            HookDecision::StartChord { .. } => Some("StartChord"),
            HookDecision::ReleaseKey { .. } => Some("ReleaseKey"),
            HookDecision::ReleaseWin(_) => Some("ReleaseWin"),
        };
        if let Some(tag) = trace_decision {
            let show_vk = is_win
                || trace_search
                || matches!(
                    decision,
                    HookDecision::StartChord { .. }
                        | HookDecision::ReleaseKey { .. }
                        | HookDecision::Chord { .. }
                );
            let _ = tx.send(SendOp::Trace(TraceEvent {
                vk: info.vkCode,
                show_vk,
                up,
                injected,
                flags: info.flags.0,
                extra: info.dwExtraInfo,
                block,
                tag,
            }));
        }
    }

    match decision {
        HookDecision::Pass => next(code, wparam, lparam),
        HookDecision::Swallow => LRESULT(1),
        HookDecision::Tap => {
            if let Some(tx) = SEND_TX.get() {
                let _ = tx.send(SendOp::Tap);
            }
            LRESULT(1)
        }
        HookDecision::Chord {
            action,
            suppress_start,
        } => {
            if let Some(tx) = SEND_TX.get() {
                let _ = tx.send(SendOp::Chord {
                    action,
                    suppress_start,
                });
            }
            LRESULT(1)
        }
        HookDecision::StartChord {
            lwin,
            rwin,
            vk,
            scan,
            extended,
        } => {
            if let Some(tx) = SEND_TX.get() {
                let seq = START_CHORD_QUEUED.fetch_add(1, Ordering::AcqRel) + 1;
                let _ = tx.send(SendOp::StartChord {
                    seq,
                    lwin,
                    rwin,
                    vk,
                    scan,
                    extended,
                });
            }
            LRESULT(1)
        }
        HookDecision::ReleaseKey { vk, scan, extended } => {
            if let Some(tx) = SEND_TX.get() {
                let _ = tx.send(SendOp::ReleaseKey { vk, scan, extended });
            }
            LRESULT(1)
        }
        HookDecision::ReleaseWin(side) => {
            if let Some(tx) = SEND_TX.get() {
                let _ = tx.send(SendOp::ReleaseWin(side));
            }
            LRESULT(1)
        }
    }
}

fn next(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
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
    input_scan(vk, 0, flags)
}

fn key_plain(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let flags = if up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS::default()
    };
    input_scan(vk, 0, flags)
}

fn input_scan(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: SELF_TAG,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8};

    use super::{
        clear_for_exit, handle_key, handle_key_at, should_enter_hook, ChordBinding, HookDecision,
        KeyState, KeyTiming, Side, WinState,
    };

    fn zone_chords() -> Vec<ChordBinding> {
        vec![
            ChordBinding {
                win: true,
                ctrl: false,
                alt: false,
                shift: false,
                vk: 0x25, // VK_LEFT
                action: "zones.prev".into(),
            },
            ChordBinding {
                win: true,
                ctrl: false,
                alt: false,
                shift: false,
                vk: 0x27, // VK_RIGHT
                action: "zones.next".into(),
            },
        ]
    }

    #[test]
    fn solo_lwin_and_rwin_tap_swallow_and_fire_tap_without_forwarding() {
        let mut s = KeyState::new();
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(s.lwin, WinState::Pending);
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Tap
        );
        assert_eq!(s.lwin, WinState::Up);

        assert_eq!(
            handle_key(&mut s, true, &[], 0x5C, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(s.rwin, WinState::Pending);
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5C, 0, true, true, false, false, false, false),
            HookDecision::Tap
        );
        assert_eq!(s.rwin, WinState::Up);
    }

    #[test]
    fn rapid_double_win_tap_swallows_all_events_and_fires_two_taps() {
        let mut s = KeyState::new();
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Tap
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Tap
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn repeat_while_pending_stays_pending_and_still_fires_tap() {
        let mut s = KeyState::new();
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(s.lwin, WinState::Pending);
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Tap
        );
        assert_eq!(s.lwin, WinState::Up);
    }

    #[test]
    fn ghost_keys_while_pending_do_not_start_chord() {
        let mut s = KeyState::new();
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        for ghost_vk in [0x00, 0x07, 0x88, 0xE8, 0xFC, 0xFF] {
            assert_eq!(
                handle_key(&mut s, true, &[], ghost_vk, 0, false, false, false, false, false, false),
                HookDecision::Pass
            );
        }
        assert!(!super::is_ghost_vk(0xC0));
        assert!(!super::is_ghost_vk(0xDB));
        assert_eq!(s.lwin, WinState::Pending);
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Tap
        );
        assert_eq!(s.lwin, WinState::Up);
    }

    #[test]
    fn win_e_chord_forwards_win_then_e_and_does_not_tap() {
        let mut s = KeyState::new();
        let chords = zone_chords();
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x45, 18, false, false, false, false, false, false),
            HookDecision::StartChord {
                lwin: true,
                rwin: false,
                vk: 0x45,
                scan: 18,
                extended: false,
            }
        );
        assert_eq!(s.lwin, WinState::Forwarded);
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x45, 18, true, false, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x5B, 0, true, true, false, false, false, false),
            HookDecision::ReleaseWin(Side::Left)
        );
        assert_eq!(s.lwin, WinState::Up);
    }

    #[test]
    fn win_arrow_chord_intercepted_when_custom_start_blocked() {
        let mut s = KeyState::new();
        let chords = zone_chords();
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x27, 77, false, true, false, false, false, false),
            HookDecision::Chord {
                action: "zones.next".into(),
                suppress_start: false,
            }
        );
        assert_eq!(s.lwin, WinState::Consumed);
        // Auto-repeat is swallowed without firing again.
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x27, 77, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        // Key up swallowed.
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x27, 77, true, true, false, false, false, false),
            HookDecision::Swallow
        );
        // Second press while Win is still held works.
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x25, 75, false, true, false, false, false, false),
            HookDecision::Chord {
                action: "zones.prev".into(),
                suppress_start: false,
            }
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x25, 75, true, true, false, false, false, false),
            HookDecision::Swallow
        );
        // Win release does NOT trigger Tap.
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn win_arrow_chord_intercepted_when_windows_start_enabled() {
        let mut s = KeyState::new();
        let chords = zone_chords();
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(s.lwin, WinState::Held);
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x27, 77, false, true, false, false, false, false),
            HookDecision::Chord {
                action: "zones.next".into(),
                suppress_start: true,
            }
        );
        assert_eq!(s.lwin, WinState::ConsumedFromWin);
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x27, 77, true, true, false, false, false, false),
            HookDecision::Swallow
        );
        // Subsequent press does not need suppress_start again.
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x27, 77, false, true, false, false, false, false),
            HookDecision::Chord {
                action: "zones.next".into(),
                suppress_start: false,
            }
        );
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x27, 77, true, true, false, false, false, false),
            HookDecision::Swallow
        );
        // Win up passes cleanly.
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn win_shift_and_win_ctrl_arrows_pass_through() {
        let mut s = KeyState::new();
        let chords = zone_chords();
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Pass
        );
        // Win + Shift + Right -> Pass (not intercepted)
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x27, 77, false, true, false, false, false, true),
            HookDecision::Pass
        );
        // Win + Ctrl + Left -> Pass (virtual desktop switch)
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x25, 75, false, true, false, true, false, false),
            HookDecision::Pass
        );
        assert_eq!(s.lwin, WinState::Held);
    }

    #[test]
    fn win_shift_s_chord_only_starts_once_and_passes_subsequent_keys() {
        let mut s = KeyState::new();
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0xA0, 42, false, false, false, false, false, true),
            HookDecision::StartChord {
                lwin: true,
                rwin: false,
                vk: 0xA0,
                scan: 42,
                extended: false,
            }
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x53, 31, false, false, false, false, false, true),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x53, 31, true, false, false, false, false, true),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0xA0, 42, true, false, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, false, false, false, false),
            HookDecision::ReleaseWin(Side::Left)
        );
        assert_eq!(s.lwin, WinState::Up);
    }

    #[test]
    fn injected_solo_win_tap_is_masked_when_block_is_true() {
        let mut s = KeyState::new();
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, true, false, false, false),
            HookDecision::ReleaseWin(Side::Left)
        );
        assert_eq!(s, KeyState::new());

        assert_eq!(
            handle_key(&mut s, false, &zone_chords(), 0x5B, 0, false, true, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, false, &zone_chords(), 0x5B, 0, true, true, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn stray_physical_win_up_releases_safely() {
        let mut s = KeyState::new();
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, false, false, false, false),
            HookDecision::ReleaseWin(Side::Left)
        );
        assert_eq!(s.lwin, WinState::Up);
    }

    #[test]
    fn clear_for_exit_resets_block_hook_and_only_releases_forwarded_win() {
        let block = AtomicBool::new(true);
        let has_chords = AtomicBool::new(true);
        let hook = AtomicIsize::new(12345);
        let forwarded = AtomicU8::new(2);
        let (raw, rel_l, rel_r) = clear_for_exit(&block, &has_chords, &hook, &forwarded);
        assert_eq!(raw, 12345);
        assert!(!rel_l);
        assert!(rel_r);
        assert!(!block.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!has_chords.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(hook.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(forwarded.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[test]
    fn injected_win_arrow_chord_intercepted_and_releases_win_without_start_menu() {
        let mut s = KeyState::new();
        let chords = zone_chords();
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x5B, 0, false, true, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(s.inj_lwin, WinState::Held);
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x27, 77, false, true, true, false, false, false),
            HookDecision::Chord {
                action: "zones.next".into(),
                suppress_start: false,
            }
        );
        assert_eq!(s.inj_lwin, WinState::ConsumedFromWin);
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x27, 77, true, true, true, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x5B, 0, true, true, true, false, false, false),
            HookDecision::ReleaseWin(Side::Left)
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn injected_non_zone_chord_win_d_passes_through() {
        let mut s = KeyState::new();
        let chords = zone_chords();
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x5B, 0, false, true, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x44, 32, false, false, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x44, 32, true, false, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x5B, 0, true, true, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn ctrl_esc_taps_custom_start_while_ctrl_shift_esc_passes_through() {
        let mut s = KeyState::new();
        assert_eq!(
            handle_key(&mut s, true, &[], 0x1B, 1, false, false, false, true, false, false),
            HookDecision::Swallow
        );
        assert!(s.consumed_ctrl_esc);
        assert_eq!(
            handle_key(&mut s, true, &[], 0x1B, 1, false, false, false, true, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x1B, 1, true, false, false, true, false, false),
            HookDecision::Tap
        );
        assert_eq!(s, KeyState::new());

        // Ctrl+Shift+Esc (Task Manager) must pass through untouched.
        assert_eq!(
            handle_key(&mut s, true, &[], 0x1B, 1, false, false, false, true, false, true),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x1B, 1, true, false, false, true, false, true),
            HookDecision::Pass
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn stray_injected_win_up_is_swallowed_when_blocked() {
        let mut s = KeyState::new();
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, true, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, false, &zone_chords(), 0x5B, 0, true, true, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn release_bounce_down_within_15ms_does_not_stick_pending_or_hijack_space() {
        let mut s = KeyState::new();
        let mut t = KeyTiming::new();

        // Normal Win tap
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, false, true, false, false, false, false, 1_000),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, true, true, false, false, false, false, 1_100),
            HookDecision::Tap
        );
        // Contact bounce down 5ms after up -> swallowed without sticking Pending
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, false, true, false, false, false, false, 1_105),
            HookDecision::Swallow
        );
        assert_eq!(s.lwin, WinState::Up);

        // Space 2s later must pass through as normal key, not StartChord
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x20, 57, false, false, false, false, false, false, 3_200),
            HookDecision::Pass
        );

        // Next Win tap must fire Tap, not ReleaseWin
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, false, true, false, false, false, false, 5_000),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, true, true, false, false, false, false, 5_120),
            HookDecision::Tap
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn release_bounce_pair_swallows_both_without_extra_tap_or_release_win() {
        let mut s = KeyState::new();
        let mut t = KeyTiming::new();

        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, false, true, false, false, false, false, 1_000),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, true, true, false, false, false, false, 1_100),
            HookDecision::Tap
        );
        // Bounce down + up within 20ms
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, false, true, false, false, false, false, 1_105),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, true, true, false, false, false, false, 1_120),
            HookDecision::Swallow
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn stale_pending_win_expires_before_next_key_while_held_repeat_keeps_chord_alive() {
        let mut s = KeyState::new();
        let mut t = KeyTiming::new();

        // Stale Pending expires if > 1200ms elapsed with no repeat
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, false, true, false, false, false, false, 1_000),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x20, 57, false, false, false, false, false, false, 2_500),
            HookDecision::Pass
        );
        assert_eq!(s.lwin, WinState::Up);

        // Held Win auto-repeat refreshes timestamp, preserving normal Win+E chord after > 1200ms total hold
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, false, true, false, false, false, false, 3_000),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, false, true, false, false, false, false, 3_800),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x45, 18, false, false, false, false, false, false, 4_500),
            HookDecision::StartChord {
                lwin: true,
                rwin: false,
                vk: 0x45,
                scan: 18,
                extended: false,
            }
        );
        assert_eq!(
            handle_key_at(&mut s, &mut t, true, &[], 0x5B, 0, true, true, false, false, false, false, 4_600),
            HookDecision::ReleaseWin(Side::Left)
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn win_s_and_win_q_search_chords_are_swallowed_when_blocked_and_snipping_preserved() {
        let mut s = KeyState::new();
        // Win+S while blocked -> Swallow all without Tap or StartChord
        for vk in [0x53u32, 0x51u32] {
            assert_eq!(
                handle_key(&mut s, true, &[], 0x5B, 0, false, true, false, false, false, false),
                HookDecision::Swallow
            );
            assert_eq!(
                handle_key(&mut s, true, &[], vk, 0, false, false, false, false, false, false),
                HookDecision::Swallow
            );
            assert_eq!(
                handle_key(&mut s, true, &[], vk, 0, true, false, false, false, false, false),
                HookDecision::Swallow
            );
            assert_eq!(
                handle_key(&mut s, true, &[], 0x5B, 0, true, true, false, false, false, false),
                HookDecision::Swallow
            );
            assert_eq!(s, KeyState::new());
        }

        // Win+Shift+S (with Shift already down) -> StartChord passes through
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, false, false, false, true),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x53, 31, false, false, false, false, false, true),
            HookDecision::StartChord {
                lwin: true,
                rwin: false,
                vk: 0x53,
                scan: 31,
                extended: false,
            }
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x53, 31, true, false, false, false, false, true),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, false, false, false, false),
            HookDecision::ReleaseWin(Side::Left)
        );
        assert_eq!(s, KeyState::new());

        // Win+S while block == false -> Pass
        assert_eq!(
            handle_key(&mut s, false, &[], 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, false, &[], 0x53, 31, false, false, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, false, &[], 0x53, 31, true, false, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, false, &[], 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn user_chord_on_win_s_takes_precedence_and_injected_win_s_is_swallowed() {
        let mut s = KeyState::new();
        let chords = vec![ChordBinding {
            win: true,
            ctrl: false,
            alt: false,
            shift: false,
            vk: 0x53,
            action: "custom.s".into(),
        }];
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x53, 31, false, false, false, false, false, false),
            HookDecision::Chord {
                action: "custom.s".into(),
                suppress_start: false,
            }
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x53, 31, true, false, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &chords, 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(s, KeyState::new());

        // Injected Win+S when blocked is swallowed
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, false, true, true, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x53, 31, false, false, true, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x53, 31, true, false, true, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, true, &[], 0x5B, 0, true, true, true, false, false, false),
            HookDecision::ReleaseWin(Side::Left)
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn standalone_printscreen_swallows_down_and_up_and_respects_modifiers() {
        let mut s = KeyState::new();
        let chords = vec![ChordBinding {
            win: false,
            ctrl: false,
            alt: false,
            shift: false,
            vk: 0x2C, // VK_SNAPSHOT
            action: "capture.region".into(),
        }];

        // Plain PrintScreen fires when block=false and swallows repeat + keyup.
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x2C, 0, false, true, false, false, false, false),
            HookDecision::Chord {
                action: "capture.region".into(),
                suppress_start: false,
            }
        );
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x2C, 0, false, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x2C, 0, true, true, false, false, false, false),
            HookDecision::Swallow
        );
        assert_eq!(s, KeyState::new());

        // Ctrl+PrintScreen does not match standalone PrintScreen.
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x2C, 0, false, true, false, true, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x2C, 0, true, true, false, true, false, false),
            HookDecision::Pass
        );

        // Win+PrintScreen does not match non-Win PrintScreen.
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x5B, 0, false, true, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x2C, 0, false, true, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(
            handle_key(&mut s, false, &chords, 0x5B, 0, true, true, false, false, false, false),
            HookDecision::Pass
        );
        assert_eq!(s, KeyState::new());
    }

    #[test]
    fn hook_filter_admits_standalone_printscreen_and_skips_normal_keys() {
        let chords = vec![ChordBinding {
            win: false,
            ctrl: false,
            alt: false,
            shift: false,
            vk: 0x2C,
            action: "capture.region".into(),
        }];
        assert!(should_enter_hook(false, true, &chords, 0x2C, false));
        assert!(!should_enter_hook(false, true, &chords, 0x41, false));
        assert!(!should_enter_hook(false, false, &chords, 0x2C, false));
        assert!(should_enter_hook(false, false, &[], 0x5B, false));
    }

    #[test]
    fn stale_win_and_printscreen_states_recover_when_physical_keys_are_up() {
        let chords = vec![ChordBinding {
            win: false,
            ctrl: false,
            alt: false,
            shift: false,
            vk: 0x2C,
            action: "capture.region".into(),
        }];
        let mut s = KeyState::new();
        let mut timing = KeyTiming::new();
        s.lwin = WinState::Held;
        s.consumed_vk = Some(0x2C);

        super::clear_stale_state(&mut s, &mut timing, false, false, 0x2C, false, false, false, false);
        assert_eq!(s.lwin, WinState::Up);
        assert_eq!(s.consumed_vk, None);
        assert_eq!(
            handle_key_at(&mut s, &mut timing, false, &chords, 0x2C, 0, false, true, false, false, false, false, 2000),
            HookDecision::Chord {
                action: "capture.region".into(),
                suppress_start: false,
            }
        );

        // Actual key repeat while physically held still swallows.
        super::clear_stale_state(&mut s, &mut timing, false, false, 0x2C, false, false, true, false);
        assert_eq!(s.consumed_vk, Some(0x2C));
        assert_eq!(
            handle_key_at(&mut s, &mut timing, false, &chords, 0x2C, 0, false, true, false, false, false, false, 2020),
            HookDecision::Swallow
        );
    }

    #[test]
    fn swallowed_pending_win_survives_clear_stale_state_for_win_e_chord() {
        let mut s = KeyState::new();
        let mut timing = KeyTiming::new();

        // Win down is swallowed when block=true, so GetAsyncKeyState(VK_LWIN) stays false.
        assert_eq!(
            handle_key_at(&mut s, &mut timing, true, &[], 0x5B, 0x5B, false, true, false, false, false, false, 1000),
            HookDecision::Swallow
        );
        assert_eq!(s.lwin, WinState::Pending);

        // Next keydown (E) runs clear_stale_state with lwin_down=false before handle_key_at.
        super::clear_stale_state(&mut s, &mut timing, false, false, 0x45, false, false, true, false);
        assert_eq!(s.lwin, WinState::Pending);
        assert_eq!(
            handle_key_at(&mut s, &mut timing, true, &[], 0x45, 0x12, false, false, false, false, false, false, 1020),
            HookDecision::StartChord {
                lwin: true,
                rwin: false,
                vk: 0x45,
                scan: 0x12,
                extended: false,
            }
        );
        assert_eq!(s.lwin, WinState::Forwarded);
    }

    #[test]
    fn start_chord_alt_release_while_in_flight_is_serialized() {
        let mut s = KeyState::new();
        let mut timing = KeyTiming::new();

        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0x5B, 0x5B, false, true, false, false, false, false, 1000, false),
            HookDecision::Swallow
        );
        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0xA4, 0x38, false, false, false, false, false, false, 1010, false),
            HookDecision::StartChord {
                lwin: true,
                rwin: false,
                vk: 0xA4,
                scan: 0x38,
                extended: false,
            }
        );
        assert_eq!(s.forwarded_vk, Some(0xA4));

        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0xA4, 0x38, true, false, false, false, false, false, 1015, true),
            HookDecision::ReleaseKey {
                vk: 0xA4,
                scan: 0x38,
                extended: false,
            }
        );
        assert_eq!(s.forwarded_vk, None);
    }

    #[test]
    fn start_chord_alt_release_after_win_up_while_in_flight_still_enters_and_serializes() {
        let mut s = KeyState::new();
        let mut timing = KeyTiming::new();

        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0x5B, 0x5B, false, true, false, false, false, false, 1000, false),
            HookDecision::Swallow
        );
        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0xA4, 0x38, false, false, false, false, false, false, 1010, false),
            HookDecision::StartChord {
                lwin: true,
                rwin: false,
                vk: 0xA4,
                scan: 0x38,
                extended: false,
            }
        );
        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0x5B, 0x5B, true, true, false, false, false, false, 1012, true),
            HookDecision::ReleaseWin(Side::Left)
        );
        assert!(s.any_win_active());

        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0xA4, 0x38, true, false, false, false, false, false, 1015, true),
            HookDecision::ReleaseKey {
                vk: 0xA4,
                scan: 0x38,
                extended: false,
            }
        );
        assert_eq!(s.forwarded_vk, None);
        assert!(!s.any_win_active());
    }

    #[test]
    fn start_chord_alt_release_after_send_completes_passes_through() {
        let mut s = KeyState::new();
        let mut timing = KeyTiming::new();

        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0x5B, 0x5B, false, true, false, false, false, false, 1000, false),
            HookDecision::Swallow
        );
        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0xA4, 0x38, false, false, false, false, false, false, 1010, false),
            HookDecision::StartChord {
                lwin: true,
                rwin: false,
                vk: 0xA4,
                scan: 0x38,
                extended: false,
            }
        );
        assert_eq!(
            super::handle_key_with_flight(&mut s, &mut timing, true, &[], 0xA4, 0x38, true, false, false, false, false, false, 1020, false),
            HookDecision::Pass
        );
        assert_eq!(s.forwarded_vk, None);
    }

    #[test]
    fn stale_forwarded_vk_clears_only_when_not_in_flight() {
        let mut s = KeyState::new();
        let mut timing = KeyTiming::new();
        s.forwarded_vk = Some(0xA4);

        super::clear_stale_state_with_flight(&mut s, &mut timing, false, false, 0x41, false, false, true, false, true);
        assert_eq!(s.forwarded_vk, Some(0xA4));

        super::clear_stale_state_with_flight(&mut s, &mut timing, false, false, 0x41, false, false, true, false, false);
        assert_eq!(s.forwarded_vk, None);
    }
}
