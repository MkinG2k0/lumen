use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IStream, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationValuePattern,
    UIA_EditControlTypeId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, SetFocus, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC,
    VIRTUAL_KEY, VK_A, VK_CONTROL, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetClassNameW, GetForegroundWindow,
    GetGUIThreadInfo, GetWindowRect, GetWindowThreadProcessId, IsIconic, SetForegroundWindow, ShowWindow,
    SwitchToThisWindow, ASFW_ANY, GUITHREADINFO, SW_RESTORE,
};

use crate::core::state::{guard, AppState};

#[link(name = "ole32")]
extern "system" {
    fn CoMarshalInterThreadInterfaceInStream(
        riid: *const windows::core::GUID,
        punk: *mut core::ffi::c_void,
        ppstm: *mut *mut core::ffi::c_void,
    ) -> windows::core::HRESULT;
    fn CoGetInterfaceAndReleaseStream(
        pstm: *mut core::ffi::c_void,
        iid: *const windows::core::GUID,
        ppv: *mut *mut core::ffi::c_void,
    ) -> windows::core::HRESULT;
}

pub fn input_anchor() -> Option<RECT> {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    let thread = unsafe { GetWindowThreadProcessId(foreground, Some(&mut pid)) };
    if pid == std::process::id() {
        return None;
    }
    if let Some(rect) = focused_input_rect() {
        if looks_like_field(&rect) {
            return Some(rect);
        }
    }
    if let Some(rect) = caret_rect(thread) {
        return Some(rect);
    }
    focused_edit_window_rect(thread).filter(looks_like_field)
}

pub fn remember_paste_target(app: &AppHandle) {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() {
        return;
    }
    let mut pid = 0u32;
    let thread = unsafe { GetWindowThreadProcessId(foreground, Some(&mut pid)) };
    if pid == std::process::id() {
        return;
    }
    let focus = focus_hwnd(thread)
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or(0);
    let stream = capture_focus_stream();
    if let Some(state) = app.try_state::<AppState>() {
        *guard(&state.paste_hwnd) = foreground.0 as isize;
        *guard(&state.paste_focus) = focus;
        let mut slot = guard(&state.paste_stream);
        release_stream(*slot);
        *slot = stream;
    } else {
        release_stream(stream);
    }
}

pub enum PastePlan {
    /// Значение уже записано в поле.
    Done,
    /// Обычное поле: Ctrl+V.
    Chord,
    /// Пароль: Chrome отбрасывает вставленный Ctrl+V, текст нужно набрать.
    Type(String),
}

/// Пока буфер ещё на переднем плане: вернуть каретку в чужое поле.
/// Прятать окно нужно после этого, иначе Windows не отдаёт фокус.
pub fn focus_for_paste(
    hwnd_value: isize,
    focus_value: isize,
    stream: isize,
    text: Option<&str>,
) -> Result<PastePlan, String> {
    if hwnd_value == 0 {
        release_stream(stream);
        return Err("Нет поля, куда вставить. Откройте его и нажмите Alt+V.".into());
    }
    let target = HWND(hwnd_value as *mut _);
    let child = HWND(focus_value as *mut _);
    // Попап не забирал фокус — выделение ещё в поле, трогать каретку нельзя.
    let already = unsafe { GetForegroundWindow() } == target;
    if !already {
        let _ = focus_window(target, child);
    }
    let plan = apply_focused_element(stream, text, already);
    if let PastePlan::Type(value) = &plan {
        if unsafe { GetForegroundWindow() } == target && focused_is_password() {
            if !already {
                select_all();
                thread::sleep(Duration::from_millis(20));
            }
            send_unicode(value)?;
            return Ok(PastePlan::Done);
        }
    }
    Ok(plan)
}

/// Окно буфера уже скрыто — дождаться поля и вставить.
pub fn commit_paste(hwnd_value: isize, plan: PastePlan) -> Result<(), String> {
    match plan {
        PastePlan::Done => Ok(()),
        PastePlan::Chord => type_paste(hwnd_value),
        PastePlan::Type(text) => type_password(hwnd_value, &text),
    }
}

fn type_paste(hwnd_value: isize) -> Result<(), String> {
    if hwnd_value == 0 {
        return Err("Нет поля, куда вставить. Откройте его и нажмите Alt+V.".into());
    }
    let target = HWND(hwnd_value as *mut _);
    thread::sleep(Duration::from_millis(30));
    if !wait_foreground(target) {
        let _ = focus_window(target, HWND(std::ptr::null_mut()));
        if !wait_foreground(target) {
            return Err("Не удалось вернуть фокус в поле ввода".into());
        }
    }
    send_ctrl_v()
}

fn type_password(hwnd_value: isize, text: &str) -> Result<(), String> {
    if hwnd_value == 0 {
        return Err("Нет поля, куда вставить. Откройте его и нажмите Alt+V.".into());
    }
    let target = HWND(hwnd_value as *mut _);
    thread::sleep(Duration::from_millis(30));
    if !wait_foreground(target) {
        let _ = focus_window(target, HWND(std::ptr::null_mut()));
        if !wait_foreground(target) {
            return Err("Не удалось вернуть фокус в поле ввода".into());
        }
    }
    if !focused_is_password() {
        return send_ctrl_v();
    }
    select_all();
    thread::sleep(Duration::from_millis(20));
    send_unicode(text)
}

unsafe fn set_child_focus_attached(current: u32, child: HWND, child_thread: u32) {
    if child.0.is_null() {
        return;
    }
    let attached = child_thread != 0
        && child_thread != current
        && AttachThreadInput(current, child_thread, true).as_bool();
    let _ = SetFocus(Some(child));
    if attached {
        let _ = AttachThreadInput(current, child_thread, false);
    }
}

fn focus_window(target: HWND, child: HWND) -> Result<(), String> {
    unsafe {
        let current = GetCurrentThreadId();
        let target_thread = GetWindowThreadProcessId(target, None);
        if target_thread == 0 {
            return Err("Не удалось вернуть фокус в поле ввода".into());
        }
        let child_thread = if child.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(child, None)
        };
        // SW_RESTORE у развёрнутого Chrome снимает максимизацию и роняет каретку.
        if IsIconic(target).as_bool() {
            let _ = ShowWindow(target, SW_RESTORE);
        }
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if SetForegroundWindow(target).as_bool() && GetForegroundWindow() == target {
            set_child_focus_attached(current, child, child_thread);
            return Ok(());
        }

        let foreground = GetForegroundWindow();
        let fg_thread = if !foreground.0.is_null() {
            GetWindowThreadProcessId(foreground, None)
        } else {
            0
        };
        let attached_fg = fg_thread != 0
            && fg_thread != current
            && AttachThreadInput(current, fg_thread, true).as_bool();
        let attached_target = target_thread != current
            && target_thread != fg_thread
            && AttachThreadInput(current, target_thread, true).as_bool();
        let attached_child = child_thread != 0
            && child_thread != current
            && child_thread != target_thread
            && child_thread != fg_thread
            && AttachThreadInput(current, child_thread, true).as_bool();

        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);
        if !child.0.is_null() {
            let _ = SetFocus(Some(child));
        }

        if attached_child {
            let _ = AttachThreadInput(current, child_thread, false);
        }
        if attached_target {
            let _ = AttachThreadInput(current, target_thread, false);
        }
        if attached_fg {
            let _ = AttachThreadInput(current, fg_thread, false);
        }

        if GetForegroundWindow() != target {
            SwitchToThisWindow(target, true);
            if GetForegroundWindow() == target {
                set_child_focus_attached(current, child, child_thread);
            }
        }
    }
    Ok(())
}

fn wait_foreground(target: HWND) -> bool {
    for _ in 0..12 {
        if unsafe { GetForegroundWindow() } == target {
            // Рендереру нужен кадр, чтобы снова принять клавиши в поле страницы.
            thread::sleep(Duration::from_millis(50));
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    false
}

fn focus_hwnd(thread: u32) -> Option<HWND> {
    let info = gui_info(thread)?;
    (!info.hwndFocus.0.is_null()).then_some(info.hwndFocus)
}

fn run_uia_mta<T: Send + 'static>(
    timeout_ms: u64,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let _ = tx.send(work());
    });
    rx.recv_timeout(Duration::from_millis(timeout_ms)).ok()
}

fn focused_input_rect() -> Option<RECT> {
    run_uia_mta(200, || unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let element = automation.GetFocusedElement().ok()?;
        let is_edit = element.CurrentControlType().ok() == Some(UIA_EditControlTypeId);
        let writable = element
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|value| value.CurrentIsReadOnly())
            .map(|read_only| !read_only.as_bool())
            .unwrap_or(is_edit);
        if !writable {
            return None;
        }
        let rect = element.CurrentBoundingRectangle().ok()?;
        (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
    })
    .flatten()
}

fn capture_focus_stream() -> isize {
    let (tx, rx) = std::sync::mpsc::sync_channel::<isize>(1);
    thread::spawn(move || {
        let stream = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(automation) =
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            else {
                let _ = tx.send(0);
                return;
            };
            let Ok(element) = automation.GetFocusedElement() else {
                let _ = tx.send(0);
                return;
            };
            let mut out = std::ptr::null_mut();
            let hr = CoMarshalInterThreadInterfaceInStream(
                &IUIAutomationElement::IID,
                Interface::as_raw(&element),
                &mut out,
            );
            if hr.is_err() || out.is_null() {
                0
            } else {
                out as isize
            }
        };
        if tx.send(stream).is_err() {
            release_stream(stream);
        }
    });
    rx.recv_timeout(Duration::from_millis(200)).unwrap_or(0)
}

fn apply_focused_element(stream: isize, text: Option<&str>, keep_selection: bool) -> PastePlan {
    if stream == 0 {
        return PastePlan::Chord;
    }
    let text_owned = text.map(str::to_string);
    run_uia_mta(400, move || unsafe {
        let mut out = std::ptr::null_mut();
        let hr = CoGetInterfaceAndReleaseStream(
            stream as *mut _,
            &IUIAutomationElement::IID,
            &mut out,
        );
        if hr.is_err() || out.is_null() {
            return PastePlan::Chord;
        }
        let element = IUIAutomationElement::from_raw(out);
        if !keep_selection {
            let _ = element.SetFocus();
        }
        let password = element
            .CurrentIsPassword()
            .map(|value| value.as_bool())
            .unwrap_or(false);
        let Some(text) = text_owned.as_deref().filter(|value| !value.is_empty()) else {
            return PastePlan::Chord;
        };
        if !password {
            return PastePlan::Chord;
        }
        // type=password не принимает синтетический Ctrl+V. Прямая запись, иначе набор.
        if set_value(&element, text).is_ok() {
            PastePlan::Done
        } else {
            PastePlan::Type(text.to_string())
        }
    })
    .unwrap_or(PastePlan::Chord)
}

fn set_value(element: &IUIAutomationElement, text: &str) -> Result<(), ()> {
    unsafe {
        let pattern: IUIAutomationValuePattern = element
            .GetCurrentPatternAs(UIA_ValuePatternId)
            .map_err(|_| ())?;
        if pattern
            .CurrentIsReadOnly()
            .map(|value| value.as_bool())
            .unwrap_or(true)
        {
            return Err(());
        }
        let value = BSTR::from(text);
        pattern.SetValue(&value).map_err(|_| ())
    }
}

fn focused_is_password() -> bool {
    run_uia_mta(200, || unsafe {
        let Ok(automation) =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        let Ok(element) = automation.GetFocusedElement() else {
            return false;
        };
        element
            .CurrentIsPassword()
            .map(|value| value.as_bool())
            .unwrap_or(false)
    })
    .unwrap_or(false)
}

fn release_stream(stream: isize) {
    if stream == 0 {
        return;
    }
    unsafe {
        drop(IStream::from_raw(stream as *mut _));
    }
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
    if class != "edit" && !class.starts_with("richedit") {
        return None;
    }
    let mut rect = RECT::default();
    unsafe { GetWindowRect(info.hwndFocus, &mut rect).ok()? };
    Some(rect)
}

fn gui_info(thread: u32) -> Option<GUITHREADINFO> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..GUITHREADINFO::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info).ok()? };
    Some(info)
}

fn looks_like_field(rect: &RECT) -> bool {
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    width >= 24 && height >= 16 && height <= 320 && width <= 1600
}

fn select_all() {
    let inputs = [
        key(VK_CONTROL, false),
        key(VK_A, false),
        key(VK_A, true),
        key(VK_CONTROL, true),
    ];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

fn send_unicode(text: &str) -> Result<(), String> {
    for unit in text.encode_utf16() {
        let inputs = [unicode_key(unit, false), unicode_key(unit, true)];
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err("Вставка не отправилась".into());
        }
    }
    Ok(())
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

fn send_ctrl_v() -> Result<(), String> {
    let inputs = [
        key(VK_CONTROL, false),
        key(VK_V, false),
        key(VK_V, true),
        key(VK_CONTROL, true),
    ];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent != inputs.len() as u32 {
        let ups = [key(VK_V, true), key(VK_CONTROL, true)];
        unsafe { SendInput(&ups, std::mem::size_of::<INPUT>() as i32) };
        return Err("Вставка не отправилась".into());
    }
    Ok(())
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    // Без сканкода Blink на странице не видит Ctrl+V (event.code пустой).
    // Адресная строка и нативные поля читают сам VK и поэтому вставляли.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    let mut flags = KEYBD_EVENT_FLAGS::default();
    let wvk = if scan == 0 {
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
                wVk: wvk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
