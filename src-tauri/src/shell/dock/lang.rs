use serde::Serialize;
use tauri::AppHandle;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Globalization::{
    GetLocaleInfoW, LOCALE_SISO639LANGNAME, LOCALE_SLOCALIZEDCOUNTRYNAME,
    LOCALE_SLOCALIZEDDISPLAYNAME,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
    REG_VALUE_TYPE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ActivateKeyboardLayout, GetKeyboardLayout, GetKeyboardLayoutList, HKL, KLF_SETFORPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetForegroundWindow, GetWindowThreadProcessId, IsWindow, PostMessageW,
};

use super::flyout;
use super::win32::lang_name;
use super::windows::class_name;

const WM_INPUTLANGCHANGEREQUEST: u32 = 0x0050;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockLangItem {
    pub hkl: String,
    pub code: String,
    pub name: String,
    pub layout_name: String,
    pub active: bool,
}

fn locale_info(lang_id: u32, lctype: u32) -> Option<String> {
    let mut buf = [0u16; 128];
    let len = unsafe { GetLocaleInfoW(lang_id, lctype, Some(&mut buf)) };
    if len <= 1 {
        return None;
    }
    let text = String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)])
        .trim()
        .to_string();
    (!text.is_empty()).then_some(text)
}

fn registry_layout_text(lang_id: u32) -> Option<String> {
    let subkey: Vec<u16> = format!(
        "SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts\\{:08X}\0",
        lang_id & 0xFFFF
    )
    .encode_utf16()
    .collect();
    let value_name: Vec<u16> = "Layout Text\0".encode_utf16().collect();
    unsafe {
        let mut hkey = Default::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }
        let mut kind = REG_VALUE_TYPE(0);
        let mut buf = [0u8; 256];
        let mut size = buf.len() as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if !ok || kind != REG_SZ || size < 2 {
            return None;
        }
        let units: Vec<u16> = buf[..(size as usize).min(buf.len())]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|u| *u != 0)
            .collect();
        let text = String::from_utf16_lossy(&units).trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

fn target_foreground_window() -> HWND {
    if let Some(prev) = flyout::prev_foreground() {
        if unsafe { IsWindow(Some(prev)).as_bool() } {
            return prev;
        }
    }
    unsafe { GetForegroundWindow() }
}

fn active_hkl_for(hwnd: HWND) -> usize {
    unsafe {
        let thread = if hwnd.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(hwnd, None)
        };
        GetKeyboardLayout(thread).0 as usize
    }
}

pub(crate) fn parse_hkl(raw: &str) -> Option<HKL> {
    let trimmed = raw.trim();
    let val = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        usize::from_str_radix(hex, 16).ok()?
    } else {
        trimmed.parse::<usize>().ok()?
    };
    (val != 0).then_some(HKL(val as *mut std::ffi::c_void))
}

#[tauri::command]
pub fn dock_lang_list() -> Vec<DockLangItem> {
    let active_hwnd = target_foreground_window();
    let active_raw = active_hkl_for(active_hwnd);

    let count = unsafe { GetKeyboardLayoutList(None) };
    if count <= 0 {
        return Vec::new();
    }
    let mut list = vec![HKL::default(); count as usize];
    let got = unsafe { GetKeyboardLayoutList(Some(&mut list)) };
    if got <= 0 {
        return Vec::new();
    }
    list.truncate(got as usize);

    let mut out = Vec::with_capacity(list.len());
    for hkl in list {
        let raw = hkl.0 as usize;
        let lang_id = (raw & 0xFFFF) as u32;
        if lang_id == 0 {
            continue;
        }
        let code_base = lang_name(lang_id);
        let code = if code_base != "—" {
            code_base.to_string()
        } else {
            locale_info(lang_id, LOCALE_SISO639LANGNAME)
                .map(|s| s.to_uppercase())
                .unwrap_or_else(|| "—".into())
        };
        let name = locale_info(lang_id, LOCALE_SLOCALIZEDDISPLAYNAME)
            .unwrap_or_else(|| format!("Язык {lang_id:#x}"));
        let layout_name = registry_layout_text(lang_id)
            .or_else(|| locale_info(lang_id, LOCALE_SLOCALIZEDCOUNTRYNAME))
            .unwrap_or_default();

        out.push(DockLangItem {
            hkl: format!("0x{raw:x}"),
            code,
            name,
            layout_name,
            active: raw == active_raw,
        });
    }
    if !out.iter().any(|item| item.active) {
        if let Some(first) = out.first_mut() {
            first.active = true;
        }
    }
    out
}

#[tauri::command]
pub fn dock_lang_set(app: AppHandle, hkl: String) -> Result<(), String> {
    let parsed = parse_hkl(&hkl).ok_or_else(|| "Некорректный идентификатор раскладки".to_string())?;
    let target = target_foreground_window();
    unsafe {
        if !target.0.is_null() && IsWindow(Some(target)).as_bool() {
            let _ = PostMessageW(
                Some(target),
                WM_INPUTLANGCHANGEREQUEST,
                WPARAM(0),
                LPARAM(parsed.0 as isize),
            );
            if class_name(target) == "ApplicationFrameWindow" {
                if let Ok(core) = FindWindowExW(
                    Some(target),
                    None,
                    windows::core::w!("Windows.UI.Core.CoreWindow"),
                    None,
                ) {
                    if !core.0.is_null() {
                        let _ = PostMessageW(
                            Some(core),
                            WM_INPUTLANGCHANGEREQUEST,
                            WPARAM(0),
                            LPARAM(parsed.0 as isize),
                        );
                    }
                }
            }
        }
        let _ = ActivateKeyboardLayout(parsed, KLF_SETFORPROCESS);
    }
    flyout::close(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{dock_lang_list, parse_hkl};

    #[test]
    fn parses_hex_and_decimal_hkls() {
        assert!(parse_hkl("0x4190419").is_some());
        assert!(parse_hkl("68748313").is_some());
        assert!(parse_hkl("0").is_none());
        assert!(parse_hkl("abc").is_none());
    }

    #[test]
    fn lists_at_least_one_keyboard_layout() {
        let items = dock_lang_list();
        assert!(!items.is_empty(), "expected at least one keyboard layout");
        assert!(items.iter().any(|item| item.active));
    }
}
