use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD,
    REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, SystemParametersInfoW, HWND_BROADCAST, SMTO_ABORTIFHUNG,
    SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETWINARRANGING, WM_SETTINGCHANGE,
};

static OVERRIDDEN: AtomicBool = AtomicBool::new(false);

const ADVANCED_FLAGS: &[PCWSTR] = &[
    w!("EnableSnapBar"),
    w!("EnableSnapAssistFlyout"),
    w!("SnapAssist"),
    w!("JointResize"),
    w!("SnapFill"),
];

fn wide_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn snap_flag_value(enabled: bool) -> u32 {
    u32::from(enabled)
}

fn spi_param(enabled: bool) -> u32 {
    u32::from(enabled)
}

fn write_sz(subkey: PCWSTR, name: PCWSTR, value: &str) -> Result<(), String> {
    let bytes = wide_bytes(value);
    unsafe {
        let mut key = HKEY::default();
        let open = RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_SET_VALUE, &mut key);
        if !open.is_ok() {
            return Err(format!("Реестр не открылся ({})", open.0));
        }
        let status = RegSetValueExW(key, name, Some(0), REG_SZ, Some(&bytes));
        let _ = RegCloseKey(key);
        if status.is_ok() {
            Ok(())
        } else {
            Err(format!("Параметр реестра не записался ({})", status.0))
        }
    }
}

fn write_dword(subkey: PCWSTR, name: PCWSTR, value: u32) -> Result<(), String> {
    let bytes = value.to_le_bytes();
    unsafe {
        let mut key = HKEY::default();
        let open = RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_SET_VALUE, &mut key);
        if !open.is_ok() {
            return Err(format!("Реестр не открылся ({})", open.0));
        }
        let status = RegSetValueExW(key, name, Some(0), REG_DWORD, Some(&bytes));
        let _ = RegCloseKey(key);
        if status.is_ok() {
            Ok(())
        } else {
            Err(format!("Параметр реестра не записался ({})", status.0))
        }
    }
}

pub fn set_windows_snap_enabled(enabled: bool) -> Result<(), String> {
    write_sz(
        w!("Control Panel\\Desktop"),
        w!("WindowArrangementActive"),
        if enabled { "1" } else { "0" },
    )?;

    let flag = snap_flag_value(enabled);
    let adv_key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");
    for &name in ADVANCED_FLAGS {
        write_dword(adv_key, name, flag)?;
    }

    let param = spi_param(enabled);
    let area: Vec<u16> = "Control Panel\\Desktop"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETWINARRANGING,
            param,
            None,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        );
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(area.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            500,
            None,
        );
    }

    OVERRIDDEN.store(!enabled, Ordering::SeqCst);
    Ok(())
}

pub fn sync(zones_active: bool) {
    let _ = set_windows_snap_enabled(!zones_active);
}

pub fn restore_on_exit() {
    if OVERRIDDEN.swap(false, Ordering::SeqCst) {
        let _ = set_windows_snap_enabled(true);
    }
}

#[cfg(test)]
mod tests {
    use super::{snap_flag_value, spi_param, wide_bytes};

    #[test]
    fn helpers_encode_win_snap_flags_and_utf16_strings() {
        assert_eq!(wide_bytes("0"), vec![b'0', 0, 0, 0]);
        assert_eq!(wide_bytes("1"), vec![b'1', 0, 0, 0]);
        assert_eq!(snap_flag_value(false), 0);
        assert_eq!(snap_flag_value(true), 1);
        assert_eq!(spi_param(false), 0);
        assert_eq!(spi_param(true), 1);
    }
}
