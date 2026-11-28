//! Нижняя панель задач Windows: `ShowWindowAsync` на `Shell_TrayWnd`.
//! Синхронный `ShowWindow` шлёт сообщение и ждёт Explorer. Тот отвечает
//! в наше окно — если цикл сообщений ещё не крутится, старт встаёт навсегда.
//! Реестр, work area и AppBar не трогаем.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, ShowWindowAsync, SW_HIDE, SW_SHOWNA,
};

static ROOT: OnceLock<PathBuf> = OnceLock::new();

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

fn trays() -> Result<Vec<HWND>, String> {
    let mut out = Vec::new();
    unsafe {
        match FindWindowW(w!("Shell_TrayWnd"), None) {
            Ok(hwnd) if !hwnd.0.is_null() => out.push(hwnd),
            _ => return Err("Панель задач не найдена".into()),
        }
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

fn paint(visible: bool) -> Result<(), String> {
    let hwnds = trays()?;
    let cmd = if visible { SW_SHOWNA } else { SW_HIDE };
    for hwnd in hwnds {
        unsafe {
            let _ = ShowWindowAsync(hwnd, cmd);
        }
    }
    Ok(())
}

pub fn set_visible(root: &Path, visible: bool) -> Result<(), String> {
    paint(visible)?;
    let path = marker_path(root);
    if visible {
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    if let Err(err) = std::fs::write(&path, std::process::id().to_string()) {
        let _ = paint(true);
        return Err(format!("Не удалось запомнить состояние панели: {err}"));
    }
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
                crate::debug::note("error", format!("панель задач: {err}"));
            }
        }
        BootPlan::RestoreThenHide => {
            if paint(true).is_err() {
                crate::debug::note("error", "панель задач: не удалось вернуть после сбоя");
                return;
            }
            let _ = std::fs::remove_file(&path);
            if let Err(err) = set_visible(root, false) {
                crate::debug::note("error", format!("панель задач: {err}"));
            }
        }
    }
}

pub fn restore_on_exit() {
    let Some(root) = ROOT.get() else {
        return;
    };
    let path = marker_path(root);
    if read_owner(&path) != Some(std::process::id()) {
        return;
    }
    if paint(true).is_ok() {
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod tests {
    use super::{boot_plan, BootPlan};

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
}
