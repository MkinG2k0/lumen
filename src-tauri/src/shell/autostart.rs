use std::path::Path;

use windows::core::w;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

pub fn from_args<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|arg| arg.as_ref() == "--autostart")
}

/// Запрещает перезаписывать автозапуск из `tauri dev` и локальных `target/`-сборок.
pub fn can_register_current_exe() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    !is_dev_or_target_exe(tauri::is_dev(), cfg!(debug_assertions), &exe)
}

pub fn apply(enabled: bool) -> Result<(), String> {
    if enabled && !can_register_current_exe() {
        return Err("Автозапуск нельзя привязать к dev-сборке".into());
    }
    with_run_key(|key| {
        if enabled {
            let bytes = wide_bytes(&launch_command()?);
            unsafe {
                ensure(RegSetValueExW(
                    key,
                    w!("Lumen"),
                    Some(0),
                    REG_SZ,
                    Some(&bytes),
                ))
            }
        } else {
            unsafe {
                let status = RegDeleteValueW(key, w!("Lumen"));
                if status.is_ok() || status == ERROR_FILE_NOT_FOUND {
                    Ok(())
                } else {
                    Err(format!("Автозапуск не записался ({})", status.0))
                }
            }
        }
    })
}

fn launch_command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    if is_dev_or_target_exe(tauri::is_dev(), cfg!(debug_assertions), &exe) {
        return Err("Автозапуск нельзя привязать к dev-сборке".into());
    }
    let path = exe.to_string_lossy();
    if path.contains('"') {
        return Err("Путь к Lumen содержит кавычку".into());
    }
    Ok(format!("\"{path}\" --autostart"))
}

fn is_dev_or_target_exe(is_dev: bool, is_debug: bool, exe: &Path) -> bool {
    is_dev || is_debug || is_cargo_target_exe(exe)
}

fn is_cargo_target_exe(exe: &Path) -> bool {
    let parts: Vec<String> = exe
        .components()
        .filter_map(|comp| match comp {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    let is_profile = |name: &str| name == "debug" || name == "release";
    for i in 0..parts.len() {
        if parts[i] != "target" {
            continue;
        }
        if parts.get(i + 1).is_some_and(|next| is_profile(next)) {
            return true;
        }
        if parts.get(i + 2).is_some_and(|next| is_profile(next)) {
            return true;
        }
    }
    false
}

fn wide_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

fn with_run_key(body: impl FnOnce(HKEY) -> Result<(), String>) -> Result<(), String> {
    unsafe {
        let mut key = HKEY::default();
        ensure(RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            Some(0),
            KEY_SET_VALUE,
            &mut key,
        ))?;
        let result = body(key);
        let _ = RegCloseKey(key);
        result
    }
}

fn ensure(status: windows::Win32::Foundation::WIN32_ERROR) -> Result<(), String> {
    if status.is_ok() {
        Ok(())
    } else {
        Err(format!("Автозапуск не записался ({})", status.0))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{apply, can_register_current_exe, from_args, is_cargo_target_exe, is_dev_or_target_exe};

    #[test]
    fn detects_autostart_flag() {
        assert!(from_args(["lumen.exe", "--autostart"]));
        assert!(!from_args(["lumen.exe", "--minimized"]));
    }

    #[test]
    fn detects_cargo_target_paths() {
        assert!(is_cargo_target_exe(Path::new(
            r"C:\Users\mk\Projects\lumen\src-tauri\target\debug\lumen.exe"
        )));
        assert!(is_cargo_target_exe(Path::new(
            r"C:\Users\mk\Projects\lumen\src-tauri\target\release\lumen.exe"
        )));
        assert!(is_cargo_target_exe(Path::new(
            r"C:\Users\mk\Projects\lumen\src-tauri\target\x86_64-pc-windows-msvc\release\lumen.exe"
        )));
        assert!(!is_cargo_target_exe(Path::new(r"D:\Pro\Lumen\lumen.exe")));
        assert!(!is_cargo_target_exe(Path::new(
            r"C:\Users\mk\AppData\Local\Lumen\lumen.exe"
        )));
    }

    #[test]
    fn rejects_dev_and_debug_builds() {
        let installed = Path::new(r"D:\Pro\Lumen\lumen.exe");
        assert!(is_dev_or_target_exe(true, false, installed));
        assert!(is_dev_or_target_exe(false, true, installed));
        assert!(is_dev_or_target_exe(
            false,
            false,
            Path::new(r"C:\repo\src-tauri\target\release\lumen.exe")
        ));
        assert!(!is_dev_or_target_exe(false, false, installed));
    }

    #[test]
    fn test_binary_cannot_register_autostart() {
        assert!(!can_register_current_exe());
        assert!(apply(true).is_err());
    }
}
