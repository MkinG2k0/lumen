use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE,
};

const SYSTEM_GUARDIAN_FLAG: &str = "--system-guardian";
const LEGACY_TASKBAR_GUARDIAN_FLAG: &str = "--taskbar-guardian";

#[cfg(not(test))]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(not(test))]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

static HANDLERS_INSTALLED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static GUARDIAN_SPAWNED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootPlan {
    Leave,
    Restore,
    Apply,
    RestoreThenApply,
}

pub fn boot_plan(other_owns: bool, marker: bool, want_override: bool) -> BootPlan {
    if other_owns {
        return BootPlan::Leave;
    }
    match (marker, want_override) {
        (false, false) => BootPlan::Leave,
        (true, false) => BootPlan::Restore,
        (false, true) => BootPlan::Apply,
        (true, true) => BootPlan::RestoreThenApply,
    }
}

pub fn read_owner(path: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(path).ok()?;
    text.trim().parse().ok()
}

pub fn process_alive(pid: u32) -> bool {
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

#[link(name = "kernel32")]
extern "system" {
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
}

unsafe extern "system" fn console_ctrl_handler(_ctrl_type: u32) -> i32 {
    crate::shell::restore_os_on_exit();
    0
}

pub fn install_exit_handlers() {
    if HANDLERS_INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), 1);
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        crate::shell::restore_os_on_exit();
        prev(info);
    }));
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum GuardianMode {
    System { pid: u32, root: PathBuf },
    LegacyTaskbar { pid: u32, marker: PathBuf },
}

fn parse_guardian_args(args: &[String]) -> Option<GuardianMode> {
    if let Some(idx) = args.iter().position(|arg| arg == SYSTEM_GUARDIAN_FLAG) {
        let pid_str = args.get(idx + 1)?;
        let pid = pid_str.trim().parse::<u32>().ok().filter(|&p| p > 0)?;
        let root = args.get(idx + 2).map(|s| s.trim()).filter(|s| !s.is_empty())?;
        return Some(GuardianMode::System {
            pid,
            root: PathBuf::from(root),
        });
    }
    if let Some(idx) = args.iter().position(|arg| arg == LEGACY_TASKBAR_GUARDIAN_FLAG) {
        let pid_str = args.get(idx + 1)?;
        let pid = pid_str.trim().parse::<u32>().ok().filter(|&p| p > 0)?;
        let marker = args.get(idx + 2).map(|s| s.trim()).filter(|s| !s.is_empty())?;
        return Some(GuardianMode::LegacyTaskbar {
            pid,
            marker: PathBuf::from(marker),
        });
    }
    None
}

#[cfg(not(test))]
pub fn ensure_guardian(root: &Path) {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    install_exit_handlers();
    if GUARDIAN_SPAWNED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        GUARDIAN_SPAWNED.store(false, Ordering::SeqCst);
        return;
    };
    let pid = std::process::id().to_string();
    let spawn_with = |flags: u32| {
        Command::new(&exe)
            .arg(SYSTEM_GUARDIAN_FLAG)
            .arg(&pid)
            .arg(root)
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
pub fn ensure_guardian(_root: &Path) {
    install_exit_handlers();
}

pub fn maybe_run_guardian() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let Some(mode) = parse_guardian_args(&args) else {
        return false;
    };
    let pid = match &mode {
        GuardianMode::System { pid, .. } | GuardianMode::LegacyTaskbar { pid, .. } => *pid,
    };
    crate::core::debug::trim_working_set();
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(handle, INFINITE);
            let _ = CloseHandle(handle);
        }
    }
    match mode {
        GuardianMode::System { pid, root } => {
            crate::shell::taskbar::restore_for_dead_owner(&root, pid);
            crate::features::zones::seamless::restore_for_dead_owner(&root, pid);
            crate::features::zones::win_snap::restore_for_dead_owner(&root, pid);
            crate::shell::start_guard::restore_for_dead_owner(&root, pid);
        }
        GuardianMode::LegacyTaskbar { pid, marker } => {
            crate::shell::taskbar::restore_legacy_marker(&marker, pid);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{boot_plan, parse_guardian_args, BootPlan, GuardianMode};

    #[test]
    fn boot_plan_covers_all_ownership_and_preference_states() {
        assert_eq!(boot_plan(false, false, false), BootPlan::Leave);
        assert_eq!(boot_plan(true, true, false), BootPlan::Leave);
        assert_eq!(boot_plan(true, true, true), BootPlan::Leave);
        assert_eq!(boot_plan(false, true, false), BootPlan::Restore);
        assert_eq!(boot_plan(false, true, true), BootPlan::RestoreThenApply);
        assert_eq!(boot_plan(false, false, true), BootPlan::Apply);
    }

    #[test]
    fn parses_system_and_legacy_guardian_args_and_rejects_invalid_inputs() {
        let sys_args = vec![
            "lumen.exe".into(),
            "--system-guardian".into(),
            "4242".into(),
            r"C:\Temp\lumen".into(),
        ];
        assert_eq!(
            parse_guardian_args(&sys_args),
            Some(GuardianMode::System {
                pid: 4242,
                root: PathBuf::from(r"C:\Temp\lumen"),
            })
        );

        let legacy_args = vec![
            "lumen.exe".into(),
            "--taskbar-guardian".into(),
            "4242".into(),
            r"C:\Temp\taskbar-hidden".into(),
        ];
        assert_eq!(
            parse_guardian_args(&legacy_args),
            Some(GuardianMode::LegacyTaskbar {
                pid: 4242,
                marker: PathBuf::from(r"C:\Temp\taskbar-hidden"),
            })
        );

        assert_eq!(parse_guardian_args(&["lumen.exe".into()]), None);
        assert_eq!(
            parse_guardian_args(&["lumen.exe".into(), "--system-guardian".into()]),
            None
        );
        assert_eq!(
            parse_guardian_args(&[
                "lumen.exe".into(),
                "--system-guardian".into(),
                "0".into(),
                r"C:\Temp\lumen".into(),
            ]),
            None
        );
        assert_eq!(
            parse_guardian_args(&[
                "lumen.exe".into(),
                "--system-guardian".into(),
                "abc".into(),
                r"C:\Temp\lumen".into(),
            ]),
            None
        );
        assert_eq!(
            parse_guardian_args(&[
                "lumen.exe".into(),
                "--system-guardian".into(),
                "123".into(),
                "   ".into(),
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
