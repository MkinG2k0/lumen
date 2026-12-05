//! Нижняя панель задач Windows: `ShowWindowAsync` на `Shell_TrayWnd`.
//! Синхронный `ShowWindow` шлёт сообщение и ждёт Explorer. Тот отвечает
//! в наше окно — если цикл сообщений ещё не крутится, старт встаёт навсегда.
//! Реестр, work area и AppBar не трогаем.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, IsWindowVisible, SetWindowPos, ShowWindowAsync,
    HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNA,
};

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static WANT_HIDDEN: AtomicBool = AtomicBool::new(false);
static OWNED_BY_ME: AtomicBool = AtomicBool::new(false);
static WATCHDOG_STARTED: AtomicBool = AtomicBool::new(false);
static HANDLERS_INSTALLED: AtomicBool = AtomicBool::new(false);
static GUARDIAN_SPAWNED: AtomicBool = AtomicBool::new(false);

const GUARDIAN_FLAG: &str = "--taskbar-guardian";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

#[link(name = "kernel32")]
extern "system" {
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
}

unsafe extern "system" fn console_ctrl_handler(_ctrl_type: u32) -> i32 {
    restore_on_exit();
    0
}

fn install_exit_handlers() {
    if HANDLERS_INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), 1);
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_on_exit();
        prev(info);
    }));
}

fn parse_guardian_args(args: &[String]) -> Option<(u32, PathBuf)> {
    let idx = args.iter().position(|arg| arg == GUARDIAN_FLAG)?;
    let pid_str = args.get(idx + 1)?;
    let pid = pid_str.trim().parse::<u32>().ok().filter(|&p| p > 0)?;
    let marker = args.get(idx + 2).map(|s| s.trim()).filter(|s| !s.is_empty())?;
    Some((pid, PathBuf::from(marker)))
}

pub fn maybe_run_guardian() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let Some((pid, marker)) = parse_guardian_args(&args) else {
        return false;
    };
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(handle, INFINITE);
            let _ = CloseHandle(handle);
        }
    }
    if read_owner(&marker) == Some(pid) {
        let _ = paint(true);
        let _ = std::fs::remove_file(&marker);
    }
    true
}

#[cfg(not(test))]
fn spawn_guardian(root: &Path) {
    if GUARDIAN_SPAWNED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        GUARDIAN_SPAWNED.store(false, Ordering::SeqCst);
        return;
    };
    let pid = std::process::id().to_string();
    let marker = marker_path(root);
    let spawn_with = |flags: u32| {
        Command::new(&exe)
            .arg(GUARDIAN_FLAG)
            .arg(&pid)
            .arg(&marker)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(flags)
            .spawn()
    };
    let launched = spawn_with(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB)
        .or_else(|_| spawn_with(CREATE_NO_WINDOW));
    if launched.is_err() {
        GUARDIAN_SPAWNED.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
fn spawn_guardian(_root: &Path) {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BootPlan {
    Leave,
    Restore,
    Hide,
    RestoreThenHide,
}

fn boot_plan(other_owns: bool, marker: bool, want_visible: bool) -> BootPlan {
    if other_owns {
        return BootPlan::Leave;
    }
    match (marker, want_visible) {
        (false, true) => BootPlan::Leave,
        (true, true) => BootPlan::Restore,
        (false, false) => BootPlan::Hide,
        (true, false) => BootPlan::RestoreThenHide,
    }
}

fn marker_path(root: &Path) -> PathBuf {
    root.join("taskbar-hidden")
}

fn read_owner(path: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(path).ok()?;
    text.trim().parse().ok()
}

fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => {
                let _ = CloseHandle(handle);
                true
            }
            Err(_) => false,
        }
    }
}

pub fn find_real_shell_tray_wnd() -> Option<HWND> {
    let self_pid = std::process::id();
    let mut after: Option<HWND> = None;
    unsafe {
        for _ in 0..16 {
            let Ok(hwnd) = FindWindowExW(None, after, w!("Shell_TrayWnd"), None) else {
                break;
            };
            if hwnd.0.is_null() {
                break;
            }
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != 0 && pid != self_pid {
                return Some(hwnd);
            }
            after = Some(hwnd);
        }
    }
    None
}

fn trays() -> Result<Vec<HWND>, String> {
    let mut out = Vec::new();
    let Some(primary) = find_real_shell_tray_wnd() else {
        return Err("Панель задач не найдена".into());
    };
    out.push(primary);
    unsafe {
        let mut after: Option<HWND> = None;
        for _ in 0..8 {
            let next = FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), None);
            let Ok(hwnd) = next else {
                break;
            };
            if hwnd.0.is_null() || out.iter().any(|item| item.0 == hwnd.0) {
                break;
            }
            out.push(hwnd);
            after = Some(hwnd);
        }
    }
    Ok(out)
}

fn should_rehide(want_hidden: bool, visible: bool) -> bool {
    want_hidden && visible
}

fn enforce_hidden_once() {
    if !WANT_HIDDEN.load(Ordering::SeqCst) {
        return;
    }
    let Ok(hwnds) = trays() else {
        return;
    };
    for hwnd in hwnds {
        if !WANT_HIDDEN.load(Ordering::SeqCst) {
            return;
        }
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
        if should_rehide(WANT_HIDDEN.load(Ordering::SeqCst), visible) {
            unsafe {
                let _ = ShowWindowAsync(hwnd, SW_HIDE);
            }
        }
    }
}

fn ensure_watchdog() {
    if WATCHDOG_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("lumen-taskbar-guard".into())
        .spawn(|| loop {
            std::thread::sleep(Duration::from_millis(250));
            enforce_hidden_once();
        });
}

fn paint(visible: bool) -> Result<(), String> {
    let hwnds = trays()?;
    let cmd = if visible { SW_SHOWNA } else { SW_HIDE };
    for hwnd in hwnds {
        unsafe {
            let _ = ShowWindowAsync(hwnd, cmd);
            if visible {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_ASYNCWINDOWPOS
                        | SWP_NOMOVE
                        | SWP_NOSIZE
                        | SWP_NOACTIVATE
                        | SWP_SHOWWINDOW,
                );
            }
        }
    }
    Ok(())
}

pub fn set_visible(root: &Path, visible: bool) -> Result<(), String> {
    let _ = ROOT.set(root.to_path_buf());
    let path = marker_path(root);
    if visible {
        WANT_HIDDEN.store(false, Ordering::SeqCst);
        OWNED_BY_ME.store(false, Ordering::SeqCst);
        paint(true)?;
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    if let Err(err) = std::fs::write(&path, std::process::id().to_string()) {
        return Err(format!("Не удалось запомнить состояние панели: {err}"));
    }
    WANT_HIDDEN.store(true, Ordering::SeqCst);
    OWNED_BY_ME.store(true, Ordering::SeqCst);
    if let Err(err) = paint(false) {
        WANT_HIDDEN.store(false, Ordering::SeqCst);
        OWNED_BY_ME.store(false, Ordering::SeqCst);
        let _ = std::fs::remove_file(&path);
        return Err(err);
    }
    install_exit_handlers();
    spawn_guardian(root);
    ensure_watchdog();
    Ok(())
}

pub fn boot(root: &Path, want_visible: bool) {
    let _ = ROOT.set(root.to_path_buf());
    let path = marker_path(root);
    let owner = read_owner(&path);
    let other_owns = owner.is_some_and(|pid| pid != std::process::id() && process_alive(pid));
    match boot_plan(other_owns, owner.is_some(), want_visible) {
        BootPlan::Leave => {}
        BootPlan::Restore => {
            if paint(true).is_ok() {
                let _ = std::fs::remove_file(&path);
            }
        }
        BootPlan::Hide => {
            if let Err(err) = set_visible(root, false) {
                crate::core::debug::note("error", format!("панель задач: {err}"));
            }
        }
        BootPlan::RestoreThenHide => {
            let _ = std::fs::remove_file(&path);
            if let Err(err) = set_visible(root, false) {
                crate::core::debug::note("error", format!("панель задач: {err}"));
            }
        }
    }
}

pub fn restore_on_exit() {
    WANT_HIDDEN.store(false, Ordering::SeqCst);
    let owned = OWNED_BY_ME.swap(false, Ordering::SeqCst);
    let marker_mine = ROOT
        .get()
        .is_some_and(|root| read_owner(&marker_path(root)) == Some(std::process::id()));
    if !owned && !marker_mine {
        return;
    }
    if paint(true).is_ok() {
        if let Some(root) = ROOT.get() {
            let _ = std::fs::remove_file(marker_path(root));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{boot_plan, parse_guardian_args, should_rehide, BootPlan};

    #[test]
    fn fresh_start_does_not_touch_taskbar() {
        assert_eq!(boot_plan(false, false, true), BootPlan::Leave);
    }

    #[test]
    fn other_lumen_keeps_ownership() {
        assert_eq!(boot_plan(true, true, true), BootPlan::Leave);
        assert_eq!(boot_plan(true, true, false), BootPlan::Leave);
    }

    #[test]
    fn dead_owner_is_restored_before_pref() {
        assert_eq!(boot_plan(false, true, true), BootPlan::Restore);
        assert_eq!(boot_plan(false, true, false), BootPlan::RestoreThenHide);
    }

    #[test]
    fn hidden_pref_hides_when_nobody_owns_it() {
        assert_eq!(boot_plan(false, false, false), BootPlan::Hide);
    }

    #[test]
    fn watchdog_only_rehides_visible_trays_when_hidden_is_wanted() {
        assert!(should_rehide(true, true));
        assert!(!should_rehide(true, false));
        assert!(!should_rehide(false, true));
        assert!(!should_rehide(false, false));
    }

    #[test]
    fn parses_guardian_cli_args_and_rejects_invalid_inputs() {
        let args = vec![
            "lumen.exe".into(),
            "--taskbar-guardian".into(),
            "4242".into(),
            r"C:\Temp\taskbar-hidden".into(),
        ];
        assert_eq!(
            parse_guardian_args(&args),
            Some((4242, PathBuf::from(r"C:\Temp\taskbar-hidden")))
        );

        assert_eq!(parse_guardian_args(&["lumen.exe".into()]), None);
        assert_eq!(
            parse_guardian_args(&["lumen.exe".into(), "--taskbar-guardian".into()]),
            None
        );
        assert_eq!(
            parse_guardian_args(&[
                "lumen.exe".into(),
                "--taskbar-guardian".into(),
                "0".into(),
                r"C:\Temp\taskbar-hidden".into(),
            ]),
            None
        );
        assert_eq!(
            parse_guardian_args(&[
                "lumen.exe".into(),
                "--taskbar-guardian".into(),
                "abc".into(),
                r"C:\Temp\taskbar-hidden".into(),
            ]),
            None
        );
        assert_eq!(
            parse_guardian_args(&[
                "lumen.exe".into(),
                "--taskbar-guardian".into(),
                "123".into(),
                "   ".into(),
            ]),
            None
        );
    }
}
