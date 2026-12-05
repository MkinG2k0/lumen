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

pub fn apply(enabled: bool) -> Result<(), String> {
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
    let path = exe.to_string_lossy();
    if path.contains('"') {
        return Err("Путь к Lumen содержит кавычку".into());
    }
    Ok(format!("\"{path}\" --autostart"))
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
