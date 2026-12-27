//! Нижняя панель задач Windows: `ShowWindowAsync` на `Shell_TrayWnd`.
//! Синхронный `ShowWindow` шлёт сообщение и ждёт Explorer. Тот отвечает
//! в наше окно — если цикл сообщений ещё не крутится, старт встаёт навсегда.
//! Реестр, work area и AppBar не трогаем.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, IsWindowVisible, SetWindowPos, ShowWindowAsync,
    HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNA,
};

use super::guardian::{self, BootPlan};

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static WANT_HIDDEN: AtomicBool = AtomicBool::new(false);
static OWNED_BY_ME: AtomicBool = AtomicBool::new(false);
static WATCHDOG_STARTED: AtomicBool = AtomicBool::new(false);

fn marker_path(root: &Path) -> PathBuf {
    root.join("taskbar-hidden")
}

pub fn restore_for_dead_owner(root: &Path, pid: u32) {
    restore_legacy_marker(&marker_path(root), pid);
}

pub fn restore_legacy_marker(marker: &Path, pid: u32) {
    if guardian::read_owner(marker) == Some(pid) && paint(true).is_ok() {
        let _ = std::fs::remove_file(marker);
    }
}

pub fn find_real_shell_tray_wnd() -> Option<HWND> {
    let self_pid = std::process::id();
    let mut after: Option<HWND> = None;
    let mut fallback: Option<HWND> = None;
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
                let has_notify = FindWindowExW(Some(hwnd), None, w!("TrayNotifyWnd"), None)
                    .ok()
                    .is_some_and(|child| !child.0.is_null());
                if has_notify {
                    return Some(hwnd);
                }
                if fallback.is_none() {
                    fallback = Some(hwnd);
                }
            }
            after = Some(hwnd);
        }
    }
    fallback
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
        let owned = OWNED_BY_ME.swap(false, Ordering::SeqCst);
        let marker_mine = guardian::read_owner(&path) == Some(std::process::id());
        if !owned && !marker_mine {
            return Ok(());
        }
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
    guardian::ensure_guardian(root);
    ensure_watchdog();
    Ok(())
}

pub fn boot(root: &Path, want_visible: bool) {
    let _ = ROOT.set(root.to_path_buf());
    let path = marker_path(root);
    let owner = guardian::read_owner(&path);
    let other_owns =
        owner.is_some_and(|pid| pid != std::process::id() && guardian::process_alive(pid));
    match guardian::boot_plan(other_owns, owner.is_some(), !want_visible) {
        BootPlan::Leave => {}
        BootPlan::Restore => {
            if paint(true).is_ok() {
                let _ = std::fs::remove_file(&path);
            }
        }
        BootPlan::Apply => {
            if let Err(err) = set_visible(root, false) {
                crate::core::debug::note("error", format!("панель задач: {err}"));
            }
        }
        BootPlan::RestoreThenApply => {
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
        .is_some_and(|root| guardian::read_owner(&marker_path(root)) == Some(std::process::id()));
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
    use super::should_rehide;
    use crate::shell::guardian::{boot_plan, BootPlan};

    #[test]
    fn fresh_start_does_not_touch_taskbar() {
        assert_eq!(boot_plan(false, false, false), BootPlan::Leave);
    }

    #[test]
    fn other_lumen_keeps_ownership() {
        assert_eq!(boot_plan(true, true, false), BootPlan::Leave);
        assert_eq!(boot_plan(true, true, true), BootPlan::Leave);
    }

    #[test]
    fn dead_owner_is_restored_before_pref() {
        assert_eq!(boot_plan(false, true, false), BootPlan::Restore);
        assert_eq!(boot_plan(false, true, true), BootPlan::RestoreThenApply);
    }

    #[test]
    fn hidden_pref_hides_when_nobody_owns_it() {
        assert_eq!(boot_plan(false, false, true), BootPlan::Apply);
    }

    #[test]
    fn watchdog_only_rehides_visible_trays_when_hidden_is_wanted() {
        assert!(should_rehide(true, true));
        assert!(!should_rehide(true, false));
        assert!(!should_rehide(false, true));
        assert!(!should_rehide(false, false));
    }
}
