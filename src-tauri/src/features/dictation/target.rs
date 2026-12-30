//! Определение активного редактируемого поля ввода и вставка распознанного текста.
//!
//! Отдельный модуль для диктовки — не меняет `features/clipboard/paste.rs`.

use std::thread;
use std::time::{Duration, Instant};

use tauri::AppHandle;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern2,
    IUIAutomationValuePattern, UIA_ComboBoxControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_CustomControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
    UIA_TextEditPatternId, UIA_TextPattern2Id, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC,
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
    VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect, GetWindowThreadProcessId,
    GUITHREADINFO,
};

use super::hotkey;

const DUMMY_VK: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

const CF_BITMAP: u32 = 2;
const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;
const CF_DIBV5: u32 = 17;

#[link(name = "oleaut32")]
extern "system" {
    fn SafeArrayGetLBound(psa: *const core::ffi::c_void, ndim: u32, plbound: *mut i32) -> i32;
    fn SafeArrayGetUBound(psa: *const core::ffi::c_void, ndim: u32, pubound: *mut i32) -> i32;
    fn SafeArrayAccessData(psa: *mut core::ffi::c_void, ppvdata: *mut *mut core::ffi::c_void)
        -> i32;
    fn SafeArrayUnaccessData(psa: *mut core::ffi::c_void) -> i32;
    fn SafeArrayDestroy(psa: *mut core::ffi::c_void) -> i32;
}

#[derive(Clone, Debug)]
pub(super) struct TargetSnapshot {
    pub hwnd: isize,
    pub eligible: bool,
    pub anchor_rect: Option<RECT>,
    pub is_password: bool,
}

impl TargetSnapshot {
    pub(super) fn none() -> Self {
        Self {
            hwnd: 0,
            eligible: false,
            anchor_rect: None,
            is_password: false,
        }
    }
}

pub(super) enum DeliveryOutcome {
    Inserted,
    CopiedToClipboard,
    Failed(String),
}

struct UiaProbe {
    eligible: bool,
    is_password: bool,
    element_rect: Option<RECT>,
    caret_rect: Option<RECT>,
}

pub(super) fn capture_target(hud_hwnd: isize) -> TargetSnapshot {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() {
        return TargetSnapshot::none();
    }
    let fg_raw = foreground.0 as isize;
    if hud_hwnd != 0 && fg_raw == hud_hwnd {
        return TargetSnapshot::none();
    }
    let thread = unsafe { GetWindowThreadProcessId(foreground, None) };

    let uia = probe_uia_mta(180);
    let win_caret = caret_rect(thread);
    let win_edit = focused_edit_window_rect(thread);

    let (eligible, is_password, element_rect, uia_caret) = match uia {
        Some(probe) => (
            probe.eligible || win_edit.is_some() || win_caret.is_some(),
            probe.is_password,
            probe.element_rect.or(win_edit),
            probe.caret_rect.or(win_caret),
        ),
        None => (
            win_edit.is_some() || win_caret.is_some(),
            false,
            win_edit,
            win_caret,
        ),
    };

    let anchor_rect = choose_anchor_rect(element_rect, uia_caret);
    TargetSnapshot {
        hwnd: fg_raw,
        eligible,
        anchor_rect,
        is_password,
    }
}

pub(super) fn compute_live_diff<'a>(current: &str, desired: &'a str) -> (usize, &'a str) {
    let mut c_chars = current.chars();
    let mut d_indices = desired.char_indices();
    let mut common_chars = 0usize;
    let mut common_desired_bytes = 0usize;

    loop {
        match (c_chars.next(), d_indices.next()) {
            (Some(c), Some((byte_idx, d))) if c == d => {
                common_chars += 1;
                common_desired_bytes = byte_idx + d.len_utf8();
            }
            _ => break,
        }
    }

    let current_len = current.chars().count();
    let backspaces = current_len - common_chars;
    let insert = &desired[common_desired_bytes..];
    (backspaces, insert)
}

struct InjectingGuard;

impl InjectingGuard {
    fn acquire() -> Self {
        hotkey::set_injecting(true);
        Self
    }
}

impl Drop for InjectingGuard {
    fn drop(&mut self) {
        hotkey::set_injecting(false);
    }
}

/// Мгновенно применяет дельту текста (`backspaces` удалений + ввод `insert`) в активное поле.
///
/// Если в момент ввода физически зажат `Alt`/`Ctrl`/`Shift` (режим удержания хоткея),
/// временно снимает их в одном пакете `SendInput` (с подавлением системного меню `Alt`),
/// отправляет символы и сразу возвращает модификаторы, чтобы не сработали `WM_SYSCHAR` или шорткаты.
pub(super) fn send_live_diff(
    target_hwnd: isize,
    backspaces: usize,
    insert: &str,
) -> Result<(), String> {
    if backspaces == 0 && insert.is_empty() {
        return Ok(());
    }
    if target_hwnd == 0 {
        return Err("Нет целевого окна".into());
    }
    let fg_now = unsafe { GetForegroundWindow() }.0 as isize;
    if fg_now != target_hwnd {
        return Err("Фокус переключился на другое окно".into());
    }

    let _guard = InjectingGuard::acquire();
    let lalt = unsafe { GetAsyncKeyState(i32::from(VK_LMENU.0)) < 0 };
    let ralt = unsafe { GetAsyncKeyState(i32::from(VK_RMENU.0)) < 0 };
    let lctrl = unsafe { GetAsyncKeyState(i32::from(VK_LCONTROL.0)) < 0 };
    let rctrl = unsafe { GetAsyncKeyState(i32::from(VK_RCONTROL.0)) < 0 };
    let lshift = unsafe { GetAsyncKeyState(i32::from(VK_LSHIFT.0)) < 0 };
    let rshift = unsafe { GetAsyncKeyState(i32::from(VK_RSHIFT.0)) < 0 };

    let mut released_mods = Vec::with_capacity(6);
    if lalt {
        released_mods.push(VK_LMENU);
    }
    if ralt {
        released_mods.push(VK_RMENU);
    }
    if lctrl {
        released_mods.push(VK_LCONTROL);
    }
    if rctrl {
        released_mods.push(VK_RCONTROL);
    }
    if lshift {
        released_mods.push(VK_LSHIFT);
    }
    if rshift {
        released_mods.push(VK_RSHIFT);
    }

    let mut batch = Vec::with_capacity(16 + backspaces * 2 + insert.len() * 2);
    if lalt || ralt {
        batch.push(tagged_vk_key(DUMMY_VK, false));
        batch.push(tagged_vk_key(DUMMY_VK, true));
    }
    for &vk in &released_mods {
        batch.push(tagged_vk_key(vk, true));
    }
    for _ in 0..backspaces {
        batch.push(tagged_scancode_key(VK_BACK, false));
        batch.push(tagged_scancode_key(VK_BACK, true));
    }

    let mut chars = insert.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            batch.push(tagged_scancode_key(VK_RETURN, false));
            batch.push(tagged_scancode_key(VK_RETURN, true));
        } else if ch == '\n' {
            batch.push(tagged_scancode_key(VK_RETURN, false));
            batch.push(tagged_scancode_key(VK_RETURN, true));
        } else {
            let mut buf = [0u16; 2];
            for unit in ch.encode_utf16(&mut buf) {
                batch.push(tagged_unicode_key(*unit, false));
                batch.push(tagged_unicode_key(*unit, true));
            }
        }
    }

    for &vk in &released_mods {
        batch.push(tagged_vk_key(vk, false));
    }

    flush_inputs(&mut batch)
}

pub(super) fn deliver_text(
    app: &AppHandle,
    initial: &TargetSnapshot,
    hud_hwnd: isize,
    text: &str,
    copy_on_insert: bool,
) -> DeliveryOutcome {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return DeliveryOutcome::Failed("Пустой текст".into());
    }

    let fg_now = unsafe { GetForegroundWindow() }.0 as isize;
    let effective = if initial.hwnd != 0 && fg_now == initial.hwnd {
        initial.clone()
    } else {
        capture_target(hud_hwnd)
    };

    if !effective.eligible {
        return match crate::features::clipboard::write_text_raw(app, trimmed.to_string(), false) {
            Ok(()) => DeliveryOutcome::CopiedToClipboard,
            Err(err) => DeliveryOutcome::Failed(err),
        };
    }

    wait_modifiers_released(Duration::from_millis(350));

    let has_non_text_clipboard = !copy_on_insert && clipboard_has_non_text_format();
    if effective.is_password || has_non_text_clipboard {
        if send_unicode_text(trimmed).is_ok() {
            return DeliveryOutcome::Inserted;
        }
        return match crate::features::clipboard::write_text_raw(app, trimmed.to_string(), false) {
            Ok(()) => DeliveryOutcome::CopiedToClipboard,
            Err(err) => DeliveryOutcome::Failed(err),
        };
    }

    let previous_text = if !copy_on_insert {
        arboard::Clipboard::new()
            .and_then(|mut cb| cb.get_text())
            .ok()
    } else {
        None
    };

    if let Err(err) =
        crate::features::clipboard::write_text_raw(app, trimmed.to_string(), !copy_on_insert)
    {
        if send_unicode_text(trimmed).is_ok() {
            return DeliveryOutcome::Inserted;
        }
        return DeliveryOutcome::Failed(err);
    }

    if send_ctrl_v().is_err() {
        return DeliveryOutcome::CopiedToClipboard;
    }

    if !copy_on_insert {
        thread::sleep(Duration::from_millis(120));
        if let Some(prev) = previous_text {
            let _ = crate::features::clipboard::write_text_raw(app, prev, true);
        }
    }

    DeliveryOutcome::Inserted
}

fn classify_uia_eligibility(
    is_enabled: bool,
    control_type: Option<UIA_CONTROLTYPE_ID>,
    value_writable: Option<bool>,
    has_text_edit: bool,
) -> bool {
    if !is_enabled {
        return false;
    }
    if value_writable == Some(false) {
        return false;
    }
    if control_type == Some(UIA_EditControlTypeId) {
        return true;
    }
    if value_writable == Some(true)
        && (control_type == Some(UIA_ComboBoxControlTypeId)
            || control_type == Some(UIA_DocumentControlTypeId)
            || control_type == Some(UIA_CustomControlTypeId))
    {
        return true;
    }
    has_text_edit
}

fn choose_anchor_rect(element_rect: Option<RECT>, caret_rect: Option<RECT>) -> Option<RECT> {
    if let Some(el) = element_rect {
        let w = el.right - el.left;
        let h = el.bottom - el.top;
        if w >= 20 && (14..=240).contains(&h) {
            return Some(el);
        }
    }
    if let Some(caret) = caret_rect {
        if caret.right > caret.left && caret.bottom > caret.top {
            return Some(caret);
        }
    }
    if let Some(el) = element_rect {
        let w = el.right - el.left;
        let h = el.bottom - el.top;
        if w >= 40 && h > 240 && h <= 600 {
            return Some(RECT {
                left: el.left,
                top: el.top,
                right: el.right,
                bottom: el.top + 36,
            });
        }
    }
    None
}

fn probe_uia_mta(timeout_ms: u64) -> Option<UiaProbe> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    thread::spawn(move || {
        let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let res = unsafe { inspect_focused_uia() };
        if com_hr.is_ok() {
            unsafe {
                CoUninitialize();
            }
        }
        let _ = tx.send(res);
    });
    rx.recv_timeout(Duration::from_millis(timeout_ms))
        .ok()
        .flatten()
}

unsafe fn inspect_focused_uia() -> Option<UiaProbe> {
    let automation: IUIAutomation =
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    let element: IUIAutomationElement = automation.GetFocusedElement().ok()?;

    let is_enabled = element
        .CurrentIsEnabled()
        .map(|b| b.as_bool())
        .unwrap_or(true);
    let is_password = element
        .CurrentIsPassword()
        .map(|b| b.as_bool())
        .unwrap_or(false);
    let control_type = element.CurrentControlType().ok();
    let value_writable = element
        .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        .and_then(|vp| vp.CurrentIsReadOnly())
        .map(|ro| !ro.as_bool())
        .ok();
    let has_text_edit = element.GetCurrentPattern(UIA_TextEditPatternId).is_ok();

    let eligible = classify_uia_eligibility(is_enabled, control_type, value_writable, has_text_edit);
    let element_rect = element
        .CurrentBoundingRectangle()
        .ok()
        .filter(|r| r.right > r.left && r.bottom > r.top);
    let caret_rect = extract_uia_caret_rect(&element);

    Some(UiaProbe {
        eligible,
        is_password,
        element_rect,
        caret_rect,
    })
}

unsafe fn extract_uia_caret_rect(element: &IUIAutomationElement) -> Option<RECT> {
    let pattern: IUIAutomationTextPattern2 = element
        .GetCurrentPatternAs(UIA_TextPattern2Id)
        .ok()?;
    let mut is_active = windows::core::BOOL(0);
    let range = pattern.GetCaretRange(&mut is_active).ok()?;
    if !is_active.as_bool() {
        return None;
    }
    let sa = range.GetBoundingRectangles().ok()?;
    if sa.is_null() {
        return None;
    }
    let sa_void = sa as *mut core::ffi::c_void;
    let mut lb = 0i32;
    let mut ub = -1i32;
    let mut rect_out = None;
    if SafeArrayGetLBound(sa_void, 1, &mut lb) >= 0
        && SafeArrayGetUBound(sa_void, 1, &mut ub) >= 0
        && ub - lb + 1 >= 4
    {
        let mut data_ptr = std::ptr::null_mut();
        if SafeArrayAccessData(sa_void, &mut data_ptr) >= 0 && !data_ptr.is_null() {
            let vals = std::slice::from_raw_parts(data_ptr as *const f64, (ub - lb + 1) as usize);
            let left = vals[0].round() as i32;
            let top = vals[1].round() as i32;
            let width = vals[2].round().max(2.0) as i32;
            let height = vals[3].round().max(16.0) as i32;
            rect_out = Some(RECT {
                left,
                top,
                right: left + width,
                bottom: top + height,
            });
            let _ = SafeArrayUnaccessData(sa_void);
        }
    }
    let _ = SafeArrayDestroy(sa_void);
    rect_out
}

fn caret_rect(thread: u32) -> Option<RECT> {
    let info = gui_info(thread)?;
    if info.hwndCaret.0.is_null() {
        return None;
    }
    let mut origin = POINT {
        x: info.rcCaret.left,
        y: info.rcCaret.top,
    };
    let mut end = POINT {
        x: info.rcCaret.right.max(info.rcCaret.left + 2),
        y: info.rcCaret.bottom.max(info.rcCaret.top + 18),
    };
    unsafe {
        if !ClientToScreen(info.hwndCaret, &mut origin).as_bool()
            || !ClientToScreen(info.hwndCaret, &mut end).as_bool()
        {
            return None;
        }
    }
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: end.x,
        bottom: end.y,
    })
}

fn focused_edit_window_rect(thread: u32) -> Option<RECT> {
    let info = gui_info(thread)?;
    if info.hwndFocus.0.is_null() {
        return None;
    }
    let mut name = [0u16; 64];
    let len = unsafe { GetClassNameW(info.hwndFocus, &mut name) };
    let class = String::from_utf16_lossy(&name[..len.max(0) as usize]).to_ascii_lowercase();
    if class != "edit" && !class.starts_with("richedit") && !class.contains("scintilla") {
        return None;
    }
    let mut rect = RECT::default();
    unsafe { GetWindowRect(HWND(info.hwndFocus.0), &mut rect).ok()? };
    (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
}

fn gui_info(thread: u32) -> Option<GUITHREADINFO> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..GUITHREADINFO::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info).ok()? };
    Some(info)
}

fn clipboard_has_non_text_format() -> bool {
    unsafe {
        IsClipboardFormatAvailable(CF_DIB).is_ok()
            || IsClipboardFormatAvailable(CF_DIBV5).is_ok()
            || IsClipboardFormatAvailable(CF_BITMAP).is_ok()
            || IsClipboardFormatAvailable(CF_HDROP).is_ok()
    }
}

fn wait_modifiers_released(timeout: Duration) {
    let deadline = Instant::now() + timeout;
    let keys = [VK_MENU, VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN];
    while Instant::now() < deadline {
        let any_down = keys
            .iter()
            .any(|vk| unsafe { GetAsyncKeyState(i32::from(vk.0)) < 0 });
        if !any_down {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn send_ctrl_v() -> Result<(), String> {
    let inputs = [
        scancode_key(VK_CONTROL, false),
        scancode_key(VK_V, false),
        scancode_key(VK_V, true),
        scancode_key(VK_CONTROL, true),
    ];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent != inputs.len() as u32 {
        let ups = [scancode_key(VK_V, true), scancode_key(VK_CONTROL, true)];
        unsafe {
            let _ = SendInput(&ups, std::mem::size_of::<INPUT>() as i32);
        }
        return Err("Вставка Ctrl+V не отправилась".into());
    }
    Ok(())
}

fn send_unicode_text(text: &str) -> Result<(), String> {
    let mut batch = Vec::with_capacity(64);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            batch.push(scancode_key(VK_RETURN, false));
            batch.push(scancode_key(VK_RETURN, true));
        } else if ch == '\n' {
            batch.push(scancode_key(VK_RETURN, false));
            batch.push(scancode_key(VK_RETURN, true));
        } else {
            let mut buf = [0u16; 2];
            for unit in ch.encode_utf16(&mut buf) {
                batch.push(unicode_key(*unit, false));
                batch.push(unicode_key(*unit, true));
            }
        }
        if batch.len() >= 64 {
            flush_inputs(&mut batch)?;
            thread::sleep(Duration::from_millis(2));
        }
    }
    if !batch.is_empty() {
        flush_inputs(&mut batch)?;
    }
    Ok(())
}

fn flush_inputs(batch: &mut Vec<INPUT>) -> Result<(), String> {
    let sent = unsafe { SendInput(batch, std::mem::size_of::<INPUT>() as i32) };
    let expected = batch.len() as u32;
    batch.clear();
    if sent != expected {
        return Err("Набор текста через SendInput не удался".into());
    }
    Ok(())
}

fn tagged_unicode_key(unit: u16, up: bool) -> INPUT {
    let mut flags = KEYEVENTF_UNICODE;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: hotkey::SELF_TAG,
            },
        },
    }
}

fn tagged_vk_key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS::default()
                },
                time: 0,
                dwExtraInfo: hotkey::SELF_TAG,
            },
        },
    }
}

fn tagged_scancode_key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut input = scancode_key(vk, up);
    input.Anonymous.ki.dwExtraInfo = hotkey::SELF_TAG;
    input
}

fn unicode_key(unit: u16, up: bool) -> INPUT {
    let mut flags = KEYEVENTF_UNICODE;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn scancode_key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    let mut flags = KEYBD_EVENT_FLAGS::default();
    let w_vk = if scan == 0 {
        vk
    } else {
        flags |= KEYEVENTF_SCANCODE;
        VIRTUAL_KEY(0)
    };
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: w_vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Accessibility::UIA_ButtonControlTypeId;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn uia_eligibility_handles_edit_readonly_and_non_editable_controls() {
        assert!(classify_uia_eligibility(
            true,
            Some(UIA_EditControlTypeId),
            None,
            false
        ));
        assert!(!classify_uia_eligibility(
            true,
            Some(UIA_EditControlTypeId),
            Some(false),
            true
        ));
        assert!(!classify_uia_eligibility(
            false,
            Some(UIA_EditControlTypeId),
            Some(true),
            true
        ));
        assert!(classify_uia_eligibility(
            true,
            Some(UIA_DocumentControlTypeId),
            Some(true),
            false
        ));
        assert!(classify_uia_eligibility(
            true,
            Some(UIA_CustomControlTypeId),
            None,
            true
        ));
        assert!(!classify_uia_eligibility(
            true,
            Some(UIA_ButtonControlTypeId),
            None,
            false
        ));
    }

    #[test]
    fn choose_anchor_prefers_compact_field_then_caret_then_tall_top_strip() {
        let field = rect(100, 200, 500, 240);
        let caret = rect(120, 210, 122, 228);
        assert_eq!(choose_anchor_rect(Some(field), Some(caret)), Some(field));

        let tall_editor = rect(0, 0, 1200, 800);
        assert_eq!(
            choose_anchor_rect(Some(tall_editor), Some(caret)),
            Some(caret)
        );
        assert_eq!(choose_anchor_rect(Some(tall_editor), None), None);

        let medium_box = rect(100, 100, 500, 500);
        assert_eq!(
            choose_anchor_rect(Some(medium_box), None),
            Some(rect(100, 100, 500, 136))
        );
    }

    #[test]
    fn compute_live_diff_handles_append_cyrillic_revision_and_trim() {
        assert_eq!(compute_live_diff("", "Привет"), (0, "Привет"));
        assert_eq!(compute_live_diff("Привет", "Привет, мир"), (0, ", мир"));
        assert_eq!(compute_live_diff("Привет, море", "Привет, мир"), (3, "ир"));
        assert_eq!(compute_live_diff("Привет", "Привет"), (0, ""));
        assert_eq!(compute_live_diff("Привет стоп", "Привет"), (5, ""));
    }
}
