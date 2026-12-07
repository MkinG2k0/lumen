//! Страховочный контур против системного меню «Пуск» (`StartMenuExperienceHost.exe`)
//! и системного поиска Windows (`SearchHost.exe` / `SearchApp.exe`).
//!
//! Низкоуровневый хук `WH_KEYBOARD_LL` может быть обойдён из-за UIPI (когда в фокусе
//! окно с правами администратора), гонки при быстром двойном нажатии `Win` или
//! сторонних хуков. `SetWinEventHook` ловит появление/снятие cloak у окна
//! `Windows.UI.Core.CoreWindow` системного меню или поиска и мгновенно гасит его,
//! синхронизируя состояние с кастомным меню Lumen.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::AppHandle;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    TerminateProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowExW, GetClassNameW, GetForegroundWindow, GetMessageW,
    GetShellWindow, GetWindowThreadProcessId, IsWindow, IsWindowVisible, PeekMessageW,
    PostMessageW, PostThreadMessageW, SetForegroundWindow, SetWindowPos, ShowWindowAsync,
    TranslateMessage, EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, HWND_BOTTOM, HWND_TOPMOST, MSG,
    OBJID_WINDOW, PM_NOREMOVE, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNA, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CLOSE, WM_KEYDOWN, WM_KEYUP,
};

use super::guardian::{self, BootPlan};

const EVENT_OBJECT_UNCLOAKED: u32 = 0x8018;
const WM_ACTIVATE: u32 = 0x0006;
const WM_WAKE: u32 = WM_APP + 2;

const RECENT_WIN_SUPPRESS_MS: u64 = 700;
const GUARD_TOGGLE_DEBOUNCE_MS: u64 = 350;
const REINSTALL_COOLDOWN_MS: u64 = 2000;
const BURST_THROTTLE_MS: u64 = 40;
const ESCAPE_SUPPRESS_MS: u64 = 180;
const PID_CACHE_TTL_MS: u64 = 5000;

const SHELL_TRANSITION_CLASSES: &[&str] =
    &["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "ForegroundStaging"];

const CORE_WINDOW_CLASS_UTF16: &[u16] = &[
    b'W' as u16, b'i' as u16, b'n' as u16, b'd' as u16, b'o' as u16, b'w' as u16, b's' as u16,
    b'.' as u16, b'U' as u16, b'I' as u16, b'.' as u16, b'C' as u16, b'o' as u16, b'r' as u16,
    b'e' as u16, b'.' as u16, b'C' as u16, b'o' as u16, b'r' as u16, b'e' as u16, b'W' as u16,
    b'i' as u16, b'n' as u16, b'd' as u16, b'o' as u16, b'w' as u16,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeShellKind {
    StartMenu,
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GuardAction {
    DismissOnly,
    DismissAndRefocusCustom,
    DismissAndToggleCustom,
}

enum Cmd {
    Sync { ack: Sender<()> },
    Stop { ack: Sender<()> },
}

struct WorkItem {
    hwnd_raw: isize,
    kind: NativeShellKind,
    event: u32,
    action: GuardAction,
    custom_open: bool,
    recent_win_ms: u64,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static ROOT: OnceLock<PathBuf> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(false);
static OWNED_BY_ME: AtomicBool = AtomicBool::new(false);
static TOUCHED_START: AtomicBool = AtomicBool::new(false);
static TOUCHED_SEARCH: AtomicBool = AtomicBool::new(false);
static LAST_START_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_SEARCH_HWND: AtomicIsize = AtomicIsize::new(0);
static GUARD_TID: AtomicU32 = AtomicU32::new(0);
static LAST_EXTERNAL_FG: AtomicIsize = AtomicIsize::new(0);
static LAST_START_DISMISS_MS: AtomicU64 = AtomicU64::new(0);
static LAST_SEARCH_DISMISS_MS: AtomicU64 = AtomicU64::new(0);
static LAST_GUARD_TOGGLE_MS: AtomicU64 = AtomicU64::new(0);
static LAST_GUARD_ESCAPE_MS: AtomicU64 = AtomicU64::new(0);
static LAST_REINSTALL_MS: AtomicU64 = AtomicU64::new(0);
static CACHED_START_PID: AtomicU32 = AtomicU32::new(0);
static CACHED_START_PID_MS: AtomicU64 = AtomicU64::new(0);
static CACHED_SEARCH_PID: AtomicU32 = AtomicU32::new(0);
static CACHED_SEARCH_PID_MS: AtomicU64 = AtomicU64::new(0);

static START: Mutex<()> = Mutex::new(());
static CMD_TX: OnceLock<Sender<Cmd>> = OnceLock::new();
static WORK_TX: OnceLock<Sender<WorkItem>> = OnceLock::new();

fn marker_path(root: &Path) -> PathBuf {
    root.join("start-hidden")
}

pub fn init(app: AppHandle) {
    let _ = APP.set(app);
}

pub fn boot(root: &Path, want_blocked: bool) {
    let _ = ROOT.set(root.to_path_buf());
    let path = marker_path(root);
    let owner = guardian::read_owner(&path);
    let other_owns =
        owner.is_some_and(|pid| pid != std::process::id() && guardian::process_alive(pid));
    match guardian::boot_plan(other_owns, owner.is_some(), want_blocked) {
        BootPlan::Restore | BootPlan::RestoreThenApply => {
            restore_native_shell_hosts(true);
            let _ = std::fs::remove_file(&path);
        }
        BootPlan::Leave | BootPlan::Apply => {}
    }
}

pub fn restore_for_dead_owner(root: &Path, pid: u32) {
    let path = marker_path(root);
    if guardian::read_owner(&path) == Some(pid) {
        restore_native_shell_hosts(true);
        let _ = std::fs::remove_file(&path);
    }
}

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
    if enabled {
        if let Some(root) = ROOT.get() {
            let path = marker_path(root);
            if std::fs::write(&path, std::process::id().to_string()).is_ok() {
                OWNED_BY_ME.store(true, Ordering::SeqCst);
                guardian::ensure_guardian(root);
            }
        }
        let Ok(tx) = ensure() else {
            return;
        };
        let (ack_tx, ack_rx) = mpsc::channel();
        if tx.send(Cmd::Sync { ack: ack_tx }).is_ok() {
            wake();
            let _ = ack_rx.recv_timeout(Duration::from_secs(2));
        }
        return;
    }

    if let Some(tx) = CMD_TX.get() {
        let (ack_tx, ack_rx) = mpsc::channel();
        if tx.send(Cmd::Sync { ack: ack_tx }).is_ok() {
            wake();
            let _ = ack_rx.recv_timeout(Duration::from_secs(2));
        }
    }
    restore_if_owned(true);
}

pub fn restore_on_exit() {
    ENABLED.store(false, Ordering::SeqCst);
    restore_if_owned(true);
}

pub fn shutdown() {
    ENABLED.store(false, Ordering::SeqCst);
    if let Some(tx) = CMD_TX.get() {
        let (ack_tx, ack_rx) = mpsc::channel();
        if tx.send(Cmd::Stop { ack: ack_tx }).is_ok() {
            wake();
            let _ = ack_rx.recv_timeout(Duration::from_millis(300));
        }
    }
    restore_if_owned(true);
}

fn ensure() -> Result<Sender<Cmd>, String> {
    let _guard = START.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(tx) = CMD_TX.get() {
        return Ok(tx.clone());
    }

    let (work_tx, work_rx) = mpsc::channel();
    thread::Builder::new()
        .name("lumen-start-guard-work".into())
        .spawn(move || dismiss_worker(work_rx))
        .map_err(|err| format!("Поток закрытия Пуска не запустился: {err}"))?;
    let _ = WORK_TX.set(work_tx);

    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    thread::Builder::new()
        .name("lumen-start-guard".into())
        .spawn(move || pump(cmd_rx, ready_tx))
        .map_err(|err| format!("Поток контроля Пуска не запустился: {err}"))?;

    let tid = ready_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "Поток контроля Пуска не инициализировался".to_string())?;
    GUARD_TID.store(tid, Ordering::Release);
    let _ = CMD_TX.set(cmd_tx.clone());
    Ok(cmd_tx)
}

fn wake() {
    let tid = GUARD_TID.load(Ordering::Acquire);
    if tid == 0 {
        return;
    }
    unsafe {
        let _ = PostThreadMessageW(tid, WM_WAKE, WPARAM(0), LPARAM(0));
    }
}

#[allow(dead_code)]
fn is_core_window_class(class: &str) -> bool {
    class == "Windows.UI.Core.CoreWindow"
}

#[allow(dead_code)]
fn is_shell_transition_class(class: &str) -> bool {
    SHELL_TRANSITION_CLASSES.contains(&class)
}

fn utf16_eq_ascii(wide: &[u16], ascii: &str) -> bool {
    wide.len() == ascii.len() && wide.iter().zip(ascii.bytes()).all(|(&w, b)| w == u16::from(b))
}

pub(crate) fn is_suppressing_escape() -> bool {
    let last = LAST_GUARD_ESCAPE_MS.load(Ordering::Acquire);
    if last == 0 {
        return false;
    }
    let now = crate::shell::winkey::monotonic_ms();
    now.saturating_sub(last) <= ESCAPE_SUPPRESS_MS
}

pub(crate) fn is_protected_shell_window(hwnd: HWND) -> bool {
    if native_shell_kind(hwnd).is_some() {
        return true;
    }
    if hwnd.0.is_null() {
        return false;
    }
    let mut buf = [0u16; 40];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    let slice = &buf[..len as usize];
    SHELL_TRANSITION_CLASSES
        .iter()
        .any(|class| utf16_eq_ascii(slice, class))
}

pub(crate) fn is_start_transition_for_dismiss(hwnd: HWND) -> bool {
    if native_shell_kind(hwnd) == Some(NativeShellKind::StartMenu) && is_window_really_visible(hwnd)
    {
        return true;
    }
    if hwnd.0.is_null() {
        return false;
    }
    let mut buf = [0u16; 40];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    utf16_eq_ascii(&buf[..len as usize], "ForegroundStaging")
}

fn classify_native_exe_path(path: &str) -> Option<NativeShellKind> {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path).trim();
    if file.eq_ignore_ascii_case("StartMenuExperienceHost.exe") {
        Some(NativeShellKind::StartMenu)
    } else if file.eq_ignore_ascii_case("SearchHost.exe")
        || file.eq_ignore_ascii_case("SearchApp.exe")
    {
        Some(NativeShellKind::Search)
    } else {
        None
    }
}

fn decide_native_action(
    kind: NativeShellKind,
    now_ms: u64,
    last_win_handled_ms: u64,
    last_custom_toggle_ms: u64,
    last_guard_toggle_ms: u64,
    custom_open: bool,
) -> GuardAction {
    if kind == NativeShellKind::Search {
        return GuardAction::DismissOnly;
    }

    let recently_handled = (last_win_handled_ms > 0
        && now_ms.saturating_sub(last_win_handled_ms) <= RECENT_WIN_SUPPRESS_MS)
        || (last_custom_toggle_ms > 0
            && now_ms.saturating_sub(last_custom_toggle_ms) <= RECENT_WIN_SUPPRESS_MS);
    let debounced = last_guard_toggle_ms > 0
        && now_ms.saturating_sub(last_guard_toggle_ms) <= GUARD_TOGGLE_DEBOUNCE_MS;

    if recently_handled || debounced {
        if custom_open {
            GuardAction::DismissAndRefocusCustom
        } else {
            GuardAction::DismissOnly
        }
    } else {
        GuardAction::DismissAndToggleCustom
    }
}

fn is_core_window_hwnd(hwnd: HWND) -> bool {
    let mut buf = [0u16; 40];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    &buf[..len as usize] == CORE_WINDOW_CLASS_UTF16
}

fn query_process_image_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn native_shell_kind(hwnd: HWND) -> Option<NativeShellKind> {
    if hwnd.0.is_null() || !is_core_window_hwnd(hwnd) {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return None;
    }
    let now = crate::shell::winkey::monotonic_ms();
    let cached_start_pid = CACHED_START_PID.load(Ordering::Acquire);
    let cached_start_ms = CACHED_START_PID_MS.load(Ordering::Acquire);
    if cached_start_pid == pid
        && cached_start_ms > 0
        && now.saturating_sub(cached_start_ms) < PID_CACHE_TTL_MS
    {
        return Some(NativeShellKind::StartMenu);
    }
    let cached_search_pid = CACHED_SEARCH_PID.load(Ordering::Acquire);
    let cached_search_ms = CACHED_SEARCH_PID_MS.load(Ordering::Acquire);
    if cached_search_pid == pid
        && cached_search_ms > 0
        && now.saturating_sub(cached_search_ms) < PID_CACHE_TTL_MS
    {
        return Some(NativeShellKind::Search);
    }
    let path = query_process_image_path(pid)?;
    match classify_native_exe_path(&path) {
        Some(NativeShellKind::StartMenu) => {
            CACHED_START_PID.store(pid, Ordering::Release);
            CACHED_START_PID_MS.store(now, Ordering::Release);
            if cached_search_pid == pid {
                CACHED_SEARCH_PID.store(0, Ordering::Release);
            }
            Some(NativeShellKind::StartMenu)
        }
        Some(NativeShellKind::Search) => {
            CACHED_SEARCH_PID.store(pid, Ordering::Release);
            CACHED_SEARCH_PID_MS.store(now, Ordering::Release);
            if cached_start_pid == pid {
                CACHED_START_PID.store(0, Ordering::Release);
            }
            Some(NativeShellKind::Search)
        }
        None => {
            if cached_start_pid == pid {
                CACHED_START_PID.store(0, Ordering::Release);
            }
            if cached_search_pid == pid {
                CACHED_SEARCH_PID.store(0, Ordering::Release);
            }
            None
        }
    }
}

fn is_window_really_visible(hwnd: HWND) -> bool {
    if hwnd.0.is_null() || unsafe { !IsWindow(Some(hwnd)).as_bool() } {
        return false;
    }
    if unsafe { !IsWindowVisible(hwnd).as_bool() } {
        return false;
    }
    let mut cloaked = 0u32;
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
    };
    ok && cloaked == 0
}

fn is_native_active(hwnd: HWND) -> bool {
    if hwnd.0.is_null() || unsafe { !IsWindow(Some(hwnd)).as_bool() } {
        return false;
    }
    is_window_really_visible(hwnd) || unsafe { GetForegroundWindow() == hwnd }
}

fn deactivate_native(native_hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(Some(native_hwnd), WM_ACTIVATE, WPARAM(0), LPARAM(0));
        let _ = PostMessageW(
            Some(native_hwnd),
            WM_KEYDOWN,
            WPARAM(VK_ESCAPE.0 as usize),
            LPARAM(0),
        );
        let _ = PostMessageW(
            Some(native_hwnd),
            WM_KEYUP,
            WPARAM(VK_ESCAPE.0 as usize),
            LPARAM(0),
        );
    }
}

struct Hooks {
    fg: HWINEVENTHOOK,
    uncloaked: HWINEVENTHOOK,
    show: HWINEVENTHOOK,
}

impl Hooks {
    const fn empty() -> Self {
        Self {
            fg: HWINEVENTHOOK(std::ptr::null_mut()),
            uncloaked: HWINEVENTHOOK(std::ptr::null_mut()),
            show: HWINEVENTHOOK(std::ptr::null_mut()),
        }
    }

    fn is_installed(&self) -> bool {
        !self.fg.0.is_null() || !self.uncloaked.0.is_null() || !self.show.0.is_null()
    }

    fn install(&mut self) {
        if self.is_installed() {
            return;
        }
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        unsafe {
            self.fg = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            );
            self.uncloaked = SetWinEventHook(
                EVENT_OBJECT_UNCLOAKED,
                EVENT_OBJECT_UNCLOAKED,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            );
            self.show = SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_SHOW,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            );
        }
    }

    fn uninstall(&mut self) {
        unsafe {
            if !self.fg.0.is_null() {
                let _ = UnhookWinEvent(self.fg);
                self.fg = HWINEVENTHOOK(std::ptr::null_mut());
            }
            if !self.uncloaked.0.is_null() {
                let _ = UnhookWinEvent(self.uncloaked);
                self.uncloaked = HWINEVENTHOOK(std::ptr::null_mut());
            }
            if !self.show.0.is_null() {
                let _ = UnhookWinEvent(self.show);
                self.show = HWINEVENTHOOK(std::ptr::null_mut());
            }
        }
    }
}

fn mark_touched(hwnd: HWND, kind: NativeShellKind) {
    match kind {
        NativeShellKind::StartMenu => {
            TOUCHED_START.store(true, Ordering::SeqCst);
            LAST_START_HWND.store(hwnd.0 as isize, Ordering::Release);
        }
        NativeShellKind::Search => {
            TOUCHED_SEARCH.store(true, Ordering::SeqCst);
            LAST_SEARCH_HWND.store(hwnd.0 as isize, Ordering::Release);
        }
    }
}

fn hide_native_immediately(hwnd: HWND, kind: NativeShellKind) {
    mark_touched(hwnd, kind);
    unsafe {
        let _ = ShowWindowAsync(hwnd, SW_HIDE);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_ASYNCWINDOWPOS | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_HIDEWINDOW,
        );
    }
}

fn should_restore_native_window(visible: bool, touched: bool, force_all: bool) -> bool {
    !visible || touched || force_all
}

fn collect_native_shell_pids() -> Vec<(u32, NativeShellKind)> {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing(),
    );
    let mut out = Vec::new();
    for (pid, process) in system.processes() {
        let name = process.name().to_string_lossy();
        if let Some(kind) = classify_native_exe_path(&name) {
            let pid_u32 = pid.as_u32();
            if pid_u32 != 0 && !out.iter().any(|(seen, _)| *seen == pid_u32) {
                out.push((pid_u32, kind));
            }
        }
    }
    out
}

fn find_native_core_windows() -> Vec<(HWND, u32, NativeShellKind)> {
    let mut out = Vec::new();
    let mut after: Option<HWND> = None;
    unsafe {
        for _ in 0..64 {
            let Ok(hwnd) =
                FindWindowExW(None, after, w!("Windows.UI.Core.CoreWindow"), None)
            else {
                break;
            };
            if hwnd.0.is_null() {
                break;
            }
            if let Some(kind) = native_shell_kind(hwnd) {
                let mut pid = 0u32;
                let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid != 0 && !out.iter().any(|(seen, _, _)| *seen == hwnd) {
                    out.push((hwnd, pid, kind));
                }
            }
            after = Some(hwnd);
        }
        for (raw, fallback_kind) in [
            (LAST_START_HWND.load(Ordering::Acquire), NativeShellKind::StartMenu),
            (LAST_SEARCH_HWND.load(Ordering::Acquire), NativeShellKind::Search),
        ] {
            if raw == 0 {
                continue;
            }
            let hwnd = HWND(raw as *mut std::ffi::c_void);
            if !IsWindow(Some(hwnd)).as_bool() || out.iter().any(|(seen, _, _)| *seen == hwnd) {
                continue;
            }
            let kind = native_shell_kind(hwnd).unwrap_or(fallback_kind);
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != 0 {
                out.push((hwnd, pid, kind));
            }
        }
    }
    out
}

fn restore_native_host_process(pid: u32, fallback_hwnds: &[HWND]) -> bool {
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let ok = TerminateProcess(handle, 0).is_ok();
            let _ = CloseHandle(handle);
            if ok {
                return true;
            }
        }
        let mut restored = false;
        for &hwnd in fallback_hwnds {
            if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
                continue;
            }
            let _ = ShowWindowAsync(hwnd, SW_SHOWNA);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_ASYNCWINDOWPOS | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            restored = true;
        }
        restored
    }
}

fn restore_native_shell_hosts(force_all: bool) {
    let touched_start = TOUCHED_START.swap(false, Ordering::SeqCst);
    let touched_search = TOUCHED_SEARCH.swap(false, Ordering::SeqCst);
    let pids = collect_native_shell_pids();
    let windows = find_native_core_windows();
    let mut restored_count = 0usize;

    for (pid, kind) in pids {
        let hwnds: Vec<HWND> = windows
            .iter()
            .filter_map(|&(hwnd, win_pid, _)| (win_pid == pid).then_some(hwnd))
            .collect();
        let any_hidden = hwnds
            .iter()
            .any(|&hwnd| unsafe { !IsWindowVisible(hwnd).as_bool() });
        let touched = match kind {
            NativeShellKind::StartMenu => touched_start,
            NativeShellKind::Search => touched_search,
        };
        if !should_restore_native_window(!any_hidden, touched, force_all) {
            continue;
        }
        if restore_native_host_process(pid, &hwnds) {
            restored_count += 1;
        }
    }

    if restored_count > 0 {
        CACHED_START_PID.store(0, Ordering::Release);
        CACHED_SEARCH_PID.store(0, Ordering::Release);
        LAST_START_HWND.store(0, Ordering::Release);
        LAST_SEARCH_HWND.store(0, Ordering::Release);
        crate::core::debug::note(
            "info",
            format!("нативный Пуск: восстановлено хостов {restored_count}"),
        );
    }
}

fn restore_if_owned(force_all: bool) {
    let owned = OWNED_BY_ME.swap(false, Ordering::SeqCst);
    let marker_mine = ROOT
        .get()
        .is_some_and(|root| guardian::read_owner(&marker_path(root)) == Some(std::process::id()));
    if !owned && !marker_mine {
        if TOUCHED_START.load(Ordering::SeqCst) || TOUCHED_SEARCH.load(Ordering::SeqCst) {
            restore_native_shell_hosts(false);
        }
        return;
    }
    restore_native_shell_hosts(force_all);
    if let Some(root) = ROOT.get() {
        let _ = std::fs::remove_file(marker_path(root));
    }
}

fn drain_cmds(rx: &Receiver<Cmd>, hooks: &mut Hooks) -> bool {
    while let Ok(cmd) = rx.try_recv() {
        match cmd {
            Cmd::Sync { ack } => {
                if ENABLED.load(Ordering::SeqCst) {
                    hooks.install();
                    let fg = unsafe { GetForegroundWindow() };
                    if let Some(kind) = native_shell_kind(fg) {
                        if is_window_really_visible(fg) {
                            hide_native_immediately(fg, kind);
                            deactivate_native(fg);
                            focus_fallback_window(fg);
                        }
                    }
                } else {
                    hooks.uninstall();
                }
                let _ = ack.send(());
            }
            Cmd::Stop { ack } => {
                hooks.uninstall();
                let _ = ack.send(());
                return true;
            }
        }
    }
    false
}

fn pump(rx: Receiver<Cmd>, ready_tx: Sender<u32>) {
    let tid = unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    GUARD_TID.store(tid, Ordering::Release);
    let _ = ready_tx.send(tid);

    let mut hooks = Hooks::empty();
    if drain_cmds(&rx, &mut hooks) {
        GUARD_TID.store(0, Ordering::Release);
        return;
    }

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_WAKE {
                if drain_cmds(&rx, &mut hooks) {
                    break;
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    hooks.uninstall();
    GUARD_TID.store(0, Ordering::Release);
}

fn claim_burst_slot(kind: NativeShellKind, now: u64) -> bool {
    let slot = match kind {
        NativeShellKind::StartMenu => &LAST_START_DISMISS_MS,
        NativeShellKind::Search => &LAST_SEARCH_DISMISS_MS,
    };
    let prev = slot.load(Ordering::Acquire);
    if prev > 0 && now.saturating_sub(prev) < BURST_THROTTLE_MS {
        return false;
    }
    slot.compare_exchange(prev, now, Ordering::SeqCst, Ordering::Relaxed)
        .is_ok()
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if !ENABLED.load(Ordering::Acquire)
        || id_object != OBJID_WINDOW.0
        || id_child != 0
        || hwnd.0.is_null()
    {
        return;
    }

    let kind = native_shell_kind(hwnd);
    if event == EVENT_SYSTEM_FOREGROUND && kind.is_none() {
        if !is_protected_shell_window(hwnd) {
            LAST_EXTERNAL_FG.store(hwnd.0 as isize, Ordering::Release);
        }
        return;
    }
    let Some(kind) = kind else {
        return;
    };
    if !is_window_really_visible(hwnd) {
        return;
    }

    // Немедленно скрываем и деактивируем системное окно в синхронной части WinEvent,
    // чтобы оно не мелькало и не перехватывало ввод до воркера.
    hide_native_immediately(hwnd, kind);
    deactivate_native(hwnd);

    let now = crate::shell::winkey::monotonic_ms();
    if !claim_burst_slot(kind, now) {
        return;
    }

    if kind == NativeShellKind::StartMenu {
        let prev_reinstall = LAST_REINSTALL_MS.load(Ordering::Acquire);
        if prev_reinstall == 0 || now.saturating_sub(prev_reinstall) >= REINSTALL_COOLDOWN_MS {
            LAST_REINSTALL_MS.store(now, Ordering::Release);
            crate::shell::winkey::reinstall_hook();
        }
    }

    let last_win = crate::shell::winkey::last_handled_ms();
    let last_custom = crate::shell::dock::start_menu::last_win_toggle_ms();
    let last_guard = LAST_GUARD_TOGGLE_MS.load(Ordering::Acquire);
    let custom_open = crate::shell::dock::start_menu::is_open();

    let action = decide_native_action(kind, now, last_win, last_custom, last_guard, custom_open);
    if action == GuardAction::DismissAndToggleCustom {
        LAST_GUARD_TOGGLE_MS.store(now, Ordering::Release);
    }

    let recent_win_ms = if last_win > 0 {
        now.saturating_sub(last_win)
    } else {
        u64::MAX
    };

    if let Some(tx) = WORK_TX.get() {
        let _ = tx.send(WorkItem {
            hwnd_raw: hwnd.0 as isize,
            kind,
            event,
            action,
            custom_open,
            recent_win_ms,
        });
    }
}

fn send_escape_if_foreground(native_hwnd: HWND) {
    unsafe {
        if GetForegroundWindow() != native_hwnd {
            return;
        }
        LAST_GUARD_ESCAPE_MS.store(crate::shell::winkey::monotonic_ms(), Ordering::Release);
        let _ = PostMessageW(
            Some(native_hwnd),
            WM_KEYDOWN,
            WPARAM(VK_ESCAPE.0 as usize),
            LPARAM(0),
        );
        let _ = PostMessageW(
            Some(native_hwnd),
            WM_KEYUP,
            WPARAM(VK_ESCAPE.0 as usize),
            LPARAM(0),
        );
        if GetForegroundWindow() != native_hwnd {
            return;
        }
        let inputs = [esc_input(false), esc_input(true)];
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn esc_input(up: bool) -> INPUT {
    let flags = if up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS::default()
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_ESCAPE,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: crate::shell::winkey::SELF_TAG,
            },
        },
    }
}

fn focus_fallback_window(native_hwnd: HWND) {
    unsafe {
        let candidate = LAST_EXTERNAL_FG.load(Ordering::Acquire);
        let mut target = HWND(candidate as *mut std::ffi::c_void);
        let valid_candidate = !target.0.is_null()
            && target != native_hwnd
            && IsWindow(Some(target)).as_bool()
            && IsWindowVisible(target).as_bool()
            && !is_protected_shell_window(target);
        if !valid_candidate {
            target = GetShellWindow();
        }
        if target.0.is_null() || target == native_hwnd {
            return;
        }
        let current_thread = GetCurrentThreadId();
        let native_thread = GetWindowThreadProcessId(native_hwnd, None);
        let attached = native_thread != 0
            && native_thread != current_thread
            && AttachThreadInput(current_thread, native_thread, true).as_bool();
        let _ = SetForegroundWindow(target);
        if attached {
            let _ = AttachThreadInput(current_thread, native_thread, false);
        }
    }
}

fn dismiss_only(native_hwnd: HWND, kind: NativeShellKind) {
    hide_native_immediately(native_hwnd, kind);
    deactivate_native(native_hwnd);
    send_escape_if_foreground(native_hwnd);
    focus_fallback_window(native_hwnd);
    for (idx, delay) in [15u64, 35, 70].into_iter().enumerate() {
        thread::sleep(Duration::from_millis(delay));
        if !is_native_active(native_hwnd) {
            break;
        }
        hide_native_immediately(native_hwnd, kind);
        deactivate_native(native_hwnd);
        send_escape_if_foreground(native_hwnd);
        focus_fallback_window(native_hwnd);
        if idx == 2 && is_native_active(native_hwnd) {
            unsafe {
                let _ = PostMessageW(Some(native_hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn verify_refocus_custom(app: &AppHandle, native_hwnd: HWND, kind: NativeShellKind) {
    for (idx, delay) in [15u64, 35, 70].into_iter().enumerate() {
        thread::sleep(Duration::from_millis(delay));
        if !is_native_active(native_hwnd) {
            break;
        }
        hide_native_immediately(native_hwnd, kind);
        deactivate_native(native_hwnd);
        send_escape_if_foreground(native_hwnd);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            crate::shell::dock::start_menu::refocus_if_open(&handle);
        });
        if idx == 2 && is_native_active(native_hwnd) {
            unsafe {
                let _ = PostMessageW(Some(native_hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn dismiss_worker(rx: Receiver<WorkItem>) {
    while let Ok(item) = rx.recv() {
        let native_hwnd = HWND(item.hwnd_raw as *mut std::ffi::c_void);
        let fg_is_native = unsafe { GetForegroundWindow() == native_hwnd };
        crate::core::debug::note(
            "debug",
            format!(
                "start-guard kind={:?} ev=0x{:04X} action={:?} custom_open={} recent_win_ms={} fg_is_native={}",
                item.kind, item.event, item.action, item.custom_open, item.recent_win_ms, fg_is_native
            ),
        );

        let Some(app) = APP.get() else {
            dismiss_only(native_hwnd, item.kind);
            continue;
        };

        match item.action {
            GuardAction::DismissAndRefocusCustom => {
                hide_native_immediately(native_hwnd, item.kind);
                deactivate_native(native_hwnd);
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    crate::shell::dock::start_menu::refocus_if_open(&handle);
                });
                verify_refocus_custom(app, native_hwnd, item.kind);
            }
            GuardAction::DismissOnly => {
                dismiss_only(native_hwnd, item.kind);
            }
            GuardAction::DismissAndToggleCustom => {
                if !item.custom_open {
                    hide_native_immediately(native_hwnd, item.kind);
                    deactivate_native(native_hwnd);
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let _ = crate::shell::dock::start_menu::open_with_options(&handle, false);
                    });
                    verify_refocus_custom(app, native_hwnd, item.kind);
                } else {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        crate::shell::dock::start_menu::close(&handle);
                    });
                    dismiss_only(native_hwnd, item.kind);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        classify_native_exe_path, decide_native_action, is_core_window_class,
        is_shell_transition_class, should_restore_native_window, GuardAction, NativeShellKind,
    };

    #[test]
    fn should_restore_native_window_checks_visibility_touched_and_force() {
        assert!(should_restore_native_window(false, false, false));
        assert!(should_restore_native_window(true, true, false));
        assert!(should_restore_native_window(true, false, true));
        assert!(!should_restore_native_window(true, false, false));
    }

    #[test]
    fn recent_win_tap_with_custom_open_dismisses_and_refocuses_custom() {
        assert_eq!(
            decide_native_action(NativeShellKind::StartMenu, 1_500, 1_300, 0, 0, true),
            GuardAction::DismissAndRefocusCustom
        );
    }

    #[test]
    fn recent_win_tap_with_custom_closed_only_dismisses() {
        assert_eq!(
            decide_native_action(NativeShellKind::StartMenu, 1_500, 1_300, 0, 0, false),
            GuardAction::DismissOnly
        );
    }

    #[test]
    fn recent_custom_toggle_suppresses_guard_toggle() {
        assert_eq!(
            decide_native_action(NativeShellKind::StartMenu, 2_000, 0, 1_500, 0, false),
            GuardAction::DismissOnly
        );
        assert_eq!(
            decide_native_action(NativeShellKind::StartMenu, 2_000, 0, 1_500, 0, true),
            GuardAction::DismissAndRefocusCustom
        );
    }

    #[test]
    fn guard_debounce_prevents_double_toggle() {
        assert_eq!(
            decide_native_action(NativeShellKind::StartMenu, 3_000, 0, 0, 2_800, false),
            GuardAction::DismissOnly
        );
        assert_eq!(
            decide_native_action(NativeShellKind::StartMenu, 3_000, 0, 0, 2_800, true),
            GuardAction::DismissAndRefocusCustom
        );
    }

    #[test]
    fn unintercepted_native_open_toggles_custom_menu() {
        assert_eq!(
            decide_native_action(NativeShellKind::StartMenu, 5_000, 1_000, 1_000, 1_000, false),
            GuardAction::DismissAndToggleCustom
        );
        assert_eq!(
            decide_native_action(NativeShellKind::StartMenu, 5_000, 0, 0, 0, true),
            GuardAction::DismissAndToggleCustom
        );
    }

    #[test]
    fn search_host_always_dismisses_without_toggling_custom_menu() {
        assert_eq!(
            decide_native_action(NativeShellKind::Search, 5_000, 0, 0, 0, false),
            GuardAction::DismissOnly
        );
        assert_eq!(
            decide_native_action(NativeShellKind::Search, 1_500, 1_300, 1_300, 0, false),
            GuardAction::DismissOnly
        );
        assert_eq!(
            decide_native_action(NativeShellKind::Search, 5_000, 0, 0, 0, true),
            GuardAction::DismissOnly
        );
    }

    #[test]
    fn classifies_start_menu_and_search_hosts_only() {
        assert_eq!(
            classify_native_exe_path(
                r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe"
            ),
            Some(NativeShellKind::StartMenu)
        );
        assert_eq!(
            classify_native_exe_path("startmenuexperiencehost.exe"),
            Some(NativeShellKind::StartMenu)
        );
        assert_eq!(
            classify_native_exe_path(
                r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe"
            ),
            Some(NativeShellKind::Search)
        );
        assert_eq!(
            classify_native_exe_path("searchapp.exe"),
            Some(NativeShellKind::Search)
        );
        assert_eq!(
            classify_native_exe_path(
                r"C:\Windows\SystemApps\ShellExperienceHost_cw5n1h2txyewy\ShellExperienceHost.exe"
            ),
            None
        );
        assert_eq!(
            classify_native_exe_path(
                r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\TextInputHost.exe"
            ),
            None
        );
        assert_eq!(
            classify_native_exe_path(r"C:\Windows\explorer.exe"),
            None
        );
    }

    #[test]
    fn matches_only_core_window_class() {
        assert!(is_core_window_class("Windows.UI.Core.CoreWindow"));
        assert!(!is_core_window_class("Shell_TrayWnd"));
        assert!(!is_core_window_class("ApplicationFrameWindow"));
    }

    #[test]
    fn matches_only_shell_transition_classes() {
        assert!(is_shell_transition_class("Shell_TrayWnd"));
        assert!(is_shell_transition_class("Shell_SecondaryTrayWnd"));
        assert!(is_shell_transition_class("ForegroundStaging"));
        assert!(!is_shell_transition_class("Windows.UI.Core.CoreWindow"));
        assert!(!is_shell_transition_class("Progman"));
    }

    #[test]
    fn auto_dismiss_without_win_toggle_does_not_suppress_guard_toggle() {
        // When custom menu closed only via auto-dismiss (last_win_toggle_ms = 0) and hook missed
        // the Win key, start_guard still treats the native open as a real Win toggle.
        assert_eq!(
            decide_native_action(NativeShellKind::StartMenu, 5_000, 1_500, 0, 0, false),
            GuardAction::DismissAndToggleCustom
        );
    }
}
